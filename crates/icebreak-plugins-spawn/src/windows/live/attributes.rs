use super::*;

/// Makes sure `path`, the helper's compile cache, is a folder labelled Low
/// (inherited by what it holds), so a Low-integrity helper, an
/// AppContainer's included, may write it. Run by Icebreak at Medium before
/// the helper starts: a Low process can relabel nothing.
///
/// A folder labelled Low already is left alone, so a later start needs no
/// right beyond reading its security. A missing one is made with the label.
/// An existing one is labelled in place where Icebreak holds `WRITE_OWNER`
/// (a profile folder, where the person has Full control); elsewhere (a
/// folder under `C:\`, where the person has Modify) it is moved aside, a
/// labelled one is made in its place, and the old one is deleted: it holds
/// compiled modules only, which are compiled again.
pub fn prepare_low_folder(path: &Path) -> std::result::Result<super::super::LowFolder, String> {
    use super::super::LowFolder;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("`{}` could not be made ({error})", parent.display()))?;
        remove_replaced(parent, path);
    }
    if !path.exists() {
        match create_low_folder(path) {
            Ok(()) => return Ok(LowFolder::Created),
            // Made by someone else meanwhile: treat it as existing.
            Err(_) if path.is_dir() => {}
            Err(reason) => return Err(reason),
        }
    }
    if is_low(path) {
        return Ok(LowFolder::AlreadyLow);
    }
    let in_place = match set_low_label(path) {
        Ok(()) if is_low(path) => return Ok(LowFolder::Labelled),
        Ok(()) => "it reads back without the label".to_owned(),
        Err(error) => format!("error {error}"),
    };
    let aside = replaced_name(path);
    std::fs::rename(path, &aside).map_err(|error| {
        format!(
            "`{}` could not be labelled Low ({in_place}) nor moved aside to be made again ({error})",
            path.display()
        )
    })?;
    let made = create_low_folder(path);
    // Compiled modules only; what can't be deleted now is retried at the
    // next start.
    let _ = std::fs::remove_dir_all(&aside);
    made.map(|()| LowFolder::Replaced).map_err(|reason| {
        format!(
            "`{}` could not be labelled Low ({in_place}) nor made again with the label ({reason})",
            path.display()
        )
    })
}

/// Where a cache that couldn't be labelled is moved before it is deleted.
pub(super) fn replaced_name(path: &Path) -> std::path::PathBuf {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".replaced-{millis}"));
    path.with_file_name(name)
}

/// Deletes what an earlier start moved aside and couldn't delete then.
pub(super) fn remove_replaced(parent: &Path, path: &Path) {
    let Some(name) = path.file_name().and_then(OsStr::to_str) else {
        return;
    };
    let prefix = format!("{name}.replaced-");
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|other| other.starts_with(&prefix))
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// An inheritable pipe pair, the parent's end made non-inheritable.
pub(super) fn pipe() -> std::io::Result<(OwnedHandle, OwnedHandle)> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: 1,
    };
    let mut read: HANDLE = std::ptr::null_mut();
    let mut write: HANDLE = std::ptr::null_mut();
    // SAFETY: two handles the call writes; default buffer size.
    if unsafe { CreatePipe(&raw mut read, &raw mut write, &raw const attributes, 0) } == 0 {
        return Err(last_error());
    }
    // SAFETY: handles the call above returned, owned from here.
    Ok(unsafe {
        (
            OwnedHandle::from_raw_handle(read),
            OwnedHandle::from_raw_handle(write),
        )
    })
}

pub(super) fn not_inheritable(handle: &OwnedHandle) -> std::io::Result<()> {
    // SAFETY: a live handle; clearing one flag.
    if unsafe { SetHandleInformation(handle.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) } == 0 {
        return Err(last_error());
    }
    Ok(())
}

/// An inheritable duplicate of `handle`.
pub(super) fn inheritable_copy(handle: RawHandle) -> std::io::Result<OwnedHandle> {
    let mut copy: HANDLE = std::ptr::null_mut();
    // SAFETY: a live source handle in this process; the copy is written
    // on success.
    let made = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            handle,
            GetCurrentProcess(),
            &raw mut copy,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        )
    };
    if made == 0 {
        return Err(last_error());
    }
    // SAFETY: a handle the call returned, owned from here.
    Ok(unsafe { OwnedHandle::from_raw_handle(copy) })
}

