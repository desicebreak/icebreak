//! The worker as a process of its own, `icebreak --stream-worker`, where a
//! system lets an app start one: its crash ends only itself, and its memory
//! goes back as it exits. Jobs and reports cross its pipes as JSON lines.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, ExitStatus, Stdio},
};

use super::{serve::HOST, worker::STOP_WAIT, *};

/// A running worker process. Dropping it stops the worker.
pub(super) struct Process {
    /// Shared with the thread reading its reports, which waits on it when
    /// it ends without saying so.
    child: Arc<Mutex<Child>>,
    stdin: Option<ChildStdin>,
}

/// The window's GPU for a worker process, and the end of the socket the
/// worker sends the window its pictures over.
#[cfg(target_os = "linux")]
pub(super) type WindowGpu = Option<(GpuTarget, std::os::fd::OwnedFd)>;
#[cfg(not(target_os = "linux"))]
pub(super) type WindowGpu = Option<(GpuTarget, ())>;

/// Starts `program` as the worker of `job`, its reports going to `relay`.
pub(super) fn start(
    program: PathBuf,
    job: &Job,
    gpu: WindowGpu,
    mut relay: Relay,
) -> Result<Process> {
    let mut command = Command::new(program);
    command
        .arg(ARGUMENT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    if let Some(host) = HOST.get() {
        (host.configure)(&mut command);
    }
    if icebreak_model::picture::wakes_for_frames() {
        command.env(FRAME_LINES, "1");
    }
    hand_gpu(&mut command, gpu);
    let spawned = command.spawn();
    // The worker's ends of anything handed over close here with it.
    drop(command);
    let mut child = spawned.context("could not start the stream worker")?;
    let mut stdin = child.stdin.take();
    let stdout = child.stdout.take();
    if let Some(stderr) = child.stderr.take()
        && let Some(host) = HOST.get()
    {
        (host.forward_stderr)(stderr).context("could not read the stream worker's diagnostics")?;
    }
    let line = serde_json::to_string(job)?;
    if let Some(stdin) = stdin.as_mut() {
        writeln!(stdin, "{line}").context("could not reach the stream worker")?;
    }
    let child = Arc::new(Mutex::new(child));
    let waited = child.clone();
    // The caller's, so a test's logger hears this thread too.
    let dispatch = tracing::dispatcher::get_default(Clone::clone);
    std::thread::Builder::new()
        .name("icebreak-stream-reports".into())
        .spawn(move || {
            let _logging = tracing::dispatcher::set_default(&dispatch);
            for line in stdout
                .into_iter()
                .flat_map(|stdout| BufReader::new(stdout).lines().map_while(Result::ok))
            {
                if line == icebreak_model::frames::FRAME_LINE {
                    icebreak_model::picture::frame_made();
                    continue;
                }
                match serde_json::from_str::<Report>(&line) {
                    Ok(report) => {
                        if !relay.report(report) {
                            return;
                        }
                    }
                    Err(error) => tracing::warn!(%error, "unknown stream worker report"),
                }
            }
            relay.gone(|| exited(&waited));
        })
        .context("could not start the stream worker")?;
    Ok(Process { child, stdin })
}

impl Process {
    /// Its standard input, for a job that takes more than lines.
    pub(super) fn input(&mut self) -> Result<&mut ChildStdin> {
        self.stdin.as_mut().context("the stream worker has stopped")
    }

    pub(super) fn tell(&mut self, control: &Control) -> Result<()> {
        let line = serde_json::to_string(control)?;
        writeln!(self.input()?, "{line}").context("could not reach the stream worker")?;
        Ok(())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = writeln!(stdin, "stop");
        }
        let Ok(mut child) = self.child.lock() else {
            return;
        };
        // The worker checks for the stop between frames.
        let deadline = Instant::now() + STOP_WAIT;
        while Instant::now() < deadline {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        tracing::warn!("the stream worker didn't stop; ending it");
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// The Icebreak that's running, to start as the worker. On Linux that's
/// `/proc/self/exe`, which still opens after a rebuild or an update replaced
/// Icebreak's file, where its path names a deleted file; it also keeps the worker
/// the same version as the window it talks to.
pub(super) fn running_icebreak() -> Result<PathBuf> {
    if cfg!(target_os = "linux") {
        return Ok(PathBuf::from("/proc/self/exe"));
    }
    std::env::current_exe().context("could not find Icebreak to start streaming")
}

/// How the worker ended, once its output closed: it has exited by then, or
/// is about to.
fn exited(child: &Mutex<Child>) -> String {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let waited = child.lock().map(|mut child| child.try_wait());
        match waited {
            Ok(Ok(Some(status))) => return how(status),
            Ok(Ok(None)) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(Ok(None)) => return "still running".into(),
            Ok(Err(error)) => return format!("unknown ({error})"),
            Err(_) => return "unknown".into(),
        }
    }
}

/// An exit status for the log: the signal that killed it on Unix, such as
/// `signal=11 (SIGSEGV)`, or its exit code.
pub(super) fn how(status: ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            let core = if status.core_dumped() {
                ", core dumped"
            } else {
                ""
            };
            return match signal_name(signal) {
                Some(name) => format!("signal={signal} ({name}{core})"),
                None => format!("signal={signal}{core}"),
            };
        }
    }
    match status.code() {
        // Windows reports a crash as an NTSTATUS code, such as 0xC0000005
        // for an access violation.
        #[cfg(windows)]
        Some(code) if code < 0 => format!("code={code} ({:#010X})", code as u32),
        Some(code) => format!("code={code}"),
        None => status.to_string(),
    }
}

/// The name of a signal that commonly ends a process.
#[cfg(unix)]
fn signal_name(signal: i32) -> Option<&'static str> {
    Some(match signal {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        #[cfg(target_os = "linux")]
        7 => "SIGBUS",
        #[cfg(not(target_os = "linux"))]
        10 => "SIGBUS",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        15 => "SIGTERM",
        _ => return None,
    })
}

/// Hands the worker the window's GPU: names its libva driver, which a host
/// may set for another GPU, and gives it its end of the socket.
#[cfg(target_os = "linux")]
fn hand_gpu(command: &mut Command, gpu: WindowGpu) {
    if let Some((target, worker_end)) = gpu {
        let node = icebreak_media_hw::linux::RenderNode::at(target.node);
        if let Some(driver) = node.va_driver() {
            command.env("LIBVA_DRIVER_NAME", driver);
        }
        icebreak_media_hw::linux::channel::hand_to_child(command, worker_end);
    }
}

#[cfg(not(target_os = "linux"))]
fn hand_gpu(_: &mut Command, _: WindowGpu) {}
