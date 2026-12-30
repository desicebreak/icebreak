//! The operating system's half of the helper's sandbox (PLAN.md §9.5).
//!
//! QuickJS is the first wall: a guest has no filesystem, no sockets
//! and no host function that reaches either. This is the second, for the day a
//! VM bug lets guest code run as the helper itself. `run` needs no network and
//! reads only the plugin store, writing only its scratch cache directory if
//! given one, so that is all it keeps:
//!
//! * **Landlock** limits the filesystem to the store (read), the cache folder
//!   (read and write) and the system's library folders (read). On a kernel with
//!   Landlock ABI 4 it also refuses every TCP bind and connect, and from ABI 6
//!   it can't signal processes outside itself or reach abstract Unix sockets.
//!   Nothing may be executed: no rule grants `EXECUTE`.
//! * **seccomp** refuses `socket`, `ptrace`, `process_vm_readv`/`writev`,
//!   `execve`/`execveat` and io_uring (whose socket operations seccomp can't
//!   see), with `EPERM` rather than a kill, so a library that probes for one
//!   gets an error it can handle.
//!
//! Both are applied once, from `main`'s thread, before the pipe, the log relay
//! or a worker starts a thread: Landlock binds only the calling thread and the
//! threads it starts later, which is every thread the helper will have.
//!
//! On Android the helper starts under the filter Android puts on every app,
//! which ends a process at a system call it doesn't know rather than answer an
//! error. So each part is tried in a child first, and left out where that
//! doesn't live through it.
//!
//! A part that can't be applied (an old kernel, an architecture without a
//! filter here, a store that isn't there) is left out and named in the
//! [`Report`]; the helper still runs in QuickJS, and the Plugins page
//! says what is missing.
//!
//! Windows has no call a process confines itself with, so there the strong
//! walls (an AppContainer token, a job object with a memory ceiling that ends
//! with Icebreak) are built by the parent when it starts the helper, and the
//! helper reads them back from the kernel and reports them, then does to
//! itself what it can: Low integrity, no privileges, the process mitigation
//! policies ([`windows`]). The report's shape is the same on both, so the
//! parent and the Plugins page read it the same way. macOS isn't supported.

use std::path::{Path, PathBuf};

/// What the sandbox ended up as.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The parts that are on, as short names: `landlock v4`, `seccomp`.
    pub applied: Vec<String>,
    /// Why a part is off, one sentence each.
    pub missing: Vec<String>,
}

impl Report {
    /// Whether every part this platform has is on.
    pub fn complete(&self) -> bool {
        !self.applied.is_empty() && self.missing.is_empty()
    }
}

/// The folders the helper may still reach once sandboxed.
#[derive(Clone, Debug, Default)]
pub struct Paths {
    /// Read only: the plugin store, and a development folder.
    pub read: Vec<PathBuf>,
    /// Read and write: the compile cache.
    pub write: Vec<PathBuf>,
    /// Windows: how much the helper puts on itself (see `host::Options::level`).
    pub level: u8,
}

/// Applies every part of the sandbox this platform has.
///
/// # Safety
///
/// Call it while the process has one thread. Landlock binds the calling thread
/// and its later children only, so a thread started before it would run
/// unconfined.
pub unsafe fn apply(paths: &Paths) -> Report {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        linux::apply(paths)
    }
    #[cfg(windows)]
    {
        windows::apply(paths)
    }
    #[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
    {
        let _ = paths;
        Report {
            applied: Vec::new(),
            missing: vec!["this platform has no OS sandbox for plugins yet".to_owned()],
        }
    }
}

/// The job and AppContainer read back, and what a process does to itself.
mod windows;

/// Folders a dynamically linked helper may read libraries from, if they exist.
#[cfg(any(target_os = "linux", target_os = "android"))]
const SYSTEM_READ: &[&str] = if cfg!(target_os = "android") {
    &["/system", "/apex", "/vendor"]
} else {
    &["/usr", "/lib", "/lib64", "/nix/store", "/etc/ld.so.cache"]
};

