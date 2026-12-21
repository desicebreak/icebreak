use super::*;

/// Tells Windows this process works in the displays' own pixels. Windows
/// gives a process that doesn't say so the pointer's place, and the screens'
/// places, scaled down by the display's scale, while a shared screen's
/// pictures come at full size: at 150 % libwebrtc would draw the pointer two
/// thirds of the way to where it is. Icebreak's window says so through winit;
/// the worker has no window. Windows 10 before 1703 lacks the call, so it's
/// looked up rather than linked.
#[cfg(windows)]
pub(super) fn see_real_pixels() {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::core::{s, w};
    type SetProcessDpiAwarenessContext = unsafe extern "system" fn(DPI_AWARENESS_CONTEXT) -> i32;
    // SAFETY: user32 stays loaded while the process runs, and the function
    // by that name has that signature. Static linking would prevent the
    // worker from starting on Windows versions without this entry point.
    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
            return;
        };
        let Some(set) = GetProcAddress(user32, s!("SetProcessDpiAwarenessContext")) else {
            return;
        };
        let set: SetProcessDpiAwarenessContext = std::mem::transmute(set);
        if set(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            tracing::warn!("the stream worker works in scaled pixels");
        }
    }
}

/// What the worker needs of the application that starts it, which sits above
/// this crate: its TLS provider and its log. Until [`set_host`] is called, the
/// worker shares its parent's standard error and starts no TLS.
#[derive(Clone, Copy)]
pub struct Host {
    /// Installs the TLS provider the stream connection uses.
    pub init_tls: fn() -> Result<()>,
    /// Routes the worker's output through the parent's log level.
    pub configure: fn(&mut Command),
    /// Drains the worker's standard error into the parent's log.
    pub forward_stderr: fn(std::process::ChildStderr) -> std::io::Result<()>,
}

pub(super) static HOST: std::sync::OnceLock<Host> = std::sync::OnceLock::new();

/// Gives the workers the application's TLS and log; the first call stays.
pub fn set_host(host: Host) {
    let _ = HOST.set(host);
}

/// Runs this process as a stream worker until its job ends.
pub fn run() -> Result<()> {
    #[cfg(windows)]
    see_real_pixels();
    // The stream connection uses TLS; nothing else here has started it.
    if let Some(host) = HOST.get() {
        let _ = (host.init_tls)();
    }
    if std::env::var_os(FRAME_LINES).is_some() {
        icebreak_model::frames::tell_each_frame(|| {
            let mut output = std::io::stdout().lock();
            let _ = writeln!(output, "{}", icebreak_model::frames::FRAME_LINE);
            let _ = output.flush();
        });
    }
    let mut output = std::io::stdout();
    serve(Box::new(BufReader::new(std::io::stdin())), &mut |report| {
        // Icebreak is gone if this fails; the job ends when its input closes.
        let _ = writeln!(
            output,
            "{}",
            serde_json::to_string(&report).unwrap_or_default()
        );
        let _ = output.flush();
    });
    Ok(())
}

