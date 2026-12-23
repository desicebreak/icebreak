use super::*;

use std::process::Command;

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

/// A worker process's side of its pipes: reads the job from `input`, then
/// controls, until a stop line or the end of input, and runs the job.
pub(super) fn serve(mut input: Box<dyn BufRead + Send>, report: &mut dyn FnMut(Report)) {
    let mut line = String::new();
    let job = match input.read_line(&mut line) {
        Ok(_) => {
            serde_json::from_str::<Job>(&line).map_err(|error| anyhow!("unknown job: {error}"))
        }
        Err(error) => Err(error.into()),
    };
    let job = match job {
        Ok(job) => job,
        Err(error) => {
            report(Report::Ended {
                error: Some(format!("{error:#}")),
            });
            return;
        }
    };
    // The cameras' frames follow on the input as they are, not as lines.
    #[cfg(target_os = "linux")]
    if let Job::Cameras { gpu } = &job {
        report(Report::Ready);
        let result = super::cameras::decode(&mut input, gpu, report);
        report(Report::Ended {
            error: result.err().map(|error| format!("{error:#}")),
        });
        return;
    }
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
    work(job, None, received, &stop, report);
}

/// Runs `job` until it ends or `stop` is set, reporting what it does and
/// last [`Report::Ended`]. Its frames go to `writer`, or to the file the job
/// names when a process has none.
pub(super) fn work(
    job: Job,
    writer: Option<Writer>,
    controls: channel::Receiver<Control>,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) {
    // While it shares or watches, Windows must not park this process, and its
    // timer has to wake the pacing every millisecond rather than every 15.6.
    let _full_speed = icebreak_audio::audio_io::FullSpeed::hold();
    let result = perform(job, writer, controls, stop, report);
    report(Report::Ended {
        error: result.err().map(|error| format!("{error:#}")),
    });
}

/// [`work`]'s job itself.
fn perform(
    job: Job,
    writer: Option<Writer>,
    controls: channel::Receiver<Control>,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let frames_at = |path: &std::path::Path| match writer {
        Some(writer) => Ok(writer),
        None => Writer::open(path),
    };
    match job {
        Job::Share {
            source,
            hide_cursor,
            audio,
            frames,
            width,
            height,
            fps,
            ceiling,
            effort,
            hardware,
            enhanced_preview,
            gpu,
            engines: found,
        } => {
            #[cfg(not(target_os = "linux"))]
            let _ = (&gpu, found);
            // Linux encodes on a GPU only, which has one setting.
            #[cfg(target_os = "linux")]
            let _ = (effort, hardware);
            let fps = share_fps(fps);
            let sink = Sink {
                writer: frames_at(&frames)?,
                controls,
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
                ceiling,
                #[cfg(not(target_os = "linux"))]
                effort,
                #[cfg(not(target_os = "linux"))]
                hardware,
                enhanced_preview,
                next_local_preview: None,
                preview_scratch: Vec::new(),
                started: Instant::now(),
                streaming: false,
                preview_due: None,
                thumbnail: None,
                lost: None,
                captured: None,
                left_card: None,
                delivery: None,
                adapter: None,
            };
            report(Report::Ready);
            // On Linux everything shared encodes on a GPU, or not at all.
            #[cfg(target_os = "linux")]
            let shared =
                gpu_share::start(source, found, gpu.as_ref(), sink, hide_cursor, stop, report);
            #[cfg(not(target_os = "linux"))]
            let shared = match source {
                Source::TestPattern => test_pattern(sink, stop, report),
                source => share_screen(source, sink, hide_cursor, stop, report),
            };
            shared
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
            let writer = frames_at(&frames)?;
            report(Report::Ready);
            let hearing = Arc::new(AtomicBool::new(!deafened));
            let sound = Sound {
                speakers,
                hearing,
                volume: Arc::new(stream_audio::Volume::new(volume)),
                controls,
            };
            let shows = Shows {
                bounds: (width, height),
                gpu,
                sound_only,
            };
            watch(server, writer, shows, sound, stop, report)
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
            gpu,
        } => {
            let writer = frames_at(&frames)?;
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
                gpu: video_gpu(gpu),
            };
            crate::video_player::play(job, writer, controls, stop, report)
        }
        Job::Glance {
            screens,
            windows,
            width,
            height,
        } => {
            report(Report::Ready);
            glance(&screens, &windows, width, height, stop, report);
            Ok(())
        }
        // Served by `serve`, whose input carries the cameras' frames.
        Job::Cameras { .. } => Err(anyhow!("cameras decode only in a worker process on Linux")),
    }
}

/// The GPU a video file decodes on, with the socket the window handed this
/// worker.
#[cfg(target_os = "linux")]
fn video_gpu(target: Option<GpuTarget>) -> Option<crate::video_player::VideoGpu> {
    let target = target?;
    Some(crate::video_player::VideoGpu {
        node: icebreak_media_hw::linux::RenderNode::at(&target.node),
        importable: target.importable,
        sender: icebreak_media_hw::linux::FrameSender::from_env()?,
    })
}

#[cfg(not(target_os = "linux"))]
fn video_gpu(_: Option<GpuTarget>) -> Option<crate::video_player::VideoGpu> {
    None
}
