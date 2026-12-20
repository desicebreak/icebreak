use super::*;

/// `S-1-5-21-a-b-c-RID` as `S-1-5-21-X-RID`: what a log needs to say whose
/// entry it is, without the machine's identity.
pub(super) fn short_sids(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("S-1-5-21-") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + "S-1-5-21-".len()..];
        let parts: Vec<&str> = tail.splitn(4, '-').collect();
        if parts.len() == 4
            && parts[..3]
                .iter()
                .all(|part| part.chars().all(|c| c.is_ascii_digit()))
        {
            out.push_str("S-1-5-21-X-");
            rest = parts[3];
        } else {
            out.push_str("S-1-5-21-");
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// Applies `step` to a copy of `token` and reads the store as that copy.
/// The copy needs `TOKEN_DUPLICATE` on `token`; without it nothing is
/// tried, and the answer says so rather than passing.
pub(super) fn probe(token: HANDLE, stores: &[std::path::PathBuf], step: Step) -> Probe {
    if stores.is_empty() {
        return Probe::Readable;
    }
    let stores = stores.to_vec();
    probe_with(token, step, move || {
        stores.iter().try_for_each(|store| store_readable(store))
    })
}

/// Runs `read` on a thread acting as a copy of `token` with `step` on.
pub(super) fn probe_with(
    token: HANDLE,
    step: Step,
    read: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Probe {
    let mut copy: HANDLE = std::ptr::null_mut();
    // SAFETY: a live token, no attributes, and a handle the call writes on
    // success; MAXIMUM_ALLOWED (0x02000000) asks for every right it may.
    let made = unsafe {
        DuplicateTokenEx(
            token,
            0x0200_0000,
            std::ptr::null(),
            SecurityImpersonation,
            TokenImpersonation,
            &raw mut copy,
        )
    };
    if made == 0 {
        return Probe::Untried(format!("the token could not be copied ({})", last_error()));
    }
    let copy = Owned(copy);
    let applied = match step {
        Step::LowIntegrity => lower_integrity(copy.0),
        Step::NoPrivileges { traverse } => remove_privileges(copy.0, traverse),
        Step::Both { traverse } => {
            lower_integrity(copy.0).and_then(|()| remove_privileges(copy.0, traverse))
        }
    };
    if let Err(reason) = applied {
        return Probe::Untried(format!("the step failed on the copy ({reason})"));
    }
    let handle = copy.0 as usize;
    std::thread::spawn(move || {
        // SAFETY: a null thread pointer means the calling thread; the
        // token is an impersonation token that outlives this thread.
        if unsafe { SetThreadToken(std::ptr::null(), handle as HANDLE) } == 0 {
            return Probe::Untried(format!(
                "the thread could not act as the copy ({})",
                last_error()
            ));
        }
        match read() {
            Ok(()) => Probe::Readable,
            Err(reason) => Probe::Unreadable(reason),
        }
    })
    .join()
    .unwrap_or_else(|_| Probe::Untried("the probe thread panicked".to_owned()))
}

/// The job the calling process is in, if any, and its limits.
pub(super) fn job_state() -> JobState {
    let mut state = JobState::default();
    let mut in_job = 0;
    // SAFETY: a null job handle asks about the calling process's own job;
    // `in_job` is written by the call.
    let asked =
        unsafe { IsProcessInJob(GetCurrentProcess(), std::ptr::null_mut(), &raw mut in_job) };
    if asked == 0 || in_job == 0 {
        return state;
    }
    state.in_job = true;
    // SAFETY: zeroed plain-data structures of the sizes passed; a null job
    // handle names the calling process's job.
    unsafe {
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        if QueryInformationJobObject(
            std::ptr::null_mut(),
            JobObjectExtendedLimitInformation,
            (&raw mut limits).cast(),
            size,
            std::ptr::null_mut(),
        ) != 0
        {
            let flags = limits.BasicLimitInformation.LimitFlags;
            state.kill_on_close = flags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE != 0;
            state.die_on_exception = flags & JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION != 0;
            if flags & JOB_OBJECT_LIMIT_ACTIVE_PROCESS != 0 {
                state.active_processes = Some(limits.BasicLimitInformation.ActiveProcessLimit);
            }
            if flags & JOB_OBJECT_LIMIT_JOB_MEMORY != 0 {
                state.memory_bytes = Some(limits.JobMemoryLimit as u64);
            }
        }
        let mut ui: JOBOBJECT_BASIC_UI_RESTRICTIONS = std::mem::zeroed();
        if QueryInformationJobObject(
            std::ptr::null_mut(),
            JobObjectBasicUIRestrictions,
            (&raw mut ui).cast(),
            std::mem::size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
            std::ptr::null_mut(),
        ) != 0
        {
            state.ui_restrictions = ui.UIRestrictionsClass;
        }
    }
    state
}

/// A handle that closes with it.
pub(super) struct Owned(pub(super) HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: a handle this process opened and owns.
        unsafe { CloseHandle(self.0) };
    }
}

/// Memory `LocalAlloc` gave, freed with it.
pub(super) struct Local(pub(super) *mut core::ffi::c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a block a Win32 call allocated for us with LocalAlloc.
            unsafe { LocalFree(self.0 as HLOCAL) };
        }
    }
}

