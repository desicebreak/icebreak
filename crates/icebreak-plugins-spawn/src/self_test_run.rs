use super::*;

impl SelfTestRun {
    /// Whether the helper read the plugin store.
    pub fn read_store(&self) -> bool {
        self.output.lines().any(|line| line == "store=ok")
    }
}

/// What an exit code means, for the codes a helper that never reported ends
/// with.
pub fn exit_meaning(code: u32) -> &'static str {
    match code {
        0xC000_0142 => {
            "STATUS_DLL_INIT_FAILED: a DLL's start-up routine failed before the helper's own code ran (in an AppContainer or a job without the desktop, typically user32 or gdi32 that can't reach a window station or desktop)"
        }
        0xC000_0135 => {
            "STATUS_DLL_NOT_FOUND: a DLL the helper imports could not be found or opened"
        }
        0xC000_0022 => "STATUS_ACCESS_DENIED: the process was refused something it needed to start",
        0xC000_0005 => "STATUS_ACCESS_VIOLATION: it crashed",
        0xC000_0409 => "STATUS_STACK_BUFFER_OVERRUN / fail fast: it aborted itself",
        0xC000_0017 | 0xC000_012D => "out of memory or commit (the job's ceiling?)",
        101 => "a Rust panic",
        _ => "",
    }
}

/// The self-test's line for a start that wasn't taken: the real reason, not
/// a guess. `name` is the start's name.
pub fn failed_start_line(name: &str, run: &SelfTestRun) -> String {
    let mut line = String::new();
    if let Some(why) = &run.container_failure {
        let _ = write!(
            line,
            "{name}: the AppContainer could not be made ({why}), so this start ran without one; "
        );
    } else {
        let _ = write!(line, "{name}: ");
    }
    if run.output.lines().any(|line| line.starts_with("store=")) {
        line.push_str("it started but could not read the plugin store:\n");
        line.push_str(run.output.trim());
    } else {
        line.push_str("the helper ended before it reported anything");
        match run.exit {
            Some(code) => {
                let _ = write!(line, " (exit code {code:#010X}");
                let meaning = exit_meaning(code);
                if !meaning.is_empty() {
                    let _ = write!(line, ", {meaning}");
                }
                line.push(')');
            }
            None => line.push_str(" (its exit code could not be read)"),
        }
        if !run.output.trim().is_empty() {
            let _ = write!(line, "; it printed: {}", run.output.trim());
        }
    }
    if !run.stderr.trim().is_empty() {
        let _ = write!(line, "; its last error output: {}", run.stderr.trim());
    }
    line
}

/// Runs the helper's `selftest` at each start of [`START_PLAN`], strongest
/// first, and returns the first at which it reads the plugin store, writing a
/// canary file the way a plugin is written first so an empty store tests
/// something. Each start passed over is logged with its real reason: the
/// AppContainer not made, the helper dying before it reported (its exit code),
/// or the store unreadable (what the helper said of its token and the file).
#[cfg(windows)]
pub(super) fn choose_start(program: &Path, confine: &Confine) -> Start {
    let _ = std::fs::create_dir_all(&confine.store);
    let _ = std::fs::write(confine.store.join(".canary"), b"icebreak canary\n");
    let mut said = Vec::new();
    // A container start whose container couldn't be made ran as the plain
    // level-0 start already; that one isn't run twice. A container that was
    // made and then died says nothing about the plain start, which runs.
    let mut plain_tried = false;
    let mut chosen = None;
    for start in START_PLAN {
        if !start.container && start.level == 0 && plain_tried {
            continue;
        }
        let name = if start.container {
            format!("level {} in an AppContainer", start.level)
        } else {
            format!("level {} without an AppContainer", start.level)
        };
        match selftest(program, &confine_for(confine, start), start) {
            Ok(run) => {
                if start.container && !run.contained {
                    plain_tried = true;
                }
                // What really ran: a container start may have fallen back.
                let ran = Start {
                    container: run.contained,
                    level: start.level,
                };
                if run.read_store() {
                    chosen = Some(ran);
                    break;
                }
                let line = failed_start_line(&name, &run);
                tracing::warn!("the helper's self-test passed over a start: {line}");
                said.push(line);
            }
            Err(error) => {
                tracing::warn!(level = start.level, container = start.container, %error, "the helper's self-test did not finish");
                said.push(format!("{name}: {error}"));
            }
        }
    }
    let note = match chosen {
        Some(start) if start == START_PLAN[0] => None,
        Some(start) => Some(format!(
            "the helper runs {} because each stronger start failed:\n{}",
            start.describe(),
            said.join("\n")
        )),
        None => Some(format!(
            "no start could read the plugin store:\n{}",
            said.join("\n")
        )),
    };
    if let Some(note) = &note {
        tracing::warn!("{note}");
    }
    set_selftest_note(note);
    let chosen = chosen.unwrap_or(START_PLAN[START_PLAN.len() - 1]);
    *CHOSEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(chosen);
    chosen
}

