//! The walls Icebreak builds around the helper on Windows, before its first
//! instruction runs.
//!
//! Windows has no Landlock: a process can't confine its own files
//! and sockets after it starts. What it has is tokens and jobs, which the
//! parent chooses at `CreateProcess`:
//!
//! * An **AppContainer** token. The helper runs as a SID of its own
//!   (`Icebreak.PluginHelper`, one profile per Windows user). Such a token
//!   reaches only objects whose ACL names its SID or `ALL APPLICATION
//!   PACKAGES`: the parent grants the store (read) and the helper's own folder
//!   (read, execute, so the image and any DLL beside it load) to ALL
//!   APPLICATION PACKAGES, the container's own compile cache (read, write,
//!   delete) to its package alone, and nothing else ([`Who`] says why). The user's profile, the
//!   Discord token on disk, the other data of Icebreak's: unreadable. The token
//!   is Low integrity, so the cache is also labelled Low to stay writable. The
//!   label is put on here, at Medium, before the helper exists
//!   (`prepare_low_folder`): a Low process can't label anything, and
//!   labelling an existing folder takes `WRITE_OWNER`, which a folder under
//!   `C:\` doesn't give its maker, so a cache that can't be labelled is made
//!   again with the label in its security descriptor, which needs no such
//!   right.
//!   Network needs a capability (`internetClient` and the like), and the helper
//!   is given none, which refuses every socket, loopback included.
//! * A **job object**, with `KILL_ON_JOB_CLOSE` (Icebreak's handle to it is the
//!   helper's lease: an Icebreak that crashes, or is killed, takes the helper
//!   with it), one active process (no child, however it is started),
//!   `DIE_ON_UNHANDLED_EXCEPTION` (no Windows Error Reporting dialog holding a
//!   dead helper open), the eight classic UI restrictions (no clipboard, no windows of
//!   other processes, no display or system settings), and `JOB_MEMORY`, the
//!   commit limit: the plugin budget plus [`super::JOB_HEADROOM_BYTES`], moved
//!   when the budget changes. Past it an allocation fails and the helper
//!   aborts, which the parent's restart logic treats as any crash.
//!
//! The process is created suspended, put in the job, then resumed, so the job
//! holds it from its first instruction. The pipes are made here and handed over
//! in a `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`, so the helper inherits exactly its
//! three standard handles and none of Icebreak's other inheritable ones.
//!
//! What the helper then does to itself (privileges, mitigation policies) is in
//! `icebreak-plugin-host`'s `sandbox/windows.rs`, and it reads the job and the
//! token back from the kernel for its `Ready`, so the report is what is on,
//! not what this file meant.
//!
//! The builders ([`command_line`], [`environment_block`], [`JobPlan`],
//! [`grants`]) are plain data and build everywhere, so their tests run wherever
//! the crate is tested; only the calls into Win32 are Windows's.

#![cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the builders are only called on Windows; their tests run everywhere"
    )
)]

use std::ffi::{OsStr, OsString};

use std::path::{Path, PathBuf};

use super::Confine;

mod low_folder;

pub use low_folder::*;

/// `CREATE_NO_WINDOW`, from `WinBase.h`: a console program started by a
/// windowed one gets no console of its own.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `DETACHED_PROCESS`: a console program started with no console at all. With
/// `CREATE_NO_WINDOW` Windows 10 still starts a hidden conhost.exe for it, a
/// child process; under `PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY` that
/// start is refused and the console's set-up fails the helper's DLL start-up
/// (0xC0000142) before its first instruction. Chromium starts its sandboxed
/// processes detached for the same reason. The pipes are unaffected.
pub const DETACHED_PROCESS: u32 = 0x0000_0008;

/// `CREATE_BREAKAWAY_FROM_JOB`: the new process isn't put in the creator's job.
pub const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

/// The AppContainer profile's name: one per Windows user, shared by every
/// Icebreak on it (a preview and the real one grant their own folders to the
/// same SID). Letters, digits and dots only, under 64 characters, as the
/// profile API wants.
pub const CONTAINER_NAME: &str = "Icebreak.PluginHelper";

