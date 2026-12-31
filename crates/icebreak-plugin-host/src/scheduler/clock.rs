//! What a guest call is charged: its own processor time.

use std::time::Duration;

use super::Running;
use std::time::Instant;

/// How many budgets a call may be out for on the wall when the machine gives it
/// too little processor time to spend its one: a guest that isn't running costs
/// nobody a core, and the parent stops waiting for a hook at its own deadline.
const STARVED: u32 = 10;

/// The shortest wait before a call out of wall time is looked at again.
const SOONEST: Duration = Duration::from_millis(1);

impl Running {
    /// When the watchdog next looks at this call, which is in the past when it
    /// is overdue, or `None` while it hasn't started.
    ///
    /// A deadline is a guest's own time. What a host call held it for moves it
    /// later, and so does what the machine kept it off a processor for: a
    /// compile taking every core isn't the plugin being slow.
    pub(super) fn due(&self, now: Instant) -> Option<Instant> {
        let deadline = self.deadline?;
        let due = self.clock.due(deadline, now);
        if self.fired || due > now {
            return Some(due);
        }
        let Some(worker) = &self.worker else {
            return Some(due);
        };
        let left = self.budget.saturating_sub(worker.used());
        let last = due + self.budget * STARVED;
        if left.is_zero() || last <= now {
            return Some(due);
        }
        // Never sooner than this: a call preempted with a sliver of its budget
        // left would otherwise have the watchdog spin until it runs again.
        Some((now + left.max(SOONEST)).min(last))
    }
}

/// The processor time one thread takes, readable from any other: what it had
/// taken when this was made, and where to look again.
pub(crate) struct ThreadClock {
    source: Source,
    started: Duration,
}

impl ThreadClock {
    /// The calling thread's, or `None` where a thread's time can't be read from
    /// another: the wall clock is then all there is.
    pub(crate) fn current() -> Option<ThreadClock> {
        let source = Source::current()?;
        let started = source.read()?;
        Some(ThreadClock { source, started })
    }

    /// What the thread has taken since. A thread that can't be read any more
    /// reads as having used up everything, so a deadline still ends its call.
    pub(crate) fn used(&self) -> Duration {
        self.source
            .read()
            .map_or(Duration::MAX, |now| now.saturating_sub(self.started))
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
struct Source(libc::clockid_t);

#[cfg(any(target_os = "linux", target_os = "android"))]
impl Source {
    fn current() -> Option<Source> {
        let mut clock = 0;
        // SAFETY: the calling thread is alive, and `clock` is a clock id this
        // writes when it answers zero.
        let failed = unsafe { libc::pthread_getcpuclockid(libc::pthread_self(), &raw mut clock) };
        (failed == 0).then_some(Source(clock))
    }

    fn read(&self) -> Option<Duration> {
        let mut now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `now` is a valid timespec this writes. The id names a thread
        // by number, so one that has ended is an error and not a bad access.
        let failed = unsafe { libc::clock_gettime(self.0, &raw mut now) } != 0;
        if failed {
            return None;
        }
        Some(Duration::new(
            u64::try_from(now.tv_sec).ok()?,
            u32::try_from(now.tv_nsec).ok()?,
        ))
    }
}

#[cfg(windows)]
struct Source(windows_sys::Win32::Foundation::HANDLE);

// SAFETY: a thread handle may be used and closed from any thread.
#[cfg(windows)]
unsafe impl Send for Source {}

#[cfg(windows)]
impl Source {
    fn current() -> Option<Source> {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThreadId, OpenThread, THREAD_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: the calling thread's own id; a failure answers null.
        let handle =
            unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, GetCurrentThreadId()) };
        (!handle.is_null()).then_some(Source(handle))
    }

    fn read(&self) -> Option<Duration> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetThreadTimes;
        let mut times = [FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        }; 4];
        let [creation, exit, kernel, user] = &mut times;
        // SAFETY: a handle this owns, and four FILETIMEs the call writes.
        let failed = unsafe {
            GetThreadTimes(
                self.0,
                &raw mut *creation,
                &raw mut *exit,
                &raw mut *kernel,
                &raw mut *user,
            )
        } == 0;
        if failed {
            return None;
        }
        let ticks = |time: &FILETIME| {
            (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
        };
        // Both in 100-nanosecond units.
        Some(Duration::from_nanos(
            (ticks(kernel) + ticks(user)).saturating_mul(100),
        ))
    }
}

#[cfg(windows)]
impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: a handle this opened, closed once.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
struct Source;

#[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
impl Source {
    fn current() -> Option<Source> {
        None
    }

    fn read(&self) -> Option<Duration> {
        None
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "android", windows)))]
mod tests {
    use super::*;

    #[test]
    fn a_thread_is_charged_for_running_and_not_for_waiting() {
        let clock = ThreadClock::current().expect("a thread's clock");
        std::thread::sleep(Duration::from_millis(60));
        assert!(clock.used() < Duration::from_millis(30));
        let used = std::thread::spawn({
            let started = Instant::now();
            move || {
                let mine = ThreadClock::current().expect("a thread's clock");
                while mine.used() < Duration::from_millis(40) {
                    std::hint::spin_loop();
                }
                started.elapsed()
            }
        });
        assert!(used.join().expect("it ran") >= Duration::from_millis(30));
    }
}