/// One `selftest` run: what it printed and how it ended, or why it didn't
/// finish. Its standard error goes to a temporary file whose tail is kept.
#[cfg(windows)]
pub(super) fn selftest(
    program: &Path,
    confine: &Confine,
    start: Start,
) -> Result<SelfTestRun, String> {
    fn read_output(mut pipe: impl std::io::Read) -> String {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        String::from_utf8(bytes)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
    }

    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let arguments = [
        OsString::from("selftest"),
        OsString::from(start.level.to_string()),
        confine.store.clone().into_os_string(),
        confine.cache.clone().into_os_string(),
    ];
    let stderr_path = std::env::temp_dir().join(format!(
        "icebreak-selftest-{}-{}.log",
        std::process::id(),
        COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let stderr = File::create(&stderr_path).map_or(Stderr::Null, Stderr::File);
    if start.container {
        set_container_failure(None);
    }
    let launched = launch_at(program, &arguments, &environment(), stderr, confine, start);
    let container_failure = if start.container {
        container_failure()
    } else {
        None
    };
    let Helper {
        mut child,
        stdin,
        stdout,
        job: _job,
    } = launched.map_err(|error| format!("{error:#}"))?;
    drop(stdin);
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(read_output(stdout));
    });
    let result = match receiver.recv_timeout(std::time::Duration::from_secs(20)) {
        Ok(output) => {
            let exit = child
                .wait()
                .ok()
                .and_then(|status| status.code())
                .map(|code| code as u32);
            Ok(SelfTestRun {
                output,
                exit,
                stderr: String::new(),
                contained: start.container && container_failure.is_none(),
                container_failure,
            })
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            Err("it didn't finish in 20 seconds".to_owned())
        }
    };
    let tail = std::fs::read_to_string(&stderr_path)
        .map(|text| {
            let lines: Vec<&str> = text.lines().collect();
            lines[lines.len().saturating_sub(5)..].join(" | ")
        })
        .unwrap_or_default();
    let _ = std::fs::remove_file(&stderr_path);
    result.map(|run| SelfTestRun {
        stderr: tail,
        ..run
    })
}

/// The helper's environment: nothing of the parent's but what it needs.
pub fn environment() -> Vec<(OsString, OsString)> {
    // Keep any background worker pool small: plugins are a side feature and
    // must not take every core.
    let mut pairs = vec![(OsString::from("RAYON_NUM_THREADS"), OsString::from("2"))];
    if let Some(level) = std::env::var_os("ICEBREAK_LOG") {
        pairs.push((OsString::from("ICEBREAK_LOG"), level));
    }
    #[cfg(windows)]
    for key in WINDOWS_ENVIRONMENT {
        if let Some(value) = std::env::var_os(key) {
            pairs.push((OsString::from(*key), value));
        }
    }
    pairs
}

/// What a Windows helper is given of Icebreak's environment, besides the two
/// above: where Windows and the person's profile are, nothing else (no token,
/// no PATH). `SystemRoot` for Winsock and the loader. The profile folders for
/// the AppContainer start: `CreateProcessW` points `TEMP`, `TMP`,
/// `LOCALAPPDATA` and the like at the container's own folder, looking them up
/// in the block it is given, and refuses a block without them with error 203
/// ("the system could not find the environment option that was entered").
/// They name folders the container can't open anyway.
pub const WINDOWS_ENVIRONMENT: &[&str] = &[
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ProgramData",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
    "USERNAME",
    "USERDOMAIN",
    "COMPUTERNAME",
];

/// Starts `program` with `arguments` and exactly `environment`, its stdin and
/// stdout as pipes, confined as this platform's parent can.
///
/// Public so a Windows test can run `icebreak-plugins sandbox-check` through
/// the same walls the real helper gets.
pub fn launch(
    program: &Path,
    arguments: &[OsString],
    environment: &[(OsString, OsString)],
    stderr: Stderr,
    confine: &Confine,
) -> Result<Helper> {
    launch_at(
        program,
        arguments,
        environment,
        stderr,
        confine,
        START_PLAN[0],
    )
}

