use std::ffi::{OsStr, OsString};

use std::fs::File;

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};

use std::path::Path;

use std::process::ExitStatus;

use anyhow::{Context, Result, anyhow};

use windows_sys::Win32::Foundation::{
    DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GENERIC_WRITE,
    HANDLE, HANDLE_FLAG_INHERIT, HLOCAL, INVALID_HANDLE_VALUE, LocalFree, SetHandleInformation,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};

use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW,
    EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE, REVOKE_ACCESS,
    SE_FILE_OBJECT, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN,
    TRUSTEE_W,
};

use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};

use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, FreeSid, GetSecurityDescriptorDacl, GetSecurityDescriptorSacl,
    GetTokenInformation, LABEL_SECURITY_INFORMATION, NO_INHERITANCE,
    PROTECTED_DACL_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES,
    SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_QUERY, TOKEN_USER, TokenUser,
};

use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, READ_CONTROL,
    WRITE_OWNER,
};

use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE};

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_BASIC_UI_RESTRICTIONS,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};

use windows_sys::Win32::System::Pipes::CreatePipe;

use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, GetExitCodeProcess, INFINITE,
    InitializeProcThreadAttributeList, OpenProcessToken,
    PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
    PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject,
};

use super::super::{Confine, Helper, Inner, Job, Process, Stderr};

use super::{
    Access, CHILD_PROCESS_RESTRICTED, CONTAINER_DESCRIPTION, CONTAINER_DISPLAY, CONTAINER_NAME,
    CREATE_BREAKAWAY_FROM_JOB, CREATION_MITIGATIONS, DETACHED_PROCESS, Grant, JobPlan,
    LOW_LABEL_SDDL, command_line, environment_block, grants, wide,
};

mod attributes;
mod launch_once;
mod user_sid;

pub use attributes::*;
use launch_once::*;
pub use user_sid::*;

fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

/// Memory `LocalAlloc` gave, freed with it.
struct Local(*mut core::ffi::c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a block a Win32 call allocated for us with LocalAlloc.
            unsafe { LocalFree(self.0 as HLOCAL) };
        }
    }
}

/// The job object, as a handle whose closing ends every process in it.
pub struct JobHandle(OwnedHandle);

impl JobHandle {
    /// A job with [`JobPlan::new`]'s limits for `memory_bytes`.
    pub fn new(memory_bytes: u64) -> std::io::Result<Self> {
        // SAFETY: an anonymous job with default security.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            let error = last_error();
            return Err(std::io::Error::new(
                error.kind(),
                format!("CreateJobObjectW: {error}"),
            ));
        }
        // SAFETY: a handle the call above returned, owned from here.
        let job = JobHandle(unsafe { OwnedHandle::from_raw_handle(handle) });
        job.set_memory(memory_bytes).map_err(|error| {
            std::io::Error::new(
                error.kind(),
                format!("the job's limits (kill on close, one process, memory): {error}"),
            )
        })?;
        // The desktop walls are worth a warning, not the job: without the
        // job the helper has no memory ceiling and outlives a crashed
        // Icebreak. The helper reports what the kernel holds either way.
        if let Err(error) = job.set_ui(super::UILIMIT_ALL) {
            tracing::warn!(%error, "the plugin helper's job refused its UI restrictions");
        }
        Ok(job)
    }

    /// Sets the job's UI restrictions to `bits`.
    fn set_ui(&self, bits: u32) -> std::io::Result<()> {
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: bits,
        };
        // SAFETY: a complete structure of the size passed.
        let set = unsafe {
            SetInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectBasicUIRestrictions,
                (&raw const ui).cast(),
                std::mem::size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
            )
        };
        if set == 0 {
            return Err(last_error());
        }
        Ok(())
    }

    /// Sets the extended limits with `memory_bytes` as the commit limit.
    /// The flags go with it every time: the structure is set whole.
    pub fn set_memory(&self, memory_bytes: u64) -> std::io::Result<()> {
        let plan = JobPlan::new(memory_bytes);
        // SAFETY: a zeroed plain-data structure, filled below.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = plan.limit_flags;
        limits.BasicLimitInformation.ActiveProcessLimit = plan.active_processes;
        limits.JobMemoryLimit = usize::try_from(plan.memory_bytes).unwrap_or(usize::MAX);
        // SAFETY: a complete structure of the size passed.
        let set = unsafe {
            SetInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            return Err(last_error());
        }
        Ok(())
    }

    /// Puts `process` in the job. `process` is a live process handle the
    /// caller owns; it is only passed on to the kernel, never read.
    pub(crate) fn assign(&self, process: RawHandle) -> std::io::Result<()> {
        // SAFETY: two live handles.
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) } == 0 {
            return Err(last_error());
        }
        Ok(())
    }
}

/// A process started by `CreateProcessW` here: its handle and id.
pub struct RawProcess {
    handle: OwnedHandle,
    id: u32,
}

impl RawProcess {
    pub fn id(&self) -> u32 {
        self.id
    }

    fn exit_status(&self) -> std::io::Result<ExitStatus> {
        use std::os::windows::process::ExitStatusExt;
        let mut code = 0;
        // SAFETY: a live process handle and a DWORD the call writes.
        if unsafe { GetExitCodeProcess(self.handle.as_raw_handle(), &raw mut code) } == 0 {
            return Err(last_error());
        }
        Ok(ExitStatus::from_raw(code))
    }

    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        // SAFETY: a live process handle; a zero wait only asks.
        match unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => self.exit_status().map(Some),
            WAIT_TIMEOUT => Ok(None),
            _ => Err(last_error()),
        }
    }

    pub fn kill(&mut self) -> std::io::Result<()> {
        // SAFETY: a live process handle.
        if unsafe { TerminateProcess(self.handle.as_raw_handle(), 1) } == 0 {
            let error = last_error();
            // Already gone is what a kill wants.
            if self.try_wait()?.is_some() {
                return Ok(());
            }
            return Err(error);
        }
        Ok(())
    }

    pub fn wait(&mut self) -> std::io::Result<ExitStatus> {
        // SAFETY: a live process handle.
        if unsafe { WaitForSingleObject(self.handle.as_raw_handle(), INFINITE) } != WAIT_OBJECT_0 {
            return Err(last_error());
        }
        self.exit_status()
    }
}

