use super::*;

/// The microphone's processing, block by block: WebRTC cancels echo and
/// filters out rumble, the chosen suppressor takes out noise and hears
/// speech, WebRTC controls the gain of what's left, and Icebreak levels it and
/// sets its volume. The gate decides what's sent.
pub(super) struct Processing {
    pub(super) echo: AudioProcessingModule,
    /// Takes out the room's reverb while asked to.
    dereverb: Option<icebreak_audio::dereverb::Dereverb>,
    pub(super) denoiser: Denoiser,
    pub(super) gain: AudioProcessingModule,
    leveler: icebreak_audio::leveling::Leveler,
    pub(super) gate: Gate,
    /// Sends instead of the gate in push-to-talk.
    pub(super) talk: icebreak_audio::push_to_talk::Talk,
    /// A local microphone test is audible without a transmit key.
    pub(super) preview: bool,
    /// The last block's level as the gate heard it, in RMS dBFS.
    pub(super) level: f32,
    pub(super) samples: [[f32; BLOCK]; PAIR],
    /// The blocks a pair sends, and how many of them each block of the pair
    /// sent.
    pub(super) sent: Vec<[f32; BLOCK]>,
    pub(super) sent_by: [usize; PAIR],
}

impl Processing {
    /// Takes up `denoiser` if it's the suppressor chosen.
    pub(super) fn new(denoiser: Option<Denoiser>) -> Self {
        let mut echo = AudioProcessingModule::new(true, false, true, false);
        let _ = echo.set_stream_delay_ms(ECHO_DELAY_MS);
        let chosen = icebreak_audio::noise::chosen();
        Self {
            echo,
            dereverb: None,
            denoiser: denoiser
                .filter(|denoiser| denoiser.suppressor() == chosen)
                .unwrap_or_else(|| Denoiser::new(chosen, icebreak_audio::noise::limit())),
            gain: AudioProcessingModule::new(false, true, false, false),
            leveler: icebreak_audio::leveling::Leveler::default(),
            gate: Gate::default(),
            talk: icebreak_audio::push_to_talk::Talk::default(),
            preview: false,
            level: f32::NEG_INFINITY,
            samples: [[0.0; BLOCK]; PAIR],
            sent: Vec::with_capacity(BEFORE_OPENING + PAIR),
            sent_by: [0; PAIR],
        }
    }

    /// Notes what the speakers played, for echo cancellation.
    pub(super) fn played(&mut self, frame: &mut [i16]) {
        let _ = self
            .echo
            .process_reverse_stream(frame, SAMPLE_RATE as i32, i32::from(CHANNELS));
    }

    /// Cancels the echo in 10 ms of mono microphone, in place, as it's
    /// read, between what the speakers played before and after it.
    pub(super) fn hear(&mut self, block: &mut [i16]) {
        let _ = self.echo.process_stream(block, SAMPLE_RATE as i32, 1);
    }