/// [`launch`] as `start` says: in an AppContainer only when it says so (the
/// self-test may have found one that left the helper unable to read its
/// store), falling back to the ordinary start when the container can't be
/// made.
pub(super) fn launch_at(
    program: &Path,
    arguments: &[OsString],
    environment: &[(OsString, OsString)],
    stderr: Stderr,
    confine: &Confine,
    start: Start,
) -> Result<Helper> {
    #[cfg(windows)]
    if start.container {
        match windows::launch(program, arguments, environment, &stderr, confine) {
            Ok(helper) => {
                set_container_failure(None);
                return Ok(helper);
            }
            Err(error) => {
                tracing::warn!(
                    error = %format!("{error:#}"),
                    "the plugin helper could not be started in an AppContainer; it runs in the job alone"
                );
                set_container_failure(Some(format!("{error:#}")));
            }
        }
    }
    #[cfg(not(windows))]
    let _ = start;
    plain(program, arguments, environment, stderr, confine)
}

/// Why the last start could not use an AppContainer, for the sandbox check:
/// the helper only knows it isn't in one.
pub(super) static CONTAINER_FAILURE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows has an AppContainer")
)]
pub(super) fn set_container_failure(why: Option<String>) {
    *CONTAINER_FAILURE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = why;
}

/// The reason the AppContainer could not be made, if the last start went
/// without one.
pub fn container_failure() -> Option<String> {
    CONTAINER_FAILURE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// The ordinary start: `std`'s `Command`, which is the whole story on Linux,
/// and on Windows the fallback that still gets the job object.
pub(super) fn plain(
    program: &Path,
    arguments: &[OsString],
    environment: &[(OsString, OsString)],
    stderr: Stderr,
    confine: &Confine,
) -> Result<Helper> {
    let build = |breakaway: bool| {
        let mut command = command(program);
        command
            .args(arguments)
            .env_clear()
            .envs(environment.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr.stdio());
        #[cfg(windows)]
        if breakaway {
            use std::os::windows::process::CommandExt;
            // Out of whatever job Icebreak itself was started in (a launcher's,
            // a terminal's), so the helper's own job can hold it: a process
            // that is in another job often can't be put in a second one.
            command.creation_flags(windows::CREATE_NO_WINDOW | windows::CREATE_BREAKAWAY_FROM_JOB);
        }
        #[cfg(not(windows))]
        let _ = breakaway;
        command
    };
    // Breaking away is refused (access denied) by a job that doesn't allow
    // it, and that is no reason to go without the helper: it starts again
    // inside that job.
    #[cfg(windows)]
    let mut child = match build(true).spawn() {
        Ok(child) => child,
        Err(error) => {
            tracing::warn!(%error, "the plugin helper could not break away from Icebreak's job; starting it inside it");
            build(false)
                .spawn()
                .with_context(|| format!("could not start {}", program.display()))?
        }
    };
    #[cfg(not(windows))]
    let mut child = build(false)
        .spawn()
        .with_context(|| format!("could not start {}", program.display()))?;
    let stdin = child
        .stdin
        .take()
        .context("the plugin helper has no standard input")?;
    let stdout = child
        .stdout
        .take()
        .context("the plugin helper has no standard output")?;
    let job = job_for(&child, confine);
    Ok(Helper {
        child: Process(Inner::Std(child)),
        stdin: into_file(stdin),
        stdout: into_file(stdout),
        job,
    })
}

/// A pipe end as a plain file, which reads and writes the same bytes.
#[cfg(unix)]
pub(super) fn into_file<P: Into<std::os::fd::OwnedFd>>(pipe: P) -> File {
    File::from(pipe.into())
}

#[cfg(windows)]
pub(super) fn into_file<P: Into<std::os::windows::io::OwnedHandle>>(pipe: P) -> File {
    File::from(pipe.into())
}

/// The job for a helper `std` started: made and assigned after the fact on
/// Windows, which leaves the helper's first milliseconds outside it. Those
/// run the helper's own code (no guest exists before the parent's first
/// frame, which waits for `Ready`), so nothing untrusted runs unconfined.
#[cfg(windows)]
pub(super) fn job_for(child: &Child, confine: &Confine) -> Job {
    use std::os::windows::io::AsRawHandle;
    match windows::JobHandle::new(job_memory_limit(confine.memory_bytes))
        .and_then(|job| job.assign(child.as_raw_handle()).map(|()| job))
    {
        Ok(job) => Job(Some(job)),
        Err(error) => {
            tracing::warn!(%error, "the plugin helper runs outside a job object");
            Job(None)
        }
    }
}

#[cfg(not(windows))]
pub(super) fn job_for(_child: &Child, _confine: &Confine) -> Job {
    Job()
}

/// A command that runs the helper at `program`, with no console window.
///
/// The helper is built as a console program, so a windowed parent starting it
/// on Windows gets a new console window for it unless it says
/// `CREATE_NO_WINDOW` (the updater's installer is started the same way, in
/// `src/update/install.rs`). Its pipes are unaffected: the flag only stops the
/// console from being made. Elsewhere this is `Command::new`.
pub fn command(program: &Path) -> Command {
    #[cfg_attr(
        not(windows),
        allow(unused_mut, reason = "only Windows has a flag to set")
    )]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows::CREATE_NO_WINDOW);
    }
    command
}

