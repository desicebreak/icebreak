use super::*;

/// The playback side's copy of what it played, for echo cancellation.
pub type Reverse = Arc<Mutex<Receiver<Vec<i16>>>>;

/// Plays the call through the chosen speakers until dropped.
pub struct Speakers {
    pub(super) stop: Arc<AtomicBool>,
}

impl Drop for Speakers {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The thread that runs a call's microphone, one [`capture`] after another.
/// Between them, while muted, it waits with the noise suppressor, which
/// isn't Send, so that unmuting or switching microphones doesn't load
/// DeepFilterNet again, 0.2 s of a core. It keeps the suppressor's 39 MiB
/// until the call drops it, which ends the thread.
#[derive(Default)]
pub struct MicrophoneThread(Mutex<Option<mpsc::Sender<CaptureRequest>>>);

/// What a capture needs, sent to the microphone thread.
pub(super) struct CaptureRequest {
    pub(super) microphone: Option<String>,
    pub(super) reverse: Reverse,
    pub(super) out: Microphone,
    pub(super) track: Track,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) talking: Arc<AtomicBool>,
    pub(super) opened: mpsc::SyncSender<Result<()>>,
}

impl MicrophoneThread {
    /// Hands `request` to the thread, starting it if it isn't running.
    pub(super) fn start(&self, request: CaptureRequest) -> Result<()> {
        let mut running = self.0.lock().unwrap();
        let request = match &*running {
            Some(requests) => match requests.send(request) {
                Ok(()) => return Ok(()),
                // A capture panicked and ended the thread.
                Err(mpsc::SendError(request)) => request,
            },
            None => request,
        };
        let (requests, waiting) = mpsc::channel::<CaptureRequest>();
        thread::Builder::new()
            .name("icebreak-discord-in".into())
            .spawn(move || {
                // Held up past the microphone's buffer by a game or a
                // stream's encoder, it loses audio, and the call sends
                // gaps: others hear a robotic voice.
                icebreak_audio::audio_io::raise_capture_priority();
                let mut denoiser = None;
                for request in waiting {
                    denoiser = request.run(denoiser);
                }
            })
            .context("could not start the Discord microphone")?;
        let _ = requests.send(request);
        *running = Some(requests);
        Ok(())
    }
}

/// Sends the processed microphone to the call until dropped.
pub struct Capture {
    pub(super) stop: Arc<AtomicBool>,
    pub(super) talking: Arc<AtomicBool>,
    pub(super) track: Track,
}

impl Capture {
    /// Whether the voice gate is open: the microphone hears speech.
    pub fn talking(&self) -> bool {
        self.talking.load(Ordering::Relaxed)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.track.pause();
    }
}

/// The Discord microphone's level as the voice gate hears it, after all the
/// processing, and whether the gate would be open: for setting the
/// sensitivity. It opens the microphone itself and sends nothing, so it works
/// outside calls and beside one. Can also play the processed input locally
/// to test the microphone, before the voice gate. Stops when dropped.
pub struct GateMeter {
    pub(super) shared: Arc<MeterShared>,
}

pub(super) struct MeterShared {
    /// RMS dBFS, as f32 bits, held a moment so speech reads steadily.
    pub(super) level: AtomicU32,
    pub(super) open: AtomicBool,
    pub(super) stop: AtomicBool,
    failed: AtomicBool,
    playback_failed: AtomicBool,
    /// How many blocks in a row the microphone gave nothing at all.
    pub(super) silent_blocks: AtomicU32,
}

impl GateMeter {
    /// Starts measuring `microphone`, a device id from
    /// [`icebreak_model::voice::State`], or the system default for `None`.
    /// With `listen`, plays it through `speaker` (or the default) as
    /// well, after the processing and before the gate. Tests
    /// (`test-fixtures`) open no device: it reads silence.
    pub fn start(microphone: Option<&str>, speaker: Option<&str>, listen: bool) -> Self {
        let shared = Arc::new(MeterShared {
            level: AtomicU32::new(f32::NEG_INFINITY.to_bits()),
            open: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            failed: AtomicBool::new(!AVAILABLE),
            playback_failed: AtomicBool::new(false),
            silent_blocks: AtomicU32::new(0),
        });
        if cfg!(feature = "test-fixtures") {
            return Self { shared };
        }
        let microphone = microphone.map(str::to_owned);
        // Keep capture independent of the speakers and bound preview latency.
        let playback = listen.then(|| {
            let (send, receive) = mpsc::sync_channel::<Vec<i16>>(4);
            // A stereo microphone plays back in stereo.
            let channels = icebreak_audio::voice_modules::get().channels();
            let speaker = speaker.map(str::to_owned);
            let worker = shared.clone();
            let spawned = thread::Builder::new()
                .name("icebreak-mic-test-playback".into())
                .spawn(move || {
                    let result = (|| -> Result<()> {
                        icebreak_audio::audio_io::raise_thread_priority("mic-test");
                        let mut output = icebreak_audio::audio_io::Output::<i16>::open(
                            speaker.as_deref(),
                            "Icebreak microphone test",
                            SAMPLE_RATE,
                            channels,
                            Some(Duration::from_millis(30)),
                        )?;
                        while !worker.stop.load(Ordering::Relaxed) {
                            match receive.recv_timeout(Duration::from_millis(50)) {
                                Ok(mut block) => {
                                    if worker.stop.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let volume = icebreak_audio::volume::speakers();
                                    for sample in &mut block {
                                        *sample = (f32::from(*sample) * volume)
                                            .clamp(-32768.0, 32767.0)
                                            as i16;
                                    }
                                    output.write(&block)?;
                                }
                                Err(RecvTimeoutError::Timeout) => continue,
                                Err(RecvTimeoutError::Disconnected) => break,
                            }
                        }
                        output.flush();
                        Ok(())
                    })();
                    if result.is_err() {
                        worker.playback_failed.store(true, Ordering::Relaxed);
                    }
                });
            if spawned.is_err() {
                shared.playback_failed.store(true, Ordering::Relaxed);
            }
            send
        });
        let worker = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("icebreak-gate-meter".into())
            .spawn(move || {
                if let Err(error) = measure(microphone.as_deref(), &worker, playback) {
                    tracing::warn!(%error, "could not measure the Discord microphone");
                    worker.failed.store(true, Ordering::Relaxed);
                }
            });
        if spawned.is_err() {
            shared.failed.store(true, Ordering::Relaxed);
        }
        Self { shared }
    }

    /// In RMS dBFS; minus infinity before the first block.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    /// Whether the gate would be open, sending the microphone.
    pub fn sending(&self) -> bool {
        self.shared.open.load(Ordering::Relaxed)
    }

    /// The microphone could not be opened or stopped delivering sound.
    pub fn failed(&self) -> bool {
        self.shared.failed.load(Ordering::Relaxed)
    }

    /// The speakers playing the microphone back couldn't open, or
    /// stopped.
    pub fn playback_failed(&self) -> bool {
        self.shared.playback_failed.load(Ordering::Relaxed)
    }

    /// The microphone has given nothing at all for two seconds (200
    /// blocks of 10 ms), as a muted or wrong device does, which Discord's
    /// mic test says.
    pub fn no_input(&self) -> bool {
        self.shared.silent_blocks.load(Ordering::Relaxed) >= 200
    }
}

impl Drop for GateMeter {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}