/// What the profile shows in the system's lists.
pub const CONTAINER_DISPLAY: &str = "Icebreak plugin helper";

pub const CONTAINER_DESCRIPTION: &str = "The process Icebreak runs plugins in";

/// A command line for `CreateProcessW`, quoted the way Windows' `CommandLineToArgvW`
/// (and Rust's own argument parser) reads it back: an argument with a space, a
/// tab, a quote or nothing in it is wrapped in quotes; a quote inside is `\"`;
/// backslashes before a quote, or at the end of a quoted argument, are doubled.
pub fn command_line(program: &Path, arguments: &[OsString]) -> String {
    let mut out = String::new();
    append_argument(&mut out, &program.as_os_str().to_string_lossy());
    for argument in arguments {
        out.push(' ');
        append_argument(&mut out, &argument.to_string_lossy());
    }
    out
}

fn append_argument(out: &mut String, argument: &str) {
    let needs_quotes = argument.is_empty()
        || argument
            .chars()
            .any(|character| matches!(character, ' ' | '\t' | '\n' | '"'));
    if !needs_quotes {
        out.push_str(argument);
        return;
    }
    out.push('"');
    let mut backslashes = 0;
    for character in argument.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                // Each backslash before a quote is doubled, then the quote
                // escaped.
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                backslashes = 0;
                out.push('"');
            }
            other => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                out.push(other);
            }
        }
    }
    // Backslashes before the closing quote would escape it.
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
}

/// An environment block for `CreateProcessW` with `CREATE_UNICODE_ENVIRONMENT`:
/// `KEY=VALUE` strings, each NUL-terminated, sorted as Windows sorts them
/// (case-insensitively, by UTF-16 unit), and a second NUL at the end. An
/// empty environment is the two NULs.
pub fn environment_block(pairs: &[(OsString, OsString)]) -> Vec<u16> {
    let mut entries: Vec<Vec<u16>> = pairs
        .iter()
        .map(|(key, value)| {
            let mut entry = wide_units(key);
            entry.push(u16::from(b'='));
            entry.extend(wide_units(value));
            entry
        })
        .collect();
    entries.sort_by(|a, b| {
        let fold = |units: &Vec<u16>| -> Vec<u16> {
            units
                .iter()
                .map(|unit| {
                    char::from_u32(u32::from(*unit))
                        .and_then(|c| c.to_uppercase().next())
                        .map_or(*unit, |c| c as u16)
                })
                .collect()
        };
        fold(a).cmp(&fold(b))
    });
    let mut block = Vec::new();
    for entry in entries {
        block.extend(entry);
        block.push(0);
    }
    block.push(0);
    if block.len() == 1 {
        // An empty block is still two NULs.
        block.push(0);
    }
    block
}

/// The UTF-16 units of `text`, lossily where it isn't UTF-8-clean (an `OsStr`
/// on Windows always is). No terminator.
fn wide_units(text: &OsStr) -> Vec<u16> {
    text.to_string_lossy().encode_utf16().collect()
}

/// `text` as a NUL-terminated UTF-16 string.
pub fn wide(text: &OsStr) -> Vec<u16> {
    let mut units = wide_units(text);
    units.push(0);
    units
}

/// The job's limits as plain numbers, for the test and for the structure
/// [`live::JobHandle`] fills in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobPlan {
    /// `JOB_OBJECT_LIMIT_*` bits.
    pub limit_flags: u32,
    pub active_processes: u32,
    /// The commit limit for the whole job, in bytes.
    pub memory_bytes: u64,
    /// `JOB_OBJECT_UILIMIT_*` bits.
    pub ui_restrictions: u32,
}

/// `JOB_OBJECT_LIMIT_*`, from `<winnt.h>`.
pub const LIMIT_ACTIVE_PROCESS: u32 = 0x8;

pub const LIMIT_JOB_MEMORY: u32 = 0x200;

pub const LIMIT_DIE_ON_UNHANDLED_EXCEPTION: u32 = 0x400;

pub const LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;