/// The helper's token with every right the steps and their probes use.
/// A token that refuses the copy right gets the steps without it: then
/// the probes say they were not tried, and the steps still go on.
pub(super) fn open_token() -> Result<Owned, String> {
    let adjust = TOKEN_QUERY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_PRIVILEGES;
    open_token_for(adjust | TOKEN_DUPLICATE)
        .or_else(|_| open_token_for(adjust))
        .map_err(|error| {
        format!(
            "the helper's token could not be opened ({error}), so its integrity level and privileges stay as they are"
        )
    })
}

/// The helper's token to read only: what a helper already at Low can
/// still open (reading isn't refused up, writing is).
/// The token the calling thread acts as, to read only: the thread's own
/// when it impersonates one (a probe's lowered copy), else the
/// process's. Reading isn't refused up, so a helper already at Low can
/// still open it.
pub(super) fn open_query_token() -> Result<Owned, String> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo-handle of this thread; `token` is written on
    // success. OpenAsSelf: the check is made as the process, so a thread
    // acting as a Low copy may still read its own token.
    if unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &raw mut token) } != 0 {
        return Ok(Owned(token));
    }
    open_token_for(TOKEN_QUERY)
        .map_err(|error| format!("the helper's token could not be read ({error})"))
}

pub(super) fn open_token_for(access: u32) -> std::io::Result<Owned> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo-handle for the current process; `token` is
    // written on success.
    if unsafe { OpenProcessToken(GetCurrentProcess(), access, &raw mut token) } == 0 {
        return Err(last_error());
    }
    Ok(Owned(token))
}

pub(super) fn is_app_container(token: HANDLE) -> bool {
    let mut flag: u32 = 0;
    let mut written = 0;
    // SAFETY: `flag` is the DWORD this class writes.
    let asked = unsafe {
        GetTokenInformation(
            token,
            TokenIsAppContainer,
            (&raw mut flag).cast(),
            std::mem::size_of::<u32>() as u32,
            &raw mut written,
        )
    };
    asked != 0 && flag != 0
}

/// The token's integrity RID, if it can be read.
pub(super) fn integrity_rid(token: HANDLE) -> Option<u32> {
    let mut needed = 0;
    // SAFETY: a size query; the buffer may be null when its size is zero.
    unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            std::ptr::null_mut(),
            0,
            &raw mut needed,
        );
    }
    if needed == 0 {
        return None;
    }
    let mut buffer = vec![0u8; needed as usize];
    // SAFETY: a buffer of the size the first call asked for.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            buffer.as_mut_ptr().cast(),
            needed,
            &raw mut needed,
        )
    };
    if read == 0 {
        return None;
    }
    // SAFETY: the buffer holds a TOKEN_MANDATORY_LABEL whose SID the
    // two calls read inside it.
    unsafe {
        let label = buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let sid = (*label).Label.Sid;
        let count = *GetSidSubAuthorityCount(sid);
        if count == 0 {
            return None;
        }
        Some(*GetSidSubAuthority(sid, u32::from(count) - 1))
    }
}

/// Drops the token to Low integrity. A process may lower its own level
/// and never raise it again.
pub(super) fn lower_integrity(token: HANDLE) -> Result<(), String> {
    if integrity_rid(token).is_some_and(|rid| rid <= LOW_RID) {
        return Ok(());
    }
    let mut sid: PSID = std::ptr::null_mut();
    let text = wide(LOW_INTEGRITY_SID);
    // SAFETY: a NUL-terminated SID string; `sid` is LocalAlloc'd on success.
    if unsafe { ConvertStringSidToSidW(text.as_ptr(), &raw mut sid) } == 0 {
        return Err(format!(
            "the Low integrity SID could not be made ({}), so the helper keeps its integrity level",
            last_error()
        ));
    }
    let sid = Local(sid);
    let label = TOKEN_MANDATORY_LABEL {
        Label: windows_sys::Win32::Security::SID_AND_ATTRIBUTES {
            Sid: sid.0,
            Attributes: SE_GROUP_INTEGRITY,
        },
    };
    // SAFETY: `label` is complete and its SID lives for the call; the
    // length is the structure's plus the SID's, as the class wants.
    let set = unsafe {
        let length = std::mem::size_of::<TOKEN_MANDATORY_LABEL>() as u32
            + windows_sys::Win32::Security::GetLengthSid(sid.0);
        SetTokenInformation(
            token,
            TokenIntegrityLevel,
            (&raw const label).cast(),
            length,
        )
    };
    if set == 0 {
        return Err(format!(
            "the helper could not drop to Low integrity ({})",
            last_error()
        ));
    }
    Ok(())
}

