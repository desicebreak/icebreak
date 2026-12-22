//! Starting the `icebreak-plugins` helper, and starting it again after a crash.
//!
//! The helper is disposable. It is started the first time a plugin has
//! something to do and ends with the last instance, so an Icebreak whose plugins
//! are all idle pays neither its memory nor its threads, and one that crashed
//! can be replaced by a fresh process rather than repaired.
//!
//! It is started with an empty environment so an inherited environment never
//! hands the helper the Discord token Icebreak was started with, which the
//! design says it never sees. Only what the helper needs is passed: its log
//! level so its warnings land in the same log as the app's. On Windows
//! `SystemRoot` is kept too, because parts of Win32 (Winsock's providers, some
//! of the DLLs the loader finds by it) look for it and fail without it.
//!
//! On Linux the helper confines itself (`icebreak-plugin-host`'s `sandbox`), so
//! it is started like any process. Windows has no call a process
//! confines itself with, so there the parent builds the walls before the first
//! instruction runs ([`windows`]): the helper is created suspended inside an
//! **AppContainer**, a token that reaches only the files its SID is granted (the
//! store to read, the cache directory to write, the helper's own folder to run
//! from) and no network, and inside a **job object** that ends with Icebreak's
//! handle to it, allows one process, refuses the desktop, and caps committed
//! memory at the plugin budget plus [`JOB_HEADROOM_BYTES`]; then it is resumed.
//! The budget moves with the setting ([`Job::set_memory_budget`]). When the
//! AppContainer can't be made (an old Windows, a folder whose ACL the person
//! can't change) the helper is started the ordinary way and still put in the
//! job; the helper reports what it got in its `Ready`, so nothing is claimed
//! that isn't on.
//!
//! Every helper process, the long-lived `run` and the short `fetch` and
//! `catalog`, is started through [`command`]: Icebreak is a windowed program and
//! the helper a console one, so on Windows each start would otherwise open a
//! console window of its own.

use std::ffi::OsString;

use std::fmt::Write as _;

use std::fs::File;

use std::path::{Path, PathBuf};

use std::process::{Child, Command, ExitStatus, Stdio};

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use icebreak_plugin_api::limits;

mod self_test_run;

pub use self_test_run::*;

/// The helper's file name, beside the running Icebreak.
const PROGRAM: &str = if cfg!(windows) {
    "icebreak-plugins.exe"
} else {
    "icebreak-plugins"
};

/// What the job object's commit limit allows the helper above the plugin
/// budget: the QuickJS runtime, the pipe's buffers and the helper's own heap.
/// 256 MiB, which a helper running 128 plugins stays well under; the budget
/// itself counts only the guests' heaps.
pub const JOB_HEADROOM_BYTES: u64 = 256 << 20;

/// The job's commit limit for a plugin budget.
pub fn job_memory_limit(budget_bytes: u64) -> u64 {
    budget_bytes.saturating_add(JOB_HEADROOM_BYTES)
}

/// A helper process and the two pipes it speaks on.
///
/// Its standard error is the app's to say ([`start`] takes it): a helper that
/// fails before its pipe is up still says why somewhere a person can read it.
pub struct Helper {
    pub child: Process,
    /// The helper's standard input, which the parent writes frames to.
    pub stdin: File,
    /// The helper's standard output, which the parent reads frames from.
    pub stdout: File,
    /// The job the helper runs in on Windows; nothing elsewhere.
    pub job: Job,
}

/// Where the helper's standard error goes: the app's log file when there is
/// one, else the app's own standard error.
pub enum Stderr {
    Inherit,
    Null,
    File(File),
}

impl Stderr {
    /// The log file when Icebreak writes one, else the app's standard error.
    pub fn from_log(file: Option<File>) -> Self {
        file.map_or(Stderr::Inherit, Stderr::File)
    }

    /// As a child's standard error, leaving this to try again with.
    fn stdio(&self) -> Stdio {
        match self {
            Stderr::Inherit => Stdio::inherit(),
            Stderr::Null => Stdio::null(),
            Stderr::File(file) => file.try_clone().map_or_else(|_| Stdio::null(), Stdio::from),
        }
    }
}

/// A running helper, however it was started: `std`'s child on Linux and on a
/// Windows that fell back to it, else the raw process handle the
/// AppContainer launch gave.
pub struct Process(Inner);

enum Inner {
    Std(Child),
    #[cfg(windows)]
    Raw(windows::RawProcess),
}

impl From<Child> for Process {
    /// A process `std` started, for a test's stand-in helper.
    fn from(child: Child) -> Self {
        Process(Inner::Std(child))
    }
}