    /// Processes two blocks of mono microphone that [`Self::hear`] took, in
    /// place, and returns the blocks to send, as f32 in full scale: none
    /// while the gate is shut, or in push-to-talk while the key is up. Push
    /// to talk and push to mute go by the key as the pair comes, and send
    /// both blocks or neither, so what's sent starts and ends with a whole
    /// pair, as the call's 20 ms frames do. `lightly`, the suppressor does
    /// only what it must, to catch up ([`Pace`]).
    pub(super) fn pair(
        &mut self,
        blocks: &mut [[i16; BLOCK]; PAIR],
        lightly: bool,
    ) -> &[[f32; BLOCK]] {
        let chosen = icebreak_audio::noise::chosen();
        if self.denoiser.suppressor() != chosen {
            tracing::info!(?chosen, "Discord microphone switches noise suppression");
            self.denoiser = Denoiser::new(chosen, icebreak_audio::noise::limit());
        }
        self.denoiser.limit(icebreak_audio::noise::limit());
        let dereverb = icebreak_audio::noise::dereverb();
        if !dereverb {
            self.dereverb = None;
        }
        for (samples, block) in self.samples.iter_mut().zip(blocks.iter()) {
            for (value, sample) in samples.iter_mut().zip(block) {
                *value = f32::from(*sample);
            }
            if dereverb {
                self.dereverb
                    .get_or_insert_with(icebreak_audio::dereverb::Dereverb::new)
                    .block(samples);
            }
        }
        let talking = keys(&mut self.talk);
        let sent = match talking {
            None => Sent::Gated,
            Some(true) => Sent::Always,
            // DeepFilterNet silences unsent audio internally. The local
            // preview must remain audible while the transmit key is up.
            Some(false) if self.preview => Sent::Always,
            Some(false) => Sent::Never,
        };
        let speech = self.denoiser.pair(&mut self.samples, sent, lightly);
        self.gate.sensitivity = icebreak_audio::noise::sensitivity();
        self.sent.clear();
        for (((block, samples), speech), sent_by) in blocks
            .iter_mut()
            .zip(&mut self.samples)
            .zip(speech)
            .zip(&mut self.sent_by)
        {
            for (sample, value) in block.iter_mut().zip(samples.iter()) {
                *sample = value.clamp(-32768.0, 32767.0) as i16;
            }
            let _ = self.gain.process_stream(block, SAMPLE_RATE as i32, 1);
            // The gate hears the voice at its volume, as it's sent, but
            // before leveling, which could lift noise past it.
            let volume = icebreak_audio::volume::microphone();
            let level = decibels(block) + 20.0 * volume.log10();
            self.level = level;
            for (value, sample) in samples.iter_mut().zip(block.iter()) {
                *value = f32::from(*sample);
            }
            self.leveler.process(
                samples,
                SAMPLE_RATE,
                icebreak_audio::leveling::enabled(),
                volume,
            );
            for (sample, value) in block.iter_mut().zip(samples.iter()) {
                *sample = value.clamp(-32768.0, 32767.0) as i16;
            }
            for value in samples.iter_mut() {
                *value /= 32768.0;
            }
            let sent = match talking {
                Some(sending) => self.gate.pass(samples, sending),
                None => self.gate.block(samples, level, speech),
            };
            *sent_by = sent.len();
            self.sent.extend_from_slice(sent);
        }
        &self.sent
    }
}

/// What the keys say of a pair: `Some(true)` sends it, `Some(false)` doesn't,
/// and `None` leaves it to the voice gate. Push to talk sends while its key
/// is down and for the release delay after; a push-to-mute key held sends
/// nothing in either mode.
pub(super) fn keys(talk: &mut icebreak_audio::push_to_talk::Talk) -> Option<bool> {
    let muting = icebreak_audio::push_to_talk::muting();
    if icebreak_audio::push_to_talk::on() {
        let (held, delay) = (
            icebreak_audio::push_to_talk::held(),
            icebreak_audio::push_to_talk::release_delay_ms(),
        );
        // Each block counts toward the release delay.
        let talking = [(); PAIR].map(|()| talk.block(held, delay));
        Some(talking.contains(&true) && !muting)
    } else {
        muting.then_some(false)
    }
}

/// Raises a block of the microphone by `gain`, clipping at full scale, as
/// the boost does before anything else hears it.
pub(super) fn boost(block: &mut [i16], gain: f32) {
    if gain == 1.0 {
        return;
    }
    for sample in block {
        *sample = (f32::from(*sample) * gain).clamp(-32768.0, 32767.0) as i16;
    }
}

/// The raw microphone: sent as it comes, mono or interleaved stereo, at its
/// volume and no more, while the keys allow. Nothing listens for speech, so
/// in voice activity it's always sent.
#[derive(Default)]
pub(super) struct Raw {
    pub(super) talk: icebreak_audio::push_to_talk::Talk,
    /// The last pair's level, in RMS dBFS at its volume.
    pub(super) level: f32,
    /// What the last pair sends, in full scale.
    pub(super) samples: Vec<f32>,
}

impl Raw {
    /// Takes a pair of 10 ms blocks, interleaved, and returns them to send
    /// as the keys say, or with the key up too for the mic test's
    /// `preview`.
    pub(super) fn take(&mut self, pair: &[i16], preview: bool) -> Option<&[f32]> {
        let sending = keys(&mut self.talk).unwrap_or(true) || preview;
        self.pair(pair, sending, icebreak_audio::volume::microphone())
    }

    /// The pair at `volume`, in full scale, if `sending`.
    pub(super) fn pair(&mut self, pair: &[i16], sending: bool, volume: f32) -> Option<&[f32]> {
        self.level = decibels(pair) + 20.0 * volume.log10();
        self.samples.clear();
        self.samples.extend(
            pair.iter()
                .map(|sample| (f32::from(*sample) * volume / 32768.0).clamp(-1.0, 1.0)),
        );
        sending.then_some(&self.samples[..])
    }
}

