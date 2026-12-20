use super::*;

/// Whether `path` carries the Low label that lets a Low token write it.
pub(super) fn is_low(path: &Path) -> bool {
    label_sddl(path).is_some_and(|sddl| super::super::has_low_label(&sddl))
}

/// `path`'s mandatory label as SDDL, if its security can be read.
pub(super) fn label_sddl(path: &Path) -> Option<String> {
    security_sddl(path, LABEL_SECURITY_INFORMATION).ok()
}

/// Whether `path` opens with `access` for this token: `WRITE_OWNER` is
/// what labelling takes, `WRITE_DAC` what granting takes.
pub(super) fn can_open(path: &Path, access: u32) -> String {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_FLAG_BACKUP_SEMANTICS, without which a folder doesn't open.
    match std::fs::OpenOptions::new()
        .access_mode(access)
        .custom_flags(0x0200_0000)
        .open(path)
    {
        Ok(_) => "yes".to_owned(),
        Err(error) => format!("no ({error})"),
    }
}

/// `icebreak-plugins sandbox-diag`'s lines: what this token is, what the
/// cache and the store say about themselves, whether this token could
/// label the cache, and whether the store reads with each token step on a
/// copy, privileges removed with and without bypass traverse checking.
/// Nothing is changed: every step is tried on a copy.
pub(in super::super::super) fn diagnostics(store: &Path, cache: &Path) -> Vec<String> {
    const READ_CONTROL: u32 = 0x0002_0000;
    const WRITE_DAC: u32 = 0x0004_0000;
    const WRITE_OWNER: u32 = 0x0008_0000;
    let mut lines = Vec::new();
    let token = open_token();
    lines.push(format!(
        "token={}",
        token
            .as_ref()
            .map_or_else(Clone::clone, |token| token_summary(token.0))
    ));
    lines.push(format!("cache.security={}", file_security(cache)));
    lines.push(format!("cache.low={}", is_low(cache)));
    lines.push(format!(
        "cache.write_owner={}",
        can_open(cache, WRITE_OWNER | READ_CONTROL)
    ));
    lines.push(format!(
        "cache.write_dac={}",
        can_open(cache, WRITE_DAC | READ_CONTROL)
    ));
    if let Some(parent) = cache.parent() {
        lines.push(format!("data.security={}", file_security(parent)));
    }
    lines.push(format!("store.security={}", file_security(store)));
    lines.push(format!(
        "canary.security={}",
        file_security(&store.join(".canary"))
    ));
    lines.push(format!(
        "store.read={}",
        store_readable(store).map_or_else(|reason| format!("ERR {reason}"), |()| "ok".to_owned())
    ));
    let stores = [store.to_path_buf()];
    for (name, step) in [
        ("low", Step::LowIntegrity),
        (
            "no_privileges_keep_traverse",
            Step::NoPrivileges { traverse: true },
        ),
        ("no_privileges_all", Step::NoPrivileges { traverse: false }),
        (
            "low_no_privileges_keep_traverse",
            Step::Both { traverse: true },
        ),
        ("low_no_privileges_all", Step::Both { traverse: false }),
    ] {
        let line = match &token {
            Ok(token) => probe(token.0, &stores, step).line(),
            Err(reason) => format!("untried: {reason}"),
        };
        lines.push(format!("step.{name}={line}"));
    }
    if let Ok(token) = &token {
        isolate(token.0, store, &mut lines);
    }
    lines
}

/// Which part of the store's security a Low token trips on: files made
/// now beside the store (no grant), with the AppContainer's grant, with
/// an ALL APPLICATION PACKAGES grant, and a copy of the canary made in
/// the store itself (its grant inherited), each read at Low. Everything
/// made here is deleted again.
pub(super) fn isolate(token: HANDLE, store: &Path, lines: &mut Vec<String>) {
    if let Some(data) = store.parent().and_then(Path::parent) {
        lines.push(format!("data.security={}", file_security(data)));
    }
    lines.push(format!(
        "low.list_store={}",
        probe_with(token, Step::LowIntegrity, {
            let store = store.to_path_buf();
            move || {
                std::fs::read_dir(&store)
                    .map(|_| ())
                    .map_err(|error| format!("{}: {error}", store.display()))
            }
        })
        .line()
    ));
    let Some(plugins) = store.parent() else {
        return;
    };
    let folder = plugins.join(format!(".diag-{}", std::process::id()));
    if let Err(error) = std::fs::create_dir(&folder) {
        lines.push(format!("isolate=untried ({}: {error})", folder.display()));
        return;
    }
    let in_store = store.join(format!(".diag-{}", std::process::id()));
    let cases: [(&str, std::path::PathBuf, Option<&str>); 4] = [
        ("plain", folder.join("plain.txt"), None),
        ("package", folder.join("package.txt"), Some("package")),
        (
            "all_packages",
            folder.join("all-packages.txt"),
            Some("S-1-15-2-1"),
        ),
        ("in_store", in_store.clone(), None),
    ];
    for (name, path, grant) in cases {
        if let Err(error) = std::fs::write(&path, b"icebreak diag\n") {
            lines.push(format!("isolate.{name}=untried ({error})"));
            continue;
        }
        if let Some(grant) = grant
            && let Err(reason) = add_read_ace(&path, grant)
        {
            lines.push(format!("isolate.{name}=untried ({reason})"));
            continue;
        }
        let read = probe_with(token, Step::LowIntegrity, {
            let path = path.clone();
            move || {
                std::fs::read(&path)
                    .map(|_| ())
                    .map_err(|error| format!("{}: {error}", path.display()))
            }
        });
        lines.push(format!(
            "isolate.{name}.low={} | {}",
            read.line(),
            file_security(&path)
        ));
    }
    let _ = std::fs::remove_file(&in_store);
    let _ = std::fs::remove_dir_all(&folder);
}