impl Process {
    pub fn id(&self) -> u32 {
        match &self.0 {
            Inner::Std(child) => child.id(),
            #[cfg(windows)]
            Inner::Raw(process) => process.id(),
        }
    }

    /// Whether the helper has exited, without waiting.
    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        match &mut self.0 {
            Inner::Std(child) => child.try_wait(),
            #[cfg(windows)]
            Inner::Raw(process) => process.try_wait(),
        }
    }

    /// Ends the helper now.
    pub fn kill(&mut self) -> std::io::Result<()> {
        match &mut self.0 {
            Inner::Std(child) => child.kill(),
            #[cfg(windows)]
            Inner::Raw(process) => process.kill(),
        }
    }

    /// Waits for the helper to exit.
    pub fn wait(&mut self) -> std::io::Result<ExitStatus> {
        match &mut self.0 {
            Inner::Std(child) => child.wait(),
            #[cfg(windows)]
            Inner::Raw(process) => process.wait(),
        }
    }
}

/// The job object a Windows helper runs in, kept for its life: closing the
/// handle ends the helper, and the memory ceiling is moved through it.
pub struct Job(#[cfg(windows)] Option<windows::JobHandle>);

impl Job {
    /// No job: a test's stand-in helper, or a platform without one.
    pub fn none() -> Self {
        Job(
            #[cfg(windows)]
            None,
        )
    }

    /// Moves the job's commit limit to `budget_bytes` plus the headroom. A no-op
    /// where there is no job.
    pub fn set_memory_budget(&self, budget_bytes: u64) {
        #[cfg(windows)]
        if let Some(job) = &self.0
            && let Err(error) = job.set_memory(job_memory_limit(budget_bytes))
        {
            tracing::warn!(%error, "the plugin helper's memory ceiling could not be moved");
        }
        #[cfg(not(windows))]
        let _ = budget_bytes;
    }
}

/// What the helper's process is confined to: the folders the sandbox grants,
/// and the memory budget. On Windows the parent builds the walls from it;
/// elsewhere the helper does, from its arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confine {
    /// Read only: the plugin store.
    pub store: PathBuf,
    /// Read and write: the compile cache.
    pub cache: PathBuf,
    /// The plugin budget in bytes, as the person set it.
    pub memory_bytes: u64,
}

/// Starts the helper, telling it where to keep compiled modules and what it
/// may hold.
///
/// The cache directory is created here because the helper treats it as given:
/// it belongs to this app's data directory, and a plugin that is enabled at
/// startup must run even on the first launch.
pub fn start(data_dir: &Path, stderr: Stderr, memory_bytes: u64) -> Result<Helper> {
    let program = program()?;
    let cache = data_dir.join("plugins").join("cache");
    // On Windows the cache is made, or kept, labelled Low here, at Medium:
    // the helper runs at Low (an AppContainer always does) and a Low process
    // can neither write an unlabelled folder nor label one.
    let store = data_dir.join("plugins").join("store");
    // There, too, the store and the cache get Icebreak's own DACL, so nothing
    // the folders above hold (another app's package ACE) keeps a Low helper out.
    #[cfg(windows)]
    prepare_folders(&store, &cache);
    #[cfg(not(windows))]
    if let Err(error) = std::fs::create_dir_all(&cache) {
        // A missing cache costs a compile per module and nothing else, so this
        // is worth a line in the log, not the end of the plugin system.
        tracing::warn!(%error, path = %cache.display(), "could not create the plugin compile cache");
    }
    let confine = Confine {
        store: store.clone(),
        cache,
        memory_bytes,
    };
    // How much of the sandbox this machine lets a helper read its plugins
    // under, found by trying: Windows has more ways than one to refuse it.
    #[cfg(windows)]
    let chosen = choose_start(&program, &confine);
    #[cfg(not(windows))]
    let chosen = START_PLAN[0];
    let confine = confine_for(&confine, chosen);
    let mut arguments = vec![
        OsString::from("run"),
        OsString::from("--cache"),
        confine.cache.clone().into_os_string(),
        // The one other folder the helper's OS sandbox lets it read.
        OsString::from("--store"),
        store.into_os_string(),
    ];
    if chosen.level > 0 {
        arguments.push(OsString::from("--level"));
        arguments.push(OsString::from(chosen.level.to_string()));
    }
    launch_at(
        &program,
        &arguments,
        &environment(),
        stderr,
        &confine,
        chosen,
    )
}

/// One way to start the helper on Windows: in an AppContainer or not, and the
/// helper's `--level` (0 every step it puts on its own token, 1 none of them,
/// 2 nothing on itself but the job).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    pub container: bool,
    pub level: u8,
}

