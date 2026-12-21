use std::path::Path;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, GetLastError, HANDLE, HLOCAL, LUID, LocalFree,
};

use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW, SE_FILE_OBJECT,
    SetNamedSecurityInfoW,
};

use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, DuplicateTokenEx, GetSecurityDescriptorSacl, GetSidSubAuthority,
    GetSidSubAuthorityCount, GetTokenInformation, LABEL_SECURITY_INFORMATION,
    LookupPrivilegeValueW, PSID, SE_PRIVILEGE_ENABLED, SE_PRIVILEGE_REMOVED, SecurityImpersonation,
    SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_PRIVILEGES, TOKEN_DUPLICATE,
    TOKEN_MANDATORY_LABEL, TOKEN_PRIVILEGES, TOKEN_QUERY, TokenImpersonation, TokenIntegrityLevel,
    TokenIsAppContainer, TokenPrivileges,
};

use windows_sys::Win32::System::JobObjects::{
    IsProcessInJob, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
    JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, QueryInformationJobObject,
};

use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetProcessMitigationPolicy, OpenProcessToken,
    OpenThreadToken, SetProcessMitigationPolicy, SetThreadToken,
};

use super::super::{Paths, Report};

use super::{JobState, LOW_INTEGRITY_SID, LOW_LABEL_SDDL, LOW_RID, MITIGATIONS};

mod is_low;
mod owned;

pub(crate) use is_low::*;
use owned::*;

/// `SE_GROUP_INTEGRITY`, from `<winnt.h>`: the attribute a mandatory label's
/// SID carries.
const SE_GROUP_INTEGRITY: u32 = 0x20;

/// A Win32 error as text: the code, which the log reader can look up.
fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_path(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub(in super::super) fn apply(paths: &Paths) -> Report {
    let mut report = Report::default();
    // What the parent made, read back.
    let (applied, missing) = super::describe_job(&job_state());
    report.applied.extend(applied);
    report.missing.extend(missing);

    // Before anything is put on: whether the plain token reads the store.
    // A failure here is not the sandbox's doing, and the line says so.
    for store in &paths.read {
        if let Err(reason) = store_readable(store) {
            report.missing.push(format!(
                "before any sandbox step the helper already can't read the plugin store `{}` ({reason})",
                store.display()
            ));
        }
    }
    if paths.level > 0 {
        report.missing.push(format!(
            "start-up level {}: Icebreak found the full sandbox stopped the helper reading the plugin store, so {}",
            paths.level,
            if paths.level == 1 {
                "the helper keeps its token (no Low integrity, no privileges removed)"
            } else {
                "the helper puts nothing on itself but the job"
            }
        ));
    }

    // Every right the steps below use: the probes copy the token
    // (TOKEN_DUPLICATE), the steps adjust it. Opened once, now, because
    // a token lowered to Low can no longer open itself for a change: the
    // token object keeps the Medium label it was made with, and Medium's
    // no-write-up refuses Low the adjust rights.
    let token = match open_token() {
        Ok(token) => token,
        Err(reason) => {
            report.missing.push(reason);
            if paths.level < 2 {
                mitigations(&mut report);
            }
            return report;
        }
    };
    let in_container = is_app_container(token.0);
    report
        .applied
        .push(format!("token: {}", token_summary(token.0)));
    if in_container {
        report.applied.push("appcontainer".to_owned());
    } else {
        report.missing.push(
            "the helper runs outside an AppContainer, so it can read any file the person can"
                .to_owned(),
        );
    }
    if paths.level == 0 {
        // The cache is labelled Low by Icebreak, at Medium, before the
        // helper starts. A helper on its own (a hand-run check) tries it
        // here, while its token is still Medium: at Low it couldn't.
        for cache in &paths.write {
            if is_low(cache) {
                continue;
            }
            let reason = if in_container {
                format!(
                    "`{}` is not labelled Low, and Icebreak labels it before the helper starts",
                    cache.display()
                )
            } else {
                match label_low(cache) {
                    Ok(()) => continue,
                    Err(reason) => reason,
                }
            };
            report.missing.push(format!(
                "{reason}, so the helper at Low integrity can't write its compile cache and compiles each plugin at every start"
            ));
        }
    }
    let mut low_ok = false;
    if paths.level == 0 && !in_container {
        // Each step is tried on a copy of the token first, on a thread
        // that acts as it, and taken only when the plugin store is still
        // readable.
        match probe(token.0, &paths.read, Step::LowIntegrity) {
            Probe::Unreadable(reason) => report.missing.push(format!(
                "low integrity was left off: with it the helper can't read the plugin store ({reason})"
            )),
            Probe::Readable | Probe::Untried(_) => match lower_integrity(token.0) {
                Ok(()) => {
                    low_ok = true;
                    report.applied.push("low integrity".to_owned());
                }
                Err(reason) => report.missing.push(reason),
            },
        }
    }
    if paths.level == 0 {
        // Privileges are probed on the token they will really be removed
        // from: with integrity lowered too, when it was.
        let step = if low_ok {
            Step::Both { traverse: true }
        } else {
            Step::NoPrivileges { traverse: true }
        };
        match probe(token.0, &paths.read, step) {
            Probe::Unreadable(reason) => report.missing.push(format!(
                "removing privileges was left off: without them the helper can't read the plugin store ({reason})"
            )),
            Probe::Readable | Probe::Untried(_) => match remove_privileges(token.0, true) {
                Ok(()) => report.applied.push(super::NO_PRIVILEGES.to_owned()),
                Err(reason) => report.missing.push(reason),
            },
        }
    }
    report
        .applied
        .push(format!("token after: {}", token_summary(token.0)));
    drop(token);
    if paths.level < 2 {
        mitigations(&mut report);
    }
    for store in &paths.read {
        if let Err(reason) = store_readable(store) {
            report.missing.push(format!(
                "the helper can't read the plugin store `{}` ({reason}), so no plugin can start",
                store.display()
            ));
        }
    }
    for cache in &paths.write {
        if let Err(error) = cache_writable(cache) {
            report.missing.push(format!(
                "the helper can't write its compile cache `{}` ({error}), so plugins are compiled again at every start",
                cache.display()
            ));
        }
    }
    report
}

/// Makes and deletes a file in `cache`, as the compile cache will. The
/// error names the step, since each needs a different right.
fn cache_writable(cache: &Path) -> std::io::Result<()> {
    let step = |what: &'static str| {
        move |error: std::io::Error| std::io::Error::new(error.kind(), format!("{what}: {error}"))
    };
    let probe = cache.join(format!(".write-check-{}", std::process::id()));
    std::fs::write(&probe, b"ok").map_err(step("making a file"))?;
    std::fs::remove_file(&probe).map_err(step("deleting it"))
}