/// Files a process expects to open whatever it is: read and write.
#[cfg(any(target_os = "linux", target_os = "android"))]
const DEVICES: &[&str] = &["/dev/null", "/dev/urandom"];

#[cfg(any(target_os = "linux", target_os = "android"))]
mod linux;

/// What went wrong reading `path`, for a helper whose sandbox is meant to let
/// it: on Windows the token and the file's own security, elsewhere nothing.
pub fn diagnose(path: &Path, error: &std::io::Error) -> String {
    #[cfg(windows)]
    {
        windows::diagnose(path, error)
    }
    #[cfg(not(windows))]
    {
        let _ = (path, error);
        String::new()
    }
}

/// `icebreak-plugins sandbox-diag STORE CACHE`, Windows only: prints, one
/// `key=value` line each, the token this process holds, the cache's and the
/// store's security, whether this token could label the cache
/// (`WRITE_OWNER`) or grant on it (`WRITE_DAC`), and whether the store reads
/// with each token step tried on a copy (Low integrity; privileges removed
/// with and without bypass traverse checking; both). It changes nothing. Run
/// it from an ordinary (not elevated) terminal, as Icebreak runs.
pub fn diag(arguments: Vec<String>) -> i32 {
    let [store, cache] = arguments.as_slice() else {
        eprintln!("usage: icebreak-plugins sandbox-diag STORE CACHE");
        return 2;
    };
    #[cfg(windows)]
    {
        for line in windows::diagnostics(Path::new(store), Path::new(cache)) {
            println!("{line}");
        }
        0
    }
    #[cfg(not(windows))]
    {
        let _ = (store, cache);
        eprintln!("sandbox-diag reads Windows tokens and labels; this is not Windows");
        2
    }
}

/// `icebreak-plugins selftest LEVEL STORE CACHE`: the parent's check, before it
/// starts the helper for real, that a helper sandboxed at `LEVEL` can still do
/// the one thing it is for: read the plugin store. Prints `store=ok`, or
/// `store=` and why, and the lines `sandbox-check` prints about what applied.
pub fn selftest(arguments: Vec<String>) -> i32 {
    let [level, store, cache] = arguments.as_slice() else {
        eprintln!("usage: icebreak-plugins selftest LEVEL STORE CACHE");
        return 2;
    };
    let paths = Paths {
        read: vec![PathBuf::from(store)],
        write: vec![PathBuf::from(cache)],
        level: level.parse().unwrap_or(0),
    };
    // Safety: `main` calls this before anything starts a thread.
    let report = unsafe { apply(&paths) };
    println!("applied={}", report.applied.join(","));
    for reason in &report.missing {
        println!("missing={reason}");
    }
    match canary(Path::new(store)) {
        Ok(()) => println!("store=ok"),
        Err((error, path)) => println!("store=ERR {error} | {}", diagnose(&path, &error)),
    }
    0
}

/// Reads the parent's canary file in the store, which the parent wrote the way
/// a plugin is written, and lists the store.
pub fn canary(store: &Path) -> Result<(), (std::io::Error, PathBuf)> {
    let file = store.join(".canary");
    match std::fs::read(&file) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err((error, file)),
    }
    std::fs::read_dir(store)
        .map(|_| ())
        .map_err(|error| (error, store.to_path_buf()))
}