/// The starts the self-test tries, strongest first. The AppContainer is
/// tried at level 0 only; without it, the helper at level 0 still drops to
/// Low integrity and sheds its privileges, which is the next best wall.
pub const START_PLAN: [Start; 4] = [
    Start {
        container: true,
        level: 0,
    },
    Start {
        container: false,
        level: 0,
    },
    Start {
        container: false,
        level: 1,
    },
    Start {
        container: false,
        level: 2,
    },
];

impl Start {
    /// The start in plain words, for the sandbox check: only what Icebreak
    /// chose (the AppContainer or not, and how much the helper may put on
    /// itself). What the helper's own steps then did is the `in short:` line,
    /// read back from the kernel, since each step is left off when it would
    /// stop the store being read.
    pub fn describe(self) -> &'static str {
        match (self.container, self.level) {
            (true, _) => "in an AppContainer and a job",
            (false, 0) => {
                "outside an AppContainer, in a job, the helper trying Low integrity and removing privileges itself"
            }
            (false, 1) => {
                "outside an AppContainer, in a job, the helper keeping its token (no Low integrity, privileges kept)"
            }
            (false, _) => {
                "outside an AppContainer, in a job only, nothing put on the helper itself"
            }
        }
    }
}

/// Whether a `selftest`'s output came from a helper inside an AppContainer
/// (for a log reader; the self-test asks the launch itself):
/// its `applied=` line, read back from the kernel, names it.
pub fn ran_in_container(output: &str) -> bool {
    output
        .lines()
        .filter_map(|line| line.strip_prefix("applied="))
        .any(|applied| applied.split(',').any(|part| part == "appcontainer"))
}

/// How the last start found the cache's Low label, for the sandbox check.
static CACHE_NOTE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// What the last start did about the cache's Low label: `labelled Low (...)`
/// or why it couldn't. Nothing off Windows.
pub fn cache_note() -> Option<String> {
    CACHE_NOTE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

#[cfg(windows)]
fn prepare_folders(store: &Path, cache: &Path) {
    let note = match windows::prepare_folders(store, cache) {
        Ok(outcome) => format!(
            "{}; store and cache have Icebreak's own DACL",
            outcome.describe()
        ),
        Err(reason) => {
            tracing::warn!(%reason, "the plugin store or compile cache could not be prepared");
            // Made plainly, so a helper outside a sandbox still has it.
            let _ = std::fs::create_dir_all(cache);
            format!("NOT prepared: {reason}; a helper at Low integrity may not read or write them")
        }
    };
    *CACHE_NOTE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(note);
}

/// The folders a start uses: an AppContainer start has a cache of its own
/// ([`windows::container_cache`]), so its package ACE never sits on the cache
/// a helper outside the container writes.
pub fn confine_for(confine: &Confine, start: Start) -> Confine {
    let mut confine = confine.clone();
    if start.container {
        confine.cache = windows::container_cache(&confine.cache);
    }
    confine
}

/// The start the self-test chose last, for the sandbox check.
static CHOSEN: std::sync::Mutex<Option<Start>> = std::sync::Mutex::new(None);

/// How the last helper was started, in plain words. Nothing off Windows.
pub fn start_summary() -> Option<String> {
    let chosen = (*CHOSEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner))?;
    Some(format!(
        "{} (start {} of {} in the start-up self-test's order; what applied is the next line)",
        chosen.describe(),
        START_PLAN
            .iter()
            .position(|start| *start == chosen)
            .map_or(0, |index| index + 1),
        START_PLAN.len()
    ))
}

/// What the start-up self-test found, for the sandbox check: empty when the
/// full sandbox could read the store.
static SELFTEST_NOTE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows runs the self-test")
)]
fn set_selftest_note(note: Option<String>) {
    *SELFTEST_NOTE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = note;
}

/// What the self-test said about the last start, if it found a problem.
pub fn selftest_note() -> Option<String> {
    SELFTEST_NOTE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// One self-test run: what the helper printed, how it ended, and whether the
/// AppContainer was really made for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelfTestRun {
    /// Its standard output: `applied=`, `missing=` and `store=` lines.
    pub output: String,
    /// Its exit code, when it ended (as Windows writes it, an NTSTATUS for a
    /// process that died).
    pub exit: Option<u32>,
    /// The last lines it wrote to standard error.
    pub stderr: String,
    /// Whether it ran in the AppContainer.
    pub contained: bool,
    /// Why the AppContainer couldn't be made, when it was asked for and not
    /// made (the start then ran without one).
    pub container_failure: Option<String>,
}

/// The Windows walls: the AppContainer, the job object and the raw launch.
pub mod windows;

#[cfg(test)]
mod tests;