/// Adds an ACE granting read to `who` on `path`: `package` is the
/// helper's AppContainer SID (derived from its name), anything else a SID
/// string.
pub(super) fn add_read_ace(path: &Path, who: &str) -> Result<(), String> {
    use windows_sys::Win32::Security::Authorization::{
        EXPLICIT_ACCESS_W, GRANT_ACCESS, NO_MULTIPLE_TRUSTEE, SetEntriesInAclW,
        SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
    };
    use windows_sys::Win32::Security::{ACL, DACL_SECURITY_INFORMATION, FreeSid, NO_INHERITANCE};
    /// FILE_GENERIC_READ.
    const READ: u32 = 0x0012_0089;
    let mut sid: PSID = std::ptr::null_mut();
    let from_profile = who == "package";
    if from_profile {
        let name = wide("Icebreak.PluginHelper");
        // SAFETY: a NUL-terminated name and a SID the call allocates.
        let made = unsafe {
            windows_sys::Win32::Security::Isolation::DeriveAppContainerSidFromAppContainerName(
                name.as_ptr(),
                &raw mut sid,
            )
        };
        if made < 0 || sid.is_null() {
            return Err(format!(
                "the AppContainer SID could not be derived ({made:#x})"
            ));
        }
    } else {
        let text = wide(who);
        // SAFETY: a NUL-terminated SID string; `sid` is LocalAlloc'd.
        if unsafe { ConvertStringSidToSidW(text.as_ptr(), &raw mut sid) } == 0 {
            return Err(format!("{who} could not be made ({})", last_error()));
        }
    }
    let free = |sid: PSID| {
        if from_profile {
            // SAFETY: a SID the profile API allocated.
            unsafe { FreeSid(sid) };
        } else {
            drop(Local(sid));
        }
    };
    let name = wide_path(path);
    let mut old: *mut ACL = std::ptr::null_mut();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: a NUL-terminated path; the descriptor is freed by `Local`.
    let read = unsafe {
        windows_sys::Win32::Security::Authorization::GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut old,
            std::ptr::null_mut(),
            &raw mut descriptor,
        )
    };
    let _descriptor = Local(descriptor);
    if read != ERROR_SUCCESS {
        free(sid);
        return Err(format!("its ACL could not be read (error {read})"));
    }
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: READ,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: NO_INHERITANCE,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: sid.cast(),
        },
    };
    let mut new: *mut ACL = std::ptr::null_mut();
    // SAFETY: one complete entry and the old ACL; the new one is freed by `Local`.
    let merged = unsafe { SetEntriesInAclW(1, &raw const entry, old, &raw mut new) };
    let new = Local(new.cast());
    if merged != ERROR_SUCCESS {
        free(sid);
        return Err(format!("its ACL could not be extended (error {merged})"));
    }
    // SAFETY: a NUL-terminated path and a complete ACL.
    let written = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            new.0.cast::<ACL>().cast_const(),
            std::ptr::null(),
        )
    };
    free(sid);
    if written != ERROR_SUCCESS {
        return Err(format!("its ACL could not be written (error {written})"));
    }
    Ok(())
}

/// Sets every policy in [`MITIGATIONS`], naming each that took. One the
/// parent already set at creation (extension points, image loading) is
/// read back and named without being set again.
pub(super) fn mitigations(report: &mut Report) {
    for mitigation in MITIGATIONS {
        // Every policy structure starts with its flags as one u32, which
        // is all these set; the rest of each structure is zero.
        let mut flags: [u32; 4] = [0, 0, 0, 0];
        // SAFETY: the buffer is at least as large as any of these policy
        // structures (each is one or two u32s), and outlives the call.
        let already = unsafe {
            GetProcessMitigationPolicy(
                GetCurrentProcess(),
                mitigation.policy,
                flags.as_mut_ptr().cast(),
                std::mem::size_of::<u32>(),
            )
        } != 0
            && flags[0] & mitigation.flags == mitigation.flags;
        if already {
            report.applied.push(mitigation.name.to_owned());
            continue;
        }
        flags = [mitigation.flags, 0, 0, 0];
        // SAFETY: as above.
        let set = unsafe {
            SetProcessMitigationPolicy(
                mitigation.policy,
                flags.as_ptr().cast(),
                std::mem::size_of::<u32>(),
            )
        };
        if set != 0 {
            report.applied.push(mitigation.name.to_owned());
        } else {
            let error = last_error();
            // ERROR_WRITE_PROTECT: Windows won't lock the window system
            // away from a process that has already started using it, which
            // a helper does as soon as it loads. Everything else is
            // still on, and this wall guards a kernel interface the
            // helper never calls, so it is noted, not counted as missing.
            if mitigation.policy == 4 && error.raw_os_error() == Some(19) {
                report
                    .applied
                    .push("no win32k (not supported in this process)".to_owned());
            } else {
                report.missing.push(format!(
                    "the `{}` policy could not be set ({error})",
                    mitigation.name
                ));
            }
        }
    }
}