/// The AppContainer's SID, made or found.
struct Container(PSID);

impl Drop for Container {
    fn drop(&mut self) {
        // SAFETY: a SID the profile API allocated for us.
        unsafe { FreeSid(self.0) };
    }
}

impl Container {
    fn open() -> Result<Self> {
        let name = wide(OsStr::new(CONTAINER_NAME));
        let display = wide(OsStr::new(CONTAINER_DISPLAY));
        let description = wide(OsStr::new(CONTAINER_DESCRIPTION));
        let mut sid: PSID = std::ptr::null_mut();
        // SAFETY: NUL-terminated strings, no capabilities, and a SID the
        // call allocates on success.
        let made = unsafe {
            CreateAppContainerProfile(
                name.as_ptr(),
                display.as_ptr(),
                description.as_ptr(),
                std::ptr::null(),
                0,
                &raw mut sid,
            )
        };
        if made >= 0 && !sid.is_null() {
            return Ok(Container(sid));
        }
        // HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS): the profile is this
        // user's from an earlier run.
        let already = 0x8007_0000u32 | ERROR_ALREADY_EXISTS;
        if made as u32 != already {
            return Err(anyhow!(
                "the AppContainer profile could not be made (HRESULT {made:#010x})"
            ));
        }
        // SAFETY: as above.
        let derived =
            unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &raw mut sid) };
        if derived < 0 || sid.is_null() {
            return Err(anyhow!(
                "the AppContainer profile exists but its SID could not be read (HRESULT {derived:#010x})"
            ));
        }
        Ok(Container(sid))
    }

    /// Labels the folder Low where the grant says so (first, since a
    /// folder that can't be labelled is made again), then gives it its
    /// DACL: Icebreak's own with this grant ([`super::own_dacl_sddl`]),
    /// or this grant added to what it has, with any ACE an older build
    /// gave the helper's package there taken away (that ACE alone keeps
    /// a Low token out).
    fn grant(&self, grant: &Grant) -> Result<()> {
        if grant.label_low {
            prepare_low_folder(&grant.path).map_err(|reason| anyhow!("{reason}"))?;
        }
        let all_packages =
            SidString::parse(super::ALL_PACKAGES_SID).map_err(|reason| anyhow!("{reason}"))?;
        let sid = match grant.who {
            super::Who::AllPackages => all_packages.0,
            super::Who::Package => self.0,
        };
        if grant.own {
            return set_own_dacl(&grant.path, &[(sid, grant.access.mask(), true)])
                .map_err(|reason| anyhow!("{reason}"));
        }
        let revoke = (grant.who == super::Who::AllPackages).then_some(self.0);
        // Passing through is for the folder itself; what it holds keeps
        // its own ACL.
        let inheritance = if grant.access == super::Access::Traverse {
            NO_INHERITANCE
        } else {
            SUB_CONTAINERS_AND_OBJECTS_INHERIT
        };
        add_ace(&grant.path, sid, grant.access.mask(), inheritance, revoke)
            .map_err(|reason| anyhow!("{reason}"))
    }
}

/// A SID made from its string form, freed with it.
struct SidString(PSID);

impl SidString {
    fn parse(text: &str) -> std::result::Result<Self, String> {
        let wide_text = wide(OsStr::new(text));
        let mut sid: PSID = std::ptr::null_mut();
        // SAFETY: a NUL-terminated string; the SID is LocalAlloc'd.
        if unsafe { ConvertStringSidToSidW(wide_text.as_ptr(), &raw mut sid) } == 0 {
            return Err(format!(
                "the SID {text} could not be made ({})",
                last_error()
            ));
        }
        Ok(SidString(sid))
    }
}

impl Drop for SidString {
    fn drop(&mut self) {
        // SAFETY: a SID ConvertStringSidToSidW allocated.
        unsafe { LocalFree(self.0 as HLOCAL) };
    }
}

/// `sid` in its string form.
fn sid_text(sid: PSID) -> std::result::Result<String, String> {
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: a valid SID; the string is LocalAlloc'd and freed by `Local`.
    if unsafe { ConvertSidToStringSidW(sid, &raw mut text) } == 0 || text.is_null() {
        return Err(format!("a SID could not be written out ({})", last_error()));
    }
    let text = Local(text.cast());
    Ok(utf16_z(text.0.cast()))
}

/// A NUL-terminated UTF-16 string as a `String`.
fn utf16_z(start: *const u16) -> String {
    // SAFETY: the callers pass strings Windows made, NUL-terminated.
    unsafe {
        let mut length = 0;
        while *start.add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(start, length))
    }
}

/// Parts `what` of a descriptor, written out as SDDL by Windows.
fn descriptor_sddl(
    descriptor: *mut core::ffi::c_void,
    what: u32,
) -> std::result::Result<String, String> {
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: a live descriptor; the string is LocalAlloc'd.
    let converted = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            1,
            what,
            &raw mut text,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 || text.is_null() {
        return Err(format!(
            "a descriptor could not be written out ({})",
            last_error()
        ));
    }
    let text = Local(text.cast());
    Ok(utf16_z(text.0.cast()))
}
