use super::*;

pub(super) fn launch_once(
    program: &Path,
    arguments: &[OsString],
    environment: &[(OsString, OsString)],
    stderr: &Stderr,
    confine: &Confine,
    policy: bool,
    breakaway: bool,
) -> Result<Helper> {
    let container = Container::open()?;
    for grant in grants(program, confine) {
        if let Err(error) = container.grant(&grant) {
            // The helper's own folder may be Program Files, whose ACL the
            // person can't change and which ALL APPLICATION PACKAGES
            // already reads; if it doesn't, CreateProcess says so below.
            // The store and the cache are the person's own.
            // A folder above the cache that refuses the pass-through
            // grant matters only to a token without "bypass traverse
            // checking"; if the container needs it, its self-test says.
            match grant.access {
                Access::ReadExecute => {
                    tracing::debug!(%error, "the helper's folder keeps its ACL");
                }
                Access::Traverse => {
                    tracing::warn!(%error, "a folder above the plugin cache keeps its ACL");
                }
                Access::Read | Access::ReadWrite => return Err(error),
            }
        }
    }
    let job = JobHandle::new(super::super::super::job_memory_limit(confine.memory_bytes))
        .context("the plugin helper's job object could not be made")?;
    // The child reads the first pipe and writes the second.
    let (child_stdin, parent_stdin) = pipe().context("the helper's input pipe")?;
    let (parent_stdout, child_stdout) = pipe().context("the helper's output pipe")?;
    not_inheritable(&parent_stdin).context("the helper's input pipe")?;
    not_inheritable(&parent_stdout).context("the helper's output pipe")?;
    let child_stderr = stderr_handle(stderr).context("the helper's standard error")?;
    let handles: [HANDLE; 3] = [
        child_stdin.as_raw_handle(),
        child_stdout.as_raw_handle(),
        child_stderr.as_raw_handle(),
    ];
    let capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: container.0,
        Capabilities: std::ptr::null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };
    let mitigations: u64 = CREATION_MITIGATIONS;
    let child_policy: u32 = CHILD_PROCESS_RESTRICTED;
    let mut attributes =
        Attributes::new(if policy { 4 } else { 2 }).context("the helper's process attributes")?;
    attributes
        .set(
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
            (&raw const capabilities).cast(),
            std::mem::size_of::<SECURITY_CAPABILITIES>(),
        )
        .context("the helper's AppContainer attribute")?;
    attributes
        .set(
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
            handles.as_ptr().cast(),
            std::mem::size_of_val(&handles),
        )
        .context("the helper's handle list")?;
    if policy {
        attributes
            .set(
                PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY,
                (&raw const mitigations).cast(),
                std::mem::size_of::<u64>(),
            )
            .context("the helper's mitigation policy")?;
        attributes
            .set(
                PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
                (&raw const child_policy).cast(),
                std::mem::size_of::<u32>(),
            )
            .context("the helper's child process policy")?;
    }
    // SAFETY: a zeroed plain-data structure, filled below.
    let mut startup: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    startup.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = handles[0];
    startup.StartupInfo.hStdOutput = handles[1];
    startup.StartupInfo.hStdError = handles[2];
    startup.lpAttributeList = attributes.list();
    let program_w = wide(program.as_os_str());
    let mut command = wide(OsStr::new(&command_line(program, arguments)));
    let block = environment_block(environment);
    let cwd = wide(confine.cache.as_os_str());
    // SAFETY: a zeroed plain-data structure the call fills.
    let mut info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: every pointer names a NUL-terminated buffer or a complete
    // structure that lives across the call; the attribute list's values
    // (`capabilities`, `handles`, `mitigations`, `child_policy`) live in
    // this frame too.
    let created = unsafe {
        CreateProcessW(
            program_w.as_ptr(),
            command.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            DETACHED_PROCESS
                | if breakaway {
                    CREATE_BREAKAWAY_FROM_JOB
                } else {
                    0
                }
                | CREATE_SUSPENDED
                | CREATE_UNICODE_ENVIRONMENT
                | EXTENDED_STARTUPINFO_PRESENT,
            block.as_ptr().cast(),
            cwd.as_ptr(),
            &raw const startup.StartupInfo,
            &raw mut info,
        )
    };
    if created == 0 {
        let error = last_error();
        // 203: the block lacked a variable the AppContainer start looks
        // up; say which were given, so the check names the gap.
        let given = if error.raw_os_error() == Some(203) {
            let names: Vec<String> = environment
                .iter()
                .map(|(key, _)| key.to_string_lossy().into_owned())
                .collect();
            format!(" (the environment given: {})", names.join(", "))
        } else {
            String::new()
        };
        return Err(anyhow!(
            "could not start {} in an AppContainer: {error}{given}",
            program.display(),
        ));
    }
    // SAFETY: handles the call returned, owned from here.
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(info.hProcess),
            OwnedHandle::from_raw_handle(info.hThread),
        )
    };
    // The child has its copies; the parent's are closed so the pipes
    // report the child's end closing.
    drop(child_stdin);
    drop(child_stdout);
    drop(child_stderr);
    // A helper that can't be put in the job still runs, in its container:
    // without the job it has no memory ceiling and doesn't end with
    // Icebreak by itself (it ends when its pipe does), which the sandbox
    // check says.
    let job = match job.assign(process.as_raw_handle()) {
        Ok(()) => Job(Some(job)),
        Err(error) => {
            tracing::warn!(
                %error,
                "the plugin helper could not be put in its job object; it runs in its AppContainer without one"
            );
            Job(None)
        }
    };
    // SAFETY: the main thread's handle, suspended by CREATE_SUSPENDED.
    if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
        let error = last_error();
        // SAFETY: as above.
        unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        return Err(anyhow!("the helper could not be resumed: {error}"));
    }
    drop(thread);
    Ok(Helper {
        child: Process(Inner::Raw(RawProcess {
            handle: process,
            id: info.dwProcessId,
        })),
        stdin: File::from(parent_stdin),
        stdout: File::from(parent_stdout),
        job,
    })
}