/// A step of the sandbox the helper puts on its own token.
#[derive(Clone, Copy)]
enum Step {
    LowIntegrity,
    /// Every privilege removed; `traverse` keeps bypass traverse checking.
    NoPrivileges {
        traverse: bool,
    },
    /// Both, on one token.
    Both {
        traverse: bool,
    },
}

/// What a probe found.
enum Probe {
    /// The store reads with the step on.
    Readable,
    /// The step stops the store being read: why.
    Unreadable(String),
    /// The step couldn't be tried on a copy: why. The step is taken
    /// anyway; Icebreak's start-up self-test is the check behind this one.
    Untried(String),
}

impl Probe {
    fn line(&self) -> String {
        match self {
            Probe::Readable => "ok".to_owned(),
            Probe::Unreadable(reason) => format!("ERR {reason}"),
            Probe::Untried(reason) => format!("untried: {reason}"),
        }
    }
}

/// Whether `store` can be listed and read: the parent's canary file, and
/// the first file of the first entry. A store that doesn't exist yet
/// passes. The error says what was refused and what the token and the
/// file's own security look like.
fn store_readable(store: &Path) -> Result<(), String> {
    let refused = |path: &Path, error: std::io::Error| {
        format!(
            "{}: {error} (code {}); {}",
            path.display(),
            error.raw_os_error().unwrap_or(0),
            diagnose(path, &error)
        )
    };
    match super::super::canary(store) {
        Ok(()) => {}
        // No store yet: nothing to read.
        Err((error, path)) if error.kind() == std::io::ErrorKind::NotFound && path == store => {
            return Ok(());
        }
        Err((error, path)) => return Err(refused(&path, error)),
    }
    let entries = std::fs::read_dir(store).map_err(|error| refused(store, error))?;
    for entry in entries.flatten().take(3) {
        let path = entry.path();
        let file = if path.is_dir() {
            // A module's folder: its first file.
            std::fs::read_dir(&path)
                .map_err(|error| refused(&path, error))?
                .flatten()
                .map(|inner| inner.path())
                .find(|inner| inner.is_file())
        } else {
            Some(path)
        };
        if let Some(file) = file {
            std::fs::metadata(&file).map_err(|error| refused(&file, error))?;
            let mut byte = [0u8; 1];
            let mut open = std::fs::File::open(&file).map_err(|error| refused(&file, error))?;
            std::io::Read::read(&mut open, &mut byte).map_err(|error| refused(&file, error))?;
        }
    }
    Ok(())
}