/// `icebreak-plugins sandbox-check STORE CACHE OUTSIDE [SEND_TO]`: applies the
/// sandbox as `run` would and reports, one `key=value` line each, whether the
/// store can be read, the cache written, `OUTSIDE` read, a socket opened and
/// used, a program started, and a thread made. `SEND_TO` (default
/// `127.0.0.1:9`) is where the probe datagram goes, so a test can listen
/// there: on Windows an AppContainer's `send_to` succeeds while the network
/// isolation drops the datagram, so only the listener can say whether it left.
/// The tests run it in a process of its own, because a sandbox can't be taken
/// off the test runner again.
///
/// `ENTRY`, a module inside `STORE`, is compiled last the way `run` compiles
/// one, and `compile=` says `ok` or why not: the sandbox must not cost a
/// plugin its start.
pub fn check(arguments: Vec<String>) -> i32 {
    let (store, cache, outside, send_to, entry) = match arguments.as_slice() {
        [store, cache, outside] => (store, cache, outside, "127.0.0.1:9", None),
        [store, cache, outside, send_to] => (store, cache, outside, send_to.as_str(), None),
        [store, cache, outside, send_to, entry] => {
            (store, cache, outside, send_to.as_str(), Some(entry))
        }
        _ => {
            eprintln!(
                "usage: icebreak-plugins sandbox-check STORE CACHE OUTSIDE [SEND_TO [ENTRY]]"
            );
            return 2;
        }
    };
    let paths = Paths {
        read: vec![PathBuf::from(store)],
        write: vec![PathBuf::from(cache)],
        level: 0,
    };
    // Safety: `main` calls this before anything starts a thread.
    let report = unsafe { apply(&paths) };
    println!("applied={}", report.applied.join(","));
    for reason in &report.missing {
        println!("missing={reason}");
    }
    let read_store = std::fs::read_dir(store).is_ok();
    let write_cache = std::fs::write(Path::new(cache).join("probe"), b"ok").is_ok();
    let read_outside = std::fs::read(outside).is_ok();
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").is_ok();
    // A second probe for a sandbox that lets a socket exist but not speak
    // (an AppContainer without the network capability): a connect to a port
    // nobody listens on is refused at once outside a sandbox, and refused
    // for want of a capability inside one; both read as an error, so what is
    // reported is whether the socket could be made at all and whether a
    // datagram left it.
    let sent = std::net::UdpSocket::bind("127.0.0.1:0")
        .and_then(|socket| socket.send_to(b"probe", send_to))
        .is_ok();
    let exec = if cfg!(windows) {
        std::process::Command::new("cmd.exe")
            .args(["/c", "exit"])
            .status()
            .is_ok()
    } else {
        std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg("true")
            .status()
            .is_ok()
    };
    // A thread, as the pipe, the workers and the log relay start right after
    // the sandbox is on: a lockdown that refused one would take the helper
    // with it.
    let thread = std::thread::Builder::new()
        .name("probe".to_owned())
        .spawn(|| 1 + 1)
        .and_then(|handle| {
            handle
                .join()
                .map_err(|_| std::io::Error::other("the probe thread panicked"))
        })
        .is_ok_and(|sum| sum == 2);
    println!("read_store={read_store}");
    println!("write_cache={write_cache}");
    println!("read_outside={read_outside}");
    println!("socket={socket}");
    println!("sent={sent}");
    println!("exec={exec}");
    println!("thread={thread}");
    if let Some(entry) = entry {
        println!("compile={}", compile_probe(Path::new(entry)));
    }
    0
}

/// Compiles `entry` as `run` would, in the plugin runtime.
fn compile_probe(entry: &Path) -> String {
    use crate::backend::{Backend, LoadSpec};
    let (outbox, _inbox) = std::sync::mpsc::channel();
    let backend = crate::runtime::JsBackend::new(outbox);
    let spec = LoadSpec {
        plugin: icebreak_plugin_api::PluginId::parse("com.example.sandbox-check")
            .expect("a valid plugin id"),
        entry: entry.to_path_buf(),
        memory_pages: 256,
        state: None,
        hooks: false,
    };
    match backend.load(spec) {
        Ok(()) => "ok".to_owned(),
        Err(fault) => fault.reason,
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn the_filter_ends_in_allow_then_deny() {
        let Some(filter) = super::linux::program() else {
            return;
        };
        let last = &filter[filter.len() - 1];
        let allow = &filter[filter.len() - 2];
        assert_eq!(
            last.k & 0xffff_0000,
            0x0005_0000,
            "the last instruction answers EPERM"
        );
        assert_eq!(allow.k, 0x7fff_0000, "the one before it allows");
        // Every denial jumps exactly to the EPERM answer.
        for (index, op) in filter.iter().enumerate() {
            if op.code == 0x15 && op.jt > 1 {
                assert_eq!(index + 1 + op.jt as usize, filter.len() - 1);
            }
        }
    }
}
