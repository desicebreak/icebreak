use super::*;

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
    let mut processing = Processing::new(CHANNELS, None);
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