/// The token this process holds, in words: for a log that has to say
/// which wall was in the way.
fn token_summary(token: HANDLE) -> String {
    fn class(token: HANDLE, class: i32) -> Option<Vec<u8>> {
        let mut needed = 0;
        // SAFETY: a size query.
        unsafe { GetTokenInformation(token, class, std::ptr::null_mut(), 0, &raw mut needed) };
        if needed == 0 {
            return None;
        }
        let mut buffer = vec![0u8; needed as usize];
        // SAFETY: a buffer of the size the first call asked for.
        let read = unsafe {
            GetTokenInformation(
                token,
                class,
                buffer.as_mut_ptr().cast(),
                needed,
                &raw mut needed,
            )
        };
        (read != 0).then_some(buffer)
    }
    fn word(token: HANDLE, class_id: i32) -> Option<u32> {
        class(token, class_id)
            .and_then(|bytes| bytes.get(..4)?.try_into().ok().map(u32::from_ne_bytes))
    }
    // TOKEN_INFORMATION_CLASS: TokenType 8, TokenElevation 20.
    let integrity = integrity_rid(token).map_or("?".to_owned(), |rid| format!("{rid:#x}"));
    let kind = match word(token, 8) {
        Some(1) => "primary",
        Some(2) => "impersonation",
        _ => "?",
    };
    let elevated = word(token, 20).is_some_and(|flag| flag != 0);
    // TokenRestrictedSids 11, TokenGroups 2: a TOKEN_GROUPS starts with a count.
    let restricted = word(token, 11).unwrap_or(0);
    let groups = word(token, 2).unwrap_or(0);
    let privileges = class(token, TokenPrivileges)
        .and_then(|bytes| bytes.get(..4)?.try_into().ok().map(u32::from_ne_bytes))
        .unwrap_or(0);
    format!(
        "integrity {integrity}, {kind}, elevated {elevated}, appcontainer {}, restricted SIDs {restricted}, groups {groups}, privileges {privileges}",
        is_app_container(token)
    )
}

/// Why `path` couldn't be read, as far as the token and the file say.
pub(in super::super) fn diagnose(path: &Path, error: &std::io::Error) -> String {
    let token = open_query_token()
        .map(|token| token_summary(token.0))
        .unwrap_or_else(|reason| reason);
    format!(
        "error {} ({error}); token acting: {token}; file: {}",
        error.raw_os_error().unwrap_or(0),
        file_security(path)
    )
}

/// A file's owner, DACL and label as SDDL, with the machine's part of
/// every long SID left out.
fn file_security(path: &Path) -> String {
    use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION};
    match security_sddl(
        path,
        OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION,
    ) {
        Ok(sddl) => short_sids(&sddl),
        Err(reason) => reason,
    }
}

/// The parts `what` of `path`'s security descriptor, as SDDL. Reading
/// them takes `READ_CONTROL`, which a file's owner always holds.
fn security_sddl(path: &Path, what: u32) -> Result<String, String> {
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
    };
    let name = wide_path(path);
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: a NUL-terminated path; the descriptor is LocalAlloc'd on
    // success and freed by `Local`.
    let code = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            what,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut descriptor,
        )
    };
    let descriptor = Local(descriptor);
    if code != ERROR_SUCCESS {
        return Err(format!("its security can't be read (error {code})"));
    }
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: a descriptor the call above made; the string is LocalAlloc'd.
    let converted = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor.0,
            1,
            what,
            &raw mut text,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 || text.is_null() {
        return Err(format!(
            "its security can't be written out ({})",
            last_error()
        ));
    }
    let text = Local(text.cast());
    // SAFETY: a NUL-terminated UTF-16 string the call made.
    let sddl = unsafe {
        let mut length = 0;
        while *text.0.cast::<u16>().add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(text.0.cast::<u16>(), length))
    };
    Ok(sddl)
}