pub(super) fn serve(mut input: Box<dyn BufRead + Send>, report: &mut dyn FnMut(Report)) {
    let mut line = String::new();
    let job = match input.read_line(&mut line) {
        Ok(_) => {
            serde_json::from_str::<Job>(&line).map_err(|error| anyhow!("unknown job: {error}"))
        }
        Err(error) => Err(error.into()),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let stopper = stop.clone();
    let (controls, received) = channel::channel();
    // Reading stdin blocks, so a thread waits for controls, the stop line or the end.
    std::thread::spawn(move || {
        for line in input.lines() {
            let Ok(line) = line else { break };
            if line.trim() == "stop" {
                break;
            }
            match serde_json::from_str::<Control>(&line) {
                Ok(control) => {
                    let _ = controls.send(control);
                }
                Err(error) => tracing::warn!(%error, "unknown stream worker control"),
            }
        }
        stopper.store(true, Ordering::Relaxed);
    });
    let result = job.and_then(|job| match job {
        Job::Share {
            source,
            hide_cursor,
            audio,
            frames,
            width,
            height,
            fps,
            effort,
            hardware,
            gpu_effort,
            enhanced_preview,
            gpu,
            engines: found,
        } => {
            #[cfg(not(target_os = "linux"))]
            let _ = (&gpu, found);
            let fps = share_fps(fps);
            let sink = Sink {
                writer: Writer::open(&frames)?,
                controls: received,
                server: None,
                sound: if source == Source::TestPattern {
                    StreamAudio::Off
                } else {
                    audio
                },
                audio_error: None,
                video: None,
                bounds: (width, height),
                fps,
                effort,
                hardware: hardware.then_some(gpu_effort),
                enhanced_preview,
                next_local_preview: None,
                preview_scratch: Vec::new(),
                started: Instant::now(),
                streaming: false,
                preview_due: None,
                thumbnail: None,
                lost: None,
                captured: None,
            };
            report(Report::Ready);
            match source {
                // On Linux the test pattern encodes on a GPU where one
                // encodes, and on the CPU, with x264, where none does.
                #[cfg(target_os = "linux")]
                Source::TestPattern => match gpu_share::found(found, gpu.as_ref(), report) {
                    Ok(engines) => {
                        let gpu = gpu.as_ref();
                        let found = Some(engines);
                        gpu_share::start(source, found, gpu, sink, hide_cursor, &stop, report)
                    }
                    Err(_) => test_pattern(sink, &stop, report),
                },
                #[cfg(not(target_os = "linux"))]
                Source::TestPattern => test_pattern(sink, &stop, report),
                // On Linux every screen, window and camera encodes on a GPU,
                // or not at all, but the test pattern camera.
                #[cfg(target_os = "linux")]
                source if gpu_share::takes(&source) => {
                    let gpu = gpu.as_ref();
                    gpu_share::start(source, found, gpu, sink, hide_cursor, &stop, report)
                }
                source => {
                    // Switched to what a GPU share takes, the CPU's capture
                    // hands it over.
                    let handed = capture_screen(source, sink, hide_cursor, &stop, report)?;
                    #[cfg(target_os = "linux")]
                    if let Some((source, sink)) = handed {
                        let gpu = gpu.as_ref();
                        return gpu_share::start(
                            source,
                            None,
                            gpu,
                            sink,
                            hide_cursor,
                            &stop,
                            report,
                        );
                    }
                    #[cfg(not(target_os = "linux"))]
                    let _ = handed;
                    Ok(())
                }
            }
        }
        Job::Watch {
            server,
            frames,
            width,
            height,
            speakers,
            deafened,
            volume,
            gpu,
            sound_only,
        } => {
            let writer = Writer::open(&frames)?;
            report(Report::Ready);
            let hearing = Arc::new(AtomicBool::new(!deafened));
            let sound = Sound {
                speakers,
                hearing,
                volume: Arc::new(stream_audio::Volume::new(volume)),
                controls: received,
            };
            let shows = Shows {
                bounds: (width, height),
                gpu,
                sound_only,
            };
            watch(server, writer, shows, sound, &stop, report)
        }
        Job::Play {
            file,
            size,
            frames,
            width,
            height,
            speakers,
            volume,
            audio,
        } => {
            let writer = Writer::open(&frames)?;
            report(Report::Ready);
            let job = crate::video_player::Playing {
                path: file,
                size,
                width,
                height,
                sound: true,
                audio,
                speakers,
                volume,
            };
            crate::video_player::play(job, writer, received, &stop, report)
        }
        Job::Glance {
            screens,
            windows,
            width,
            height,
        } => {
            report(Report::Ready);
            glance(&screens, &windows, width, height, &stop, report);
            Ok(())
        }
    });
    report(Report::Ended {
        error: result.err().map(|error| format!("{error:#}")),
    });
}