/// The eight classic `JOB_OBJECT_UILIMIT_*` bits (handles, both clipboards,
/// system parameters, display settings, global atoms, desktop, exit
/// Windows), which every Windows since XP takes. Chromium's lockdown job sets
/// exactly these, one by one. Not the SDK's `JOB_OBJECT_UILIMIT_ALL`: newer
/// SDKs put `IME` (0x100) and `INJECTION` (0x200) in it, and Windows 10
/// refuses a job's UI restrictions with either (error 87, "The parameter is
/// incorrect"), which took the whole job, and with it every AppContainer
/// start, down.
pub const UILIMIT_ALL: u32 = 0xff;

impl JobPlan {
    /// The plan for a commit limit: everything the module's documentation
    /// lists, with that ceiling.
    pub fn new(memory_bytes: u64) -> Self {
        JobPlan {
            limit_flags: LIMIT_KILL_ON_JOB_CLOSE
                | LIMIT_DIE_ON_UNHANDLED_EXCEPTION
                | LIMIT_ACTIVE_PROCESS
                | LIMIT_JOB_MEMORY,
            active_processes: 1,
            memory_bytes,
            ui_restrictions: UILIMIT_ALL,
        }
    }
}

/// One folder the AppContainer is granted, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub path: PathBuf,
    pub access: Access,
    /// Whose ACE it is.
    pub who: Who,
    /// Whether the folder's DACL is replaced by Icebreak's own, protected from
    /// what the folders above it hold ([`own_dacl_sddl`]): the person,
    /// SYSTEM and Administrators, and this grant. Otherwise the grant is added
    /// to what the folder has.
    pub own: bool,
    /// Whether the folder is also labelled Low, so a Low-integrity token may
    /// write under it.
    pub label_low: bool,
}

/// Whose ACE a grant is.
///
/// A Windows 10 PC showed (sandbox-diag's isolate lines, job 6) that any ACE
/// for one *specific* package SID in a file's DACL makes the file unreadable
/// to a plain Low-integrity token, even where the person's and Users' ACEs
/// grant read, while an ACE for ALL APPLICATION PACKAGES does not. So what a
/// Low helper outside the container must also read (the store, the helper's
/// folder) is granted to ALL APPLICATION PACKAGES, as Program Files is, and
/// only the container's own cache, which nothing else uses and which must not
/// be writable by every AppContainer app (it holds compiled code the helper
/// runs), names the helper's package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// `S-1-15-2-1`, ALL APPLICATION PACKAGES.
    AllPackages,
    /// The `Icebreak.PluginHelper` profile's SID.
    Package,
}

/// The SID string of ALL APPLICATION PACKAGES.
pub const ALL_PACKAGES_SID: &str = "S-1-15-2-1";

/// What a grant allows, as a name the test can read; [`live`] turns it into
/// the access mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    ReadExecute,
    ReadWrite,
    /// Passing through a folder to what is inside it, nothing else: no
    /// listing, no reading, no writing.
    Traverse,
}

impl Access {
    /// The access mask: `FILE_GENERIC_READ`, plus `FILE_GENERIC_EXECUTE`, or
    /// plus `FILE_GENERIC_WRITE` and `DELETE`.
    pub fn mask(self) -> u32 {
        const READ: u32 = 0x0012_0089;
        const EXECUTE: u32 = 0x0012_00a0;
        const WRITE: u32 = 0x0012_0116;
        const DELETE: u32 = 0x0001_0000;
        /// FILE_TRAVERSE | FILE_READ_ATTRIBUTES | SYNCHRONIZE.
        const TRAVERSE: u32 = 0x0010_00a0;
        match self {
            Access::Read => READ,
            Access::ReadExecute => READ | EXECUTE,
            Access::ReadWrite => READ | WRITE | DELETE,
            Access::Traverse => TRAVERSE,
        }
    }
}