/// The `NUL` device, inheritable, for writing.
pub(super) fn null_device() -> std::io::Result<OwnedHandle> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: 1,
    };
    let name = wide(OsStr::new("NUL"));
    // SAFETY: a NUL-terminated device name and complete attributes.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            &raw const attributes,
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(last_error());
    }
    // SAFETY: a handle the call returned, owned from here.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// The helper's standard error as an inheritable handle.
pub(super) fn stderr_handle(stderr: &Stderr) -> std::io::Result<OwnedHandle> {
    match stderr {
        Stderr::Null => null_device(),
        Stderr::File(file) => inheritable_copy(file.as_raw_handle()),
        Stderr::Inherit => {
            // SAFETY: a query for the process's own standard handle.
            let own = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
            if own.is_null() || own == INVALID_HANDLE_VALUE {
                // A windowed Icebreak started from Explorer has none.
                return null_device();
            }
            inheritable_copy(own)
        }
    }
}

/// A `PROC_THREAD_ATTRIBUTE_LIST` with room for `count` attributes, in
/// memory aligned for anything the kernel puts there.
pub(super) struct Attributes {
    pub(super) storage: Vec<u64>,
}

impl Attributes {
    pub(super) fn new(count: u32) -> std::io::Result<Self> {
        let mut size = 0usize;
        // SAFETY: a size query, as the API documents: a null list and a
        // size the call writes; it fails with ERROR_INSUFFICIENT_BUFFER
        // by design.
        unsafe {
            InitializeProcThreadAttributeList(std::ptr::null_mut(), count, 0, &raw mut size);
        }
        if size == 0 {
            return Err(last_error());
        }
        let mut storage = vec![0u64; size.div_ceil(8)];
        // SAFETY: a buffer of the size the first call asked for.
        if unsafe {
            InitializeProcThreadAttributeList(storage.as_mut_ptr().cast(), count, 0, &raw mut size)
        } == 0
        {
            return Err(last_error());
        }
        Ok(Attributes { storage })
    }

    pub(super) fn list(&mut self) -> *mut core::ffi::c_void {
        self.storage.as_mut_ptr().cast()
    }

    /// Adds one attribute; `value` must outlive the `CreateProcessW` call.
    pub(super) fn set(
        &mut self,
        attribute: u32,
        value: *const core::ffi::c_void,
        size: usize,
    ) -> std::io::Result<()> {
        // SAFETY: an initialized list and a value the caller keeps alive.
        if unsafe {
            UpdateProcThreadAttribute(
                self.list(),
                0,
                attribute as usize,
                value,
                size,
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        } == 0
        {
            return Err(last_error());
        }
        Ok(())
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: a list the constructor initialized.
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

/// Starts `program` inside the AppContainer and the job, with exactly the
/// three standard handles, suspended until the job holds it. `stderr` is
/// only borrowed (its handle is duplicated), so a caller whose launch fails
/// still has it for the ordinary start.
pub fn launch(
    program: &Path,
    arguments: &[OsString],
    environment: &[(OsString, OsString)],
    stderr: &Stderr,
    confine: &Confine,
) -> Result<Helper> {
    // The strongest start first, then the same with one thing taken off at
    // a time that some Windows refuses: the creation-time mitigation
    // policies (the helper sets what it can on itself afterwards), and
    // breaking away from the job Icebreak was started in. A container with
    // less is far better than none, and every reason is kept for the
    // sandbox check.
    let mut reasons = Vec::new();
    for (policy, breakaway) in [(true, true), (false, true), (true, false), (false, false)] {
        match launch_once(
            program,
            arguments,
            environment,
            stderr,
            confine,
            policy,
            breakaway,
        ) {
            Ok(helper) => {
                if !reasons.is_empty() {
                    tracing::warn!(
                        reasons = %reasons.join("; "),
                        policy,
                        breakaway,
                        "the plugin helper started in its AppContainer after an earlier attempt failed"
                    );
                }
                return Ok(helper);
            }
            Err(error) => reasons.push(format!(
                "{} policies, {}: {error:#}",
                if policy { "with" } else { "without" },
                if breakaway {
                    "breaking away"
                } else {
                    "inside the job"
                },
            )),
        }
    }
    Err(anyhow!("{}", reasons.join("; ")))
}