/// Runs the microphone through a call's processing for [`GateMeter`]
/// until it stops. The level falls 90 dB a second, as the input menu's
/// does, and rises at once.
pub(super) fn measure(
    microphone: Option<&str>,
    shared: &MeterShared,
    playback: Option<SyncSender<Vec<i16>>>,
) -> Result<()> {
    if playback.is_some() {
        icebreak_audio::audio_io::raise_capture_priority();
    }
    // Voice settings start the meter again when these change.
    let modules = icebreak_audio::voice_modules::get();
    let channels = modules.channels();
    let mut stream = open_microphone(microphone, channels)?;
    if !modules.processed() {
        return measure_raw(&mut stream, shared, playback, channels);
    }
    let mut processing = Processing::new(None);
    processing.preview = playback.is_some();
    let mut blocks = [[0i16; BLOCK]; PAIR];
    let mut shown = f32::NEG_INFINITY;
    let mut silent = 0u32;
    while !shared.stop.load(Ordering::Relaxed) {
        let gain = icebreak_audio::voice_modules::get().boost();
        for block in &mut blocks {
            stream.read(block);
            boost(block, gain);
            // Nothing at all from the device, as a muted or wrong one
            // gives, before the processing makes its own quiet.
            silent = if block.iter().all(|sample| *sample == 0) {
                silent.saturating_add(1)
            } else {
                0
            };
            processing.hear(block);
        }
        processing.pair(&mut blocks, false);
        // Heard even in push to talk, or with the gate shut.
        if let Some(playback) = &playback
            && !shared.stop.load(Ordering::Relaxed)
        {
            for block in &blocks {
                let _ = playback.try_send(block.to_vec());
            }
        }
        shared.silent_blocks.store(silent, Ordering::Relaxed);
        // Two blocks' fall.
        shown = processing.level.max(shown - 1.8);
        shared.level.store(shown.to_bits(), Ordering::Relaxed);
        shared
            .open
            .store(processing.gate.is_open(), Ordering::Relaxed);
    }
    Ok(())
}

/// [`measure`] for the raw microphone: its level as it's sent, and whether
/// the keys send it.
pub(super) fn measure_raw(
    stream: &mut LastingInput<i16>,
    shared: &MeterShared,
    playback: Option<SyncSender<Vec<i16>>>,
    channels: u16,
) -> Result<()> {
    let mut raw = Raw::default();
    let mut pair = vec![0i16; PAIR * BLOCK * usize::from(channels)];
    let mut shown = f32::NEG_INFINITY;
    let mut silent = 0u32;
    while !shared.stop.load(Ordering::Relaxed) {
        let gain = icebreak_audio::voice_modules::get().boost();
        for block in pair.chunks_mut(BLOCK * usize::from(channels)) {
            stream.read(block);
            silent = if block.iter().all(|sample| *sample == 0) {
                silent.saturating_add(1)
            } else {
                0
            };
            boost(block, gain);
        }
        let sending = raw.take(&pair, playback.is_some()).is_some();
        if let Some(playback) = &playback
            && !shared.stop.load(Ordering::Relaxed)
        {
            for block in pair.chunks(BLOCK * usize::from(channels)) {
                let _ = playback.try_send(block.to_vec());
            }
        }
        shared.silent_blocks.store(silent, Ordering::Relaxed);
        shown = raw.level.max(shown - 1.8);
        shared.level.store(shown.to_bits(), Ordering::Relaxed);
        shared.open.store(sending, Ordering::Relaxed);
    }
    Ok(())
}

/// Opens the microphone on `thread` and sends its processed audio while
/// someone talks: the track plays while the gate is open and pauses
/// otherwise, so Discord shows speaking only during speech.
pub fn capture(
    thread: &MicrophoneThread,
    microphone: Option<&str>,
    reverse: Reverse,
    out: Microphone,
    track: Track,
) -> Result<Capture> {
    let (opened, result) = mpsc::sync_channel(1);
    let stop = Arc::new(AtomicBool::new(false));
    let talking = Arc::new(AtomicBool::new(false));
    thread.start(CaptureRequest {
        microphone: microphone.map(str::to_owned),
        reverse,
        out,
        track: track.clone(),
        stop: stop.clone(),
        talking: talking.clone(),
        opened,
    })?;
    result
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| anyhow!("The microphone didn't open in time."))?
        .context("Could not open your microphone. Check permissions or choose another device.")?;
    Ok(Capture {
        stop,
        talking,
        track,
    })
}