/// Labels `path` Low, so a Low-integrity process may write under it.
/// Public to the crate's Windows tests through `sandbox-check`; the
/// parent has the same code for the AppContainer path.
pub(super) fn label_low(path: &Path) -> Result<(), String> {
    let sddl = wide(LOW_LABEL_SDDL);
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: a NUL-terminated SDDL string; the descriptor is LocalAlloc'd
    // on success and freed by `Local`.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &raw mut descriptor,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(format!(
            "the Low label could not be made ({}) for `{}`",
            last_error(),
            path.display()
        ));
    }
    let descriptor = Local(descriptor);
    let mut present = 0;
    let mut defaulted = 0;
    let mut sacl = std::ptr::null_mut();
    // SAFETY: a descriptor the call above made; the out-parameters are
    // written by the call.
    if unsafe {
        GetSecurityDescriptorSacl(
            descriptor.0,
            &raw mut present,
            &raw mut sacl,
            &raw mut defaulted,
        )
    } == 0
        || present == 0
    {
        return Err(format!(
            "the Low label has no SACL ({}) for `{}`",
            last_error(),
            path.display()
        ));
    }
    let name = wide_path(path);
    // SAFETY: a NUL-terminated path and a SACL inside a live descriptor.
    let error = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
            sacl,
        )
    };
    if error != ERROR_SUCCESS {
        return Err(format!(
            "`{}` could not be labelled Low by the helper (error {error}; labelling takes WRITE_OWNER on it, which a folder under C:\\ does not give a person who is not elevated)",
            path.display()
        ));
    }
    Ok(())
}

/// Removes every privilege the token holds, but bypass traverse checking
/// when `traverse` says to keep it.
pub(super) fn remove_privileges(token: HANDLE, traverse: bool) -> Result<(), String> {
    let keep = if traverse { traverse_luid() } else { None };
    let mut needed = 0;
    // SAFETY: a size query.
    unsafe {
        GetTokenInformation(
            token,
            TokenPrivileges,
            std::ptr::null_mut(),
            0,
            &raw mut needed,
        );
    }
    if needed == 0 {
        return Err(format!(
            "the helper's privileges could not be read ({})",
            last_error()
        ));
    }
    let mut buffer = vec![0u8; needed as usize];
    // SAFETY: a buffer of the size the first call asked for.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenPrivileges,
            buffer.as_mut_ptr().cast(),
            needed,
            &raw mut needed,
        )
    };
    if read == 0 {
        return Err(format!(
            "the helper's privileges could not be read ({})",
            last_error()
        ));
    }
    // SAFETY: the buffer holds a TOKEN_PRIVILEGES whose array runs on past
    // the structure's one declared element, inside the buffer.
    unsafe {
        let privileges = buffer.as_mut_ptr().cast::<TOKEN_PRIVILEGES>();
        let count = (*privileges).PrivilegeCount as usize;
        if count == 0 {
            return Ok(());
        }
        let first = (*privileges).Privileges.as_mut_ptr();
        for index in 0..count {
            let entry = &mut *first.add(index);
            let kept = keep.is_some_and(|luid| {
                luid.LowPart == entry.Luid.LowPart && luid.HighPart == entry.Luid.HighPart
            });
            // The kept one is passed back enabled, as a token has it by
            // default; every other is removed for good.
            entry.Attributes = if kept {
                SE_PRIVILEGE_ENABLED
            } else {
                SE_PRIVILEGE_REMOVED
            };
        }
        if AdjustTokenPrivileges(
            token,
            0,
            privileges,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ) == 0
            || GetLastError() != ERROR_SUCCESS
        {
            return Err(format!(
                "the helper's privileges could not be removed ({})",
                last_error()
            ));
        }
    }
    Ok(())
}

/// The LUID of [`super::TRAVERSE_PRIVILEGE`] on this machine.
pub(super) fn traverse_luid() -> Option<LUID> {
    let name = wide(super::super::TRAVERSE_PRIVILEGE);
    let mut luid = LUID {
        LowPart: 0,
        HighPart: 0,
    };
    // SAFETY: a NUL-terminated name and a LUID the call writes.
    (unsafe { LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &raw mut luid) } != 0)
        .then_some(luid)
}