/// Where the helper should be, whether or not it is there.
///
/// `ICEBREAK_PLUGINS` names it outright, which is how a build of the helper in a
/// target directory is tried without installing it. Otherwise it sits beside
/// the running Icebreak, which is where a package puts it, and keeps it the same
/// version as the window it talks to.
pub fn program() -> Result<PathBuf> {
    if let Some(program) = std::env::var_os("ICEBREAK_PLUGINS") {
        let program = PathBuf::from(program);
        if !program.is_file() {
            bail!(
                "ICEBREAK_PLUGINS names {}, which isn't a file",
                program.display()
            );
        }
        return Ok(program);
    }
    let beside = running_dir()?.join(PROGRAM);
    if !beside.is_file() {
        bail!("{} isn't installed, so plugins can't run", beside.display());
    }
    Ok(beside)
}

/// The directory the running Icebreak was started from.
///
/// On Linux this reads `/proc/self/exe` rather than asking for the current
/// executable, because an update replaces Icebreak's file: the path through
/// `/proc` still names the directory the package installed into, while the
/// answered path names a file that no longer exists.
pub(super) fn running_dir() -> Result<PathBuf> {
    let exe = if cfg!(target_os = "linux") {
        let exe = std::fs::read_link("/proc/self/exe").context("could not find Icebreak")?;
        // A deleted binary is reported as `/path/to/icebreak (deleted)`.
        match exe
            .to_str()
            .and_then(|path| path.strip_suffix(" (deleted)"))
        {
            Some(stripped) => PathBuf::from(stripped),
            None => exe,
        }
    } else {
        std::env::current_exe().context("could not find Icebreak")?
    };
    exe.parent()
        .map(Path::to_path_buf)
        .context("Icebreak has no directory to look for the plugin helper in")
}

/// What to do after the helper ended without being asked to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Start it again after this long. The wait grows with each crash, so a
    /// helper that dies on every input can't spin the disk and the CPU.
    After(Duration),
    /// Stop trying, with a sentence for the person: this many crashes inside
    /// one window means the fault is not a hiccup.
    Off(String),
}

/// Counts the helper's crashes inside [`limits::CRASH_WINDOW_MS`] and decides
/// what the next start should be.
///
/// Only crashes that the parent didn't ask for are recorded: a helper that exits
/// because nothing is left to run is doing its job.
#[derive(Debug, Default)]
pub struct Restarts {
    pub(super) crashes: Vec<Instant>,
}

impl Restarts {
    pub fn new() -> Self {
        Restarts::default()
    }

    /// Records that the helper ended on its own, and says what happens next.
    pub fn crashed(&mut self, now: Instant) -> Next {
        let window = Duration::from_millis(limits::CRASH_WINDOW_MS);
        self.crashes.retain(|at| now.duration_since(*at) < window);
        self.crashes.push(now);
        let count = self.crashes.len() as u32;
        if count >= limits::MAX_CRASHES {
            return Next::Off(format!(
                "the plugin helper stopped {count} times in {} seconds",
                limits::CRASH_WINDOW_MS / 1000
            ));
        }
        let wait = limits::RESTART_BACKOFF_MS
            [(count as usize - 1).min(limits::RESTART_BACKOFF_MS.len() - 1)];
        Next::After(Duration::from_millis(wait))
    }
}
