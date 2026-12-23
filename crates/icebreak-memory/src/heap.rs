//! The pages the allocator holds free, which only it can give back.

/// Gives the free pages of glibc's or Android's allocator back to the system,
/// and says how much the process's own memory fell by. Takes the allocator's
/// locks for a few milliseconds, so it never runs on the window's thread.
/// Elsewhere there is no measured way to, so nothing is done.
pub(crate) fn release() -> u64 {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        let before = anonymous();
        // SAFETY: malloc_trim only gives back pages the allocator holds free.
        unsafe { libc::malloc_trim(0) };
        before.saturating_sub(anonymous())
    }
    #[cfg(target_os = "android")]
    {
        /// bionic's `M_PURGE`, from Android 9.
        const M_PURGE: libc::c_int = -101;
        unsafe extern "C" {
            fn mallopt(parameter: libc::c_int, value: libc::c_int) -> libc::c_int;
        }
        let before = anonymous();
        // SAFETY: M_PURGE only gives back pages the allocator holds free.
        unsafe { mallopt(M_PURGE, 0) };
        before.saturating_sub(anonymous())
    }
    #[cfg(not(any(all(target_os = "linux", target_env = "gnu"), target_os = "android")))]
    0
}

/// The process's private anonymous memory in bytes, `RssAnon`.
#[cfg(any(all(target_os = "linux", target_env = "gnu"), target_os = "android"))]
fn anonymous() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            let line = status.lines().find(|line| line.starts_with("RssAnon:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .map_or(0, |kib| kib * 1024)
}