/// The folders the AppContainer needs: its own folder to load from, the store
/// to read, the cache to write. Nothing else in the data directory, so the
/// grants' settings, the token and the rest of Icebreak's files stay out of
/// reach. `confine.cache` is the container's own cache ([`container_cache`]).
pub fn grants(program: &Path, confine: &Confine) -> Vec<Grant> {
    let mut grants = Vec::new();
    if let Some(folder) = program.parent() {
        grants.push(Grant {
            path: folder.to_path_buf(),
            access: Access::ReadExecute,
            who: Who::AllPackages,
            own: false,
            label_low: false,
        });
    }
    // The folders above the container's cache and the store, passed
    // through only: an AppContainer token may have no "bypass traverse
    // checking", and then each folder on the path must let it through.
    // ALL APPLICATION PACKAGES, this folder only: one package's ACE here
    // would keep the Low helper out of the cache root again.
    let mut above: Vec<PathBuf> = Vec::new();
    for folder in [confine.store.parent(), confine.cache.parent()]
        .into_iter()
        .flatten()
    {
        if !above.iter().any(|known| known == folder) {
            above.push(folder.to_path_buf());
        }
    }
    for folder in above {
        grants.push(Grant {
            path: folder,
            access: Access::Traverse,
            who: Who::AllPackages,
            own: false,
            label_low: false,
        });
    }
    grants.push(Grant {
        path: confine.store.clone(),
        access: Access::Read,
        who: Who::AllPackages,
        own: true,
        label_low: false,
    });
    grants.push(Grant {
        path: confine.cache.clone(),
        access: Access::ReadWrite,
        who: Who::Package,
        own: true,
        label_low: true,
    });
    grants
}

/// The cache an AppContainer start uses: a folder of its own inside the
/// cache, so its package ACE never sits on the cache a helper outside the
/// container uses.
pub fn container_cache(cache: &Path) -> PathBuf {
    cache.join("appcontainer")
}

/// Icebreak's own DACL for a folder, protected (`P`: nothing inherited from
/// the folders above, whose ACEs this PC can't vouch for: another app's
/// package SID there denies a Low token), inherited by what it holds: the
/// person (`user`, a SID string), SYSTEM and Administrators with full
/// control, and each of `extras` (a SID string, an access mask, and whether
/// what the folder holds inherits it).
pub fn own_dacl_sddl(user: &str, extras: &[(&str, u32, bool)]) -> String {
    let mut sddl = format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)");
    for (sid, mask, inherited) in extras {
        sddl.push_str(&ace_sddl(sid, *mask, *inherited));
    }
    sddl
}

/// One allow ACE as SDDL: inherited by folders and files (`OICI`), or for
/// this folder only.
pub fn ace_sddl(sid: &str, mask: u32, inherited: bool) -> String {
    let flags = if inherited { "OICI" } else { "" };
    format!("(A;{flags};{mask:#x};;;{sid})")
}

/// Whether a folder's DACL, as SDDL, is already the one [`own_dacl_sddl`]
/// asks for, both written out by Windows: protected, and the same ACEs in any
/// order. Windows may add `AI` to the flags; that changes nothing.
pub fn is_own_dacl(current: &str, wanted: &str) -> bool {
    fn parts(sddl: &str) -> Option<(String, Vec<String>)> {
        let dacl = &sddl[sddl.find("D:")? + 2..];
        let end = dacl.find("S:").unwrap_or(dacl.len());
        let dacl = &dacl[..end];
        let flags_end = dacl.find('(').unwrap_or(dacl.len());
        let mut aces: Vec<String> = dacl[flags_end..]
            .split(')')
            .filter(|ace| !ace.is_empty())
            .map(|ace| ace.trim_start_matches('(').to_owned())
            .collect();
        aces.sort();
        Some((dacl[..flags_end].to_owned(), aces))
    }
    match (parts(current), parts(wanted)) {
        (Some((flags, aces)), Some((_, wanted_aces))) => flags.contains('P') && aces == wanted_aces,
        _ => false,
    }
}

/// The mandatory label that marks a folder Low: the same string the helper
/// writes when it runs on its own (`sandbox/windows.rs`).
pub const LOW_LABEL_SDDL: &str = "S:(ML;OICI;NW;;;LW)";

#[cfg(windows)]
pub use live::{JobHandle, RawProcess, folder_is_low, launch, prepare_folders, prepare_low_folder};

#[cfg(windows)]
mod live;

#[cfg(test)]
mod tests;
