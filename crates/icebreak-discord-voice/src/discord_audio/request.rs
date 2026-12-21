use super::*;

impl CaptureRequest {
    /// Captures until stopped, with `denoiser` if it's the suppressor
    /// chosen, and returns the one it used, or `denoiser` if the microphone
    /// didn't open.
    pub(super) fn run(self, denoiser: Option<Denoiser>) -> Option<Denoiser> {
        let mut channels = icebreak_audio::voice_modules::get().channels();
        let mut stream = match open_microphone(self.microphone.as_deref(), channels) {
            Ok(stream) => {
                let _ = self.opened.send(Ok(()));
                stream
            }
            Err(error) => {
                let _ = self.opened.send(Err(error));
                return denoiser;
            }
        };
        // The modules aren't Send, so they live on this thread.
        let mut chain = Chain::new(CHANNELS, denoiser);
        let reverse = self.reverse.lock().unwrap();
        // Drop what played before the microphone opened.
        while let Ok(played) = reverse.try_recv() {
            recycle(played);
        }
        // The channels last asked for, opened or not, so a microphone that
        // won't open in stereo isn't asked again every block.
        let mut asked = channels;
        let mut sending = false;
        while !self.stop.load(Ordering::Relaxed) {
            let modules = icebreak_audio::voice_modules::get();
            if modules.channels() != asked {
                asked = modules.channels();
                match open_microphone(self.microphone.as_deref(), asked) {
                    Ok(opened) => {
                        stream = opened;
                        channels = asked;
                        tracing::info!(channels, "the Discord microphone opened again");
                    }
                    Err(error) => tracing::warn!(
                        %error,
                        channels = asked,
                        "the Discord microphone keeps its channels"
                    ),
                }
            }
            let sent = chain.pair(
                channels,
                |block| stream.read(block),
                |hear| {
                    while let Ok(played) = reverse.try_recv() {
                        hear(&played);
                        recycle(played);
                    }
                },
            );
            // The gate sends while it's open.
            let open = sent.is_some();
            if open && !sending {
                self.out.clear();
            }
            match sent {
                Some(samples) if channels == 2 => self.out.push_stereo(samples),
                Some(samples) => self.out.push(samples),
                None => {}
            }
            if open != sending {
                sending = open;
                self.talking.store(open, Ordering::Relaxed);
                let _ = if open {
                    self.track.play()
                } else {
                    self.track.pause()
                };
            }
        }
        self.talking.store(false, Ordering::Relaxed);
        let _ = self.track.pause();
        Some(chain.processing.denoiser)
    }
}

