//! Windows: what the helper does to itself, and what it checks the parent did.
//!
//! Windows has no call that confines the calling process the way Landlock
//! does; the strong walls are built by whoever starts the process. The
//! parent (`icebreak-plugins`' `spawn`) starts the helper inside an
//! **AppContainer** (a token that reaches only the files its SID was granted:
//! the store to read, the cache to write, the helper's own folder to run from;
//! no network without a capability, and it is given none) and inside a **job
//! object** (killed when Icebreak's handle closes, one process only, a commit
//! limit of the plugin budget plus headroom, every UI restriction). The helper
//! can't make either of those for itself, so here it reads them back from the
//! kernel and reports them, the way the Linux side reports the Landlock ABI it
//! got: `Ready.sandbox` says what is really on, not what the parent meant.
//!
//! What a process can do to itself, it does:
//!
//! * **Low integrity**, when the token is not an AppContainer's (which is Low
//!   already): a Low process can't write a file or key that isn't labelled Low,
//!   which is the whole user profile. The cache is labelled Low by the parent,
//!   at Medium, before the helper starts (a Low process can label nothing, and
//!   labelling takes `WRITE_OWNER`, which a folder under `C:\` doesn't give a
//!   person who isn't elevated); a helper run by hand tries it here while its
//!   token is still Medium.
//! * **Privileges removed** from the token, every one but bypass traverse
//!   checking ([`TRAVERSE_PRIVILEGE`]): without it every folder on a path is
//!   checked for the traverse right and the store can't be reached.
//! * **Mitigation policies**: no child process (seccomp's `execve` refusal), no
//!   extension points (AppInit DLLs, IMEs, Winsock providers), image loading
//!   from the system only (no remote, no Low-labelled DLLs), Microsoft-signed
//!   images only, no dynamic code (ACG — QuickJS runs as a pure bytecode VM with
//!   no JIT), and no win32k system calls (the helper has no window and no
//!   console).
//!
//! Memory is the job's: the parent sets `JOB_OBJECT_LIMIT_JOB_MEMORY` to the
//! budget it was given plus headroom, and moves it when the budget changes.
//! Past the limit an allocation fails, the helper aborts, and the parent's
//! restart logic takes over, as on any crash.
//!
//! The describers ([`describe_job`], [`MITIGATIONS`]) are plain data and build
//! everywhere, so their tests run wherever the crate is tested; the calls into
//! Win32 are Windows's.

#![cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the describers are only called on Windows; their tests run everywhere"
    )
)]

/// What the kernel says about the job the helper runs in, read back with
/// `QueryInformationJobObject` on the calling process's own job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct JobState {
    /// Whether the process is in a job at all.
    pub in_job: bool,
    /// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
    pub kill_on_close: bool,
    /// `JOB_OBJECT_LIMIT_ACTIVE_PROCESS`, and its count.
    pub active_processes: Option<u32>,
    /// `JOB_OBJECT_LIMIT_JOB_MEMORY`, in bytes.
    pub memory_bytes: Option<u64>,
    /// `JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION`.
    pub die_on_exception: bool,
    /// The `JOB_OBJECT_UILIMIT_*` bits.
    pub ui_restrictions: u32,
}

/// The eight classic UI restrictions the parent sets (its `UILIMIT_ALL`):
/// Windows 10 refuses the newer IME and INJECTION bits.
pub(super) const UI_ALL: u32 = 0xff;

/// Turns the job's state into the report's lines: what is on, and a sentence
/// for each wall that isn't.
pub(super) fn describe_job(state: &JobState) -> (Vec<String>, Vec<String>) {
    let mut applied = Vec::new();
    let mut missing = Vec::new();
    if !state.in_job {
        missing.push(
            "the helper runs outside a job object, so it would outlive an Icebreak that crashed and has no memory ceiling"
                .to_owned(),
        );
        return (applied, missing);
    }
    if state.kill_on_close {
        applied.push("job".to_owned());
    } else {
        missing.push(
            "the helper's job doesn't end with Icebreak, so it would outlive an Icebreak that crashed"
                .to_owned(),
        );
    }
    match state.active_processes {
        Some(1) => applied.push("one process".to_owned()),
        Some(count) => missing.push(format!(
            "the helper's job allows {count} processes, so an escaped guest could start another"
        )),
        None => missing.push(
            "the helper's job has no process count, so an escaped guest could start another"
                .to_owned(),
        ),
    }
    match state.memory_bytes {
        Some(bytes) => applied.push(format!("job memory {} MiB", bytes >> 20)),
        None => missing.push(
            "the helper's job has no memory ceiling, so a leak could take the machine's memory"
                .to_owned(),
        ),
    }
    if state.die_on_exception {
        applied.push("no error dialogs".to_owned());
    }
    if state.ui_restrictions & UI_ALL == UI_ALL {
        applied.push("no desktop".to_owned());
    } else {
        missing.push(
            "the helper's job lets it reach the desktop (clipboard, windows, display settings)"
                .to_owned(),
        );
    }
    (applied, missing)
}