/// Runs a recording through the microphone's processing: raw mono 16-bit
/// 48 kHz from `ICEBREAK_AUDIO_IN`, written processed to `ICEBREAK_AUDIO_OUT`, and
/// what was sent to `ICEBREAK_AUDIO_SENT`, with silence where the gate was
/// closed. `ICEBREAK_SUPPRESSOR` chooses the suppressor (`rnnoise`, `off`), and
/// `ICEBREAK_NOISE_LIMIT` limits its attenuation, in dB. `ICEBREAK_AUDIO_FAR`, raw
/// mono 16-bit 48 kHz as long as the input, is what the speakers played,
/// for echo cancellation, given a 20 ms stereo frame at a time as a call
/// gives it; then `ICEBREAK_AUDIO_ECHOED` gets the microphone with only echo
/// cancelled. `ICEBREAK_LEVELING=off` turns off evening out the voice.
/// `ICEBREAK_NOISE_LIFT=off` leaves a quiet microphone as it is for
/// DeepFilterNet; a number is the lift in dB it starts from, as one kept from
/// an earlier call.
/// `ICEBREAK_PUSH_TO_TALK`, a byte for each block, not 0 while the key is
/// down, puts the microphone in push-to-talk.
#[test]
#[ignore = "needs ICEBREAK_AUDIO_IN and ICEBREAK_AUDIO_OUT"]
fn processes_a_recording() {
    if let Ok(name) = std::env::var("ICEBREAK_SUPPRESSOR") {
        icebreak_audio::noise::set(serde_json::from_value(name.into()).unwrap());
    }
    if let Ok(limit) = std::env::var("ICEBREAK_NOISE_LIMIT") {
        icebreak_audio::noise::set_limit(limit.parse().unwrap());
    }
    if std::env::var("ICEBREAK_DEREVERB").is_ok_and(|value| value == "on") {
        icebreak_audio::noise::set_dereverb(true);
    }
    if std::env::var("ICEBREAK_DECLICK").is_ok_and(|value| value == "off") {
        icebreak_audio::noise::set_declick(false);
    }
    if std::env::var("ICEBREAK_LEVELING").is_ok_and(|value| value == "off") {
        icebreak_audio::leveling::set_enabled(false);
    }
    match std::env::var("ICEBREAK_NOISE_LIFT").as_deref() {
        Ok("off") => icebreak_audio::noise::set_lifting(false),
        Ok(lift) => icebreak_audio::noise::set_lift(lift.parse().unwrap()),
        Err(_) => {}
    }
    let input = std::fs::read(std::env::var("ICEBREAK_AUDIO_IN").unwrap()).unwrap();
    let read = |name| -> Vec<i16> {
        std::fs::read(std::env::var(name).unwrap())
            .unwrap()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect()
    };
    let far = std::env::var("ICEBREAK_AUDIO_FAR")
        .is_ok()
        .then(|| read("ICEBREAK_AUDIO_FAR"));
    let keys = std::env::var("ICEBREAK_PUSH_TO_TALK")
        .ok()
        .map(|path| std::fs::read(path).unwrap());
    icebreak_audio::push_to_talk::set_on(keys.is_some());
    // The same echo cancellation alone, to hear what it leaves.
    let mut echo = Apm::echo(CHANNELS);
    let mut echoed = Vec::new();
    let mut processing = Processing::new(CHANNELS, None);
    let (mut processed, mut sent) = (Vec::new(), Vec::new());
    let (mut opened, mut blocks, mut was_open) = (0, 0, false);
    let mut took = std::time::Duration::ZERO;
    for bytes in input.as_chunks::<{ PAIR * BLOCK * 2 }>().0 {
        let mut pair = [[0i16; BLOCK]; PAIR];
        for (sample, bytes) in pair
            .as_flattened_mut()
            .iter_mut()
            .zip(bytes.as_chunks::<2>().0.iter())
        {
            *sample = i16::from_le_bytes([bytes[0], bytes[1]]);
        }
        for (index, block) in pair.iter_mut().enumerate() {
            let at = blocks as usize + index;
            if let Some(far) = &far
                && at.is_multiple_of(2)
            {
                let start = at * BLOCK;
                let mut frame: Vec<i16> = far[start.min(far.len())..(start + FRAME).min(far.len())]
                    .iter()
                    .flat_map(|sample| [*sample, *sample])
                    .collect();
                frame.resize(FRAME * 2, 0);
                processing.played(&frame);
                echo.render(&frame);
                let mut alone = *block;
                echo.capture(&mut alone);
                echoed.extend(alone);
            } else if far.is_some() {
                let mut alone = *block;
                echo.capture(&mut alone);
                echoed.extend(alone);
            }
            processing.hear(block);
        }
        // The key as the pair's last block comes, as the microphone's
        // thread reads it.
        if let Some(keys) = &keys {
            let last = blocks as usize + PAIR - 1;
            icebreak_audio::push_to_talk::hold(keys.get(last).is_some_and(|key| *key != 0));
        }
        let started = std::time::Instant::now();
        let out = processing.pair(&mut pair, false).to_vec();
        took += started.elapsed();
        // A block that sent something found the gate open.
        for (index, &count) in processing.sent_by.iter().enumerate() {
            let at = (blocks as usize + index) as f32 / 100.0;
            if count > 0 && !was_open {
                opened += 1;
                println!("opened at {at:.2} s, sending {count} blocks");
            }
            if count == 0 && was_open {
                println!("closed at {at:.2} s");
            }
            was_open = count > 0;
        }
        blocks += PAIR as u32;
        processed.extend(
            pair.as_flattened()
                .iter()
                .flat_map(|sample| sample.to_le_bytes()),
        );
        // Silence where a block sent nothing, so the file keeps time.
        let mut out = out.iter();
        for &count in &processing.sent_by {
            if count == 0 {
                sent.extend(std::iter::repeat_n(0u8, BLOCK * 2));
            }
            for samples in out.by_ref().take(count) {
                sent.extend(samples.iter().flat_map(|value| {
                    ((value * 32768.0).clamp(-32768.0, 32767.0) as i16).to_le_bytes()
                }));
            }
        }
    }
    println!(
        "{blocks} blocks, the gate opened {opened} times, {:?} a block",
        took / blocks
    );
    println!(
        "the microphone ended lifted {:.1} dB",
        processing.denoiser.lifted()
    );
    std::fs::write(std::env::var("ICEBREAK_AUDIO_OUT").unwrap(), processed).unwrap();
    if let Ok(path) = std::env::var("ICEBREAK_AUDIO_SENT") {
        std::fs::write(path, sent).unwrap();
    }
    if let Ok(path) = std::env::var("ICEBREAK_AUDIO_ECHOED") {
        let bytes: Vec<u8> = echoed
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        std::fs::write(path, bytes).unwrap();
    }
}

/// Opens the microphone in `channels` in 10 ms blocks, to open again if it
/// goes away and comes back.
pub(super) fn open_microphone(
    microphone: Option<&str>,
    channels: u16,
) -> Result<LastingInput<i16>> {
    LastingInput::open(
        microphone,
        "Discord microphone",
        SAMPLE_RATE,
        channels,
        Duration::from_millis(10),
    )
}