/// One `SetProcessMitigationPolicy` call: the policy's class, the flag bits,
/// and the report's name for it. In the order they are applied; the win32k
/// lockdown last, so a helper that dies on it has everything else on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Mitigation {
    pub name: &'static str,
    /// `PROCESS_MITIGATION_POLICY`.
    pub policy: i32,
    /// The first `u32` of the policy's structure: its flag bits.
    pub flags: u32,
}

/// The policies the helper sets on itself, from `<winnt.h>`.
pub(super) const MITIGATIONS: &[Mitigation] = &[
    // ProcessChildProcessPolicy: NoChildProcessCreation.
    Mitigation {
        name: "no child processes",
        policy: 13,
        flags: 1,
    },
    // ProcessExtensionPointDisablePolicy: DisableExtensionPoints.
    Mitigation {
        name: "no extension points",
        policy: 6,
        flags: 1,
    },
    // ProcessImageLoadPolicy: NoRemoteImages | NoLowMandatoryLabelImages |
    // PreferSystem32Images.
    Mitigation {
        name: "system images only",
        policy: 10,
        flags: 1 | 2 | 4,
    },
    // ProcessSignaturePolicy: MicrosoftSignedOnly.
    Mitigation {
        name: "signed images only",
        policy: 8,
        flags: 1,
    },
    // ProcessDynamicCodePolicy: ProhibitDynamicCode (ACG).
    Mitigation {
        name: "no dynamic code",
        policy: 2,
        flags: 1,
    },
    // ProcessSystemCallDisablePolicy: DisallowWin32kSystemCalls.
    Mitigation {
        name: "no win32k",
        policy: 4,
        flags: 1,
    },
];

/// The mandatory label that marks a folder Low, so a Low-integrity process may
/// write it: `ML` ace, inherited by folders and files, `NW` (no write up) for
/// `LW` (the Low level). The same string the parent writes on the cache.
pub(super) const LOW_LABEL_SDDL: &str = "S:(ML;OICI;NW;;;LW)";

/// The Low integrity level's SID.
pub(super) const LOW_INTEGRITY_SID: &str = "S-1-16-4096";

/// `SECURITY_MANDATORY_LOW_RID`.
pub(super) const LOW_RID: u32 = 0x1000;

/// The one privilege the helper keeps: "bypass traverse checking". Without it
/// Windows checks the traverse right on every folder of a path, and the
/// object manager's on every directory of `\??\C:`, so a Low token that may
/// read a file still can't reach it (error 5, even for the file's own
/// security). Chromium keeps it too for every sandbox level that opens files
/// by path; it grants nothing else.
pub(super) const TRAVERSE_PRIVILEGE: &str = "SeChangeNotifyPrivilege";

/// The report's name for the privilege step, which keeps [`TRAVERSE_PRIVILEGE`].
pub(super) const NO_PRIVILEGES: &str = "no privileges but bypass traverse checking";

/// Whether a folder's security, as SDDL, carries a Low label that makes it
/// writable at Low: a mandatory label for Low (`LW`) on the folder itself,
/// inherited by files and folders (`OI`, `CI`, not `IO`), no-write-up. The
/// parent's `spawn::windows::has_low_label` reads it the same way.
pub(super) fn has_low_label(sddl: &str) -> bool {
    let Some(start) = sddl.find("S:") else {
        return false;
    };
    sddl[start..].split('(').skip(1).any(|ace| {
        let ace = ace.split(')').next().unwrap_or_default();
        let fields: Vec<&str> = ace.split(';').collect();
        let [kind, flags, rights, _, _, sid, ..] = fields.as_slice() else {
            return false;
        };
        // Runs of two-letter codes: `CIOI` holds `CI` and `OI`, not `IO`.
        let codes = |field: &str| -> Vec<String> {
            field
                .as_bytes()
                .chunks(2)
                .map(|pair| String::from_utf8_lossy(pair).into_owned())
                .collect()
        };
        let flags = codes(flags);
        let rights = codes(rights);
        let has = |list: &[String], code: &str| list.iter().any(|item| item == code);
        *kind == "ML"
            && has(&flags, "OI")
            && has(&flags, "CI")
            && !has(&flags, "IO")
            && (rights.is_empty() || has(&rights, "NW"))
            && (*sid == "LW" || *sid == "S-1-16-4096")
    })
}

#[cfg(windows)]
pub(super) use live::{apply, diagnose, diagnostics};

#[cfg(windows)]
mod live;

#[cfg(test)]
mod tests;
