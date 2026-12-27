//! Real-time priority through RealtimeKit, the system service desktops lend
//! it out by, for audio threads whose user may not take it themselves.
//!
//! RealtimeKit asks for a limit on how long a real-time thread may run
//! without a pause (`RLIMIT_RTTIME`), past which the kernel first warns with
//! `SIGXCPU` and then ends the process. So a thread that runs that long, as
//! one loading a model does, goes back to normal priority at the warning,
//! and is raised again once it's through.

use std::{
    os::raw::c_int,
    sync::{
        Mutex, MutexGuard, Once, PoisonError,
        atomic::{AtomicI32, Ordering},
    },
    time::Duration,
};

use zbus::blocking::{Connection, Proxy, connection};

/// How often the threads are looked at: one that started isn't raised before,
/// and one that went back is raised again.
const LOOK: Duration = Duration::from_secs(1);
/// How often a thread is raised before it's left at normal priority.
const TRIES: u32 = 5;
/// How long RealtimeKit has to answer.
const ANSWER: Duration = Duration::from_secs(5);

struct Thread {
    id: libc::pid_t,
    name: String,
    priority: u32,
    tries: u32,
}

#[derive(Default)]
struct Threads {
    all: Vec<Thread>,
    /// A thread of this module's looks after them.
    looked_after: bool,
}

fn threads() -> MutexGuard<'static, Threads> {
    static THREADS: Mutex<Threads> = Mutex::new(Threads {
        all: Vec::new(),
        looked_after: false,
    });
    THREADS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The threads in [`threads`], for the signal's handler, which takes no lock.
static IDS: [AtomicI32; 32] = [const { AtomicI32::new(0) }; 32];

/// Forgets the thread as it ends.
struct Known(libc::pid_t);

impl Drop for Known {
    fn drop(&mut self) {
        threads().all.retain(|thread| thread.id != self.0);
        for id in &IDS {
            let _ = id.compare_exchange(self.0, 0, Ordering::Relaxed, Ordering::Relaxed);
        }
    }
}

thread_local! {
    static KNOWN: std::cell::RefCell<Option<Known>> = const { std::cell::RefCell::new(None) };
}

/// Has the calling thread, `name` in the log, raised to `priority` soon, and
/// kept there until it ends. It doesn't wait for that.
pub(super) fn raise_soon(name: &str, priority: u32) -> Result<(), String> {
    // SAFETY: it takes nothing and always succeeds.
    let id = unsafe { libc::gettid() };
    let known = threads().all.iter().any(|thread| thread.id == id);
    if known {
        return Ok(());
    }
    IDS.iter()
        .find(|free| {
            free.compare_exchange(0, id, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        })
        .ok_or("too many audio threads")?;
    KNOWN.with_borrow_mut(|known| *known = Some(Known(id)));
    let mut threads = threads();
    threads.all.push(Thread {
        id,
        name: name.to_owned(),
        priority,
        tries: 0,
    });
    if !threads.looked_after {
        std::thread::Builder::new()
            .name("icebreak-realtime".into())
            .spawn(look_after)
            .map_err(|error| error.to_string())?;
        threads.looked_after = true;
    }
    Ok(())
}

/// Raises the threads there are, until none is left.
fn look_after() {
    let mut service = None;
    loop {
        std::thread::sleep(LOOK);
        let normal: Vec<(libc::pid_t, String, u32)> = {
            let mut threads = threads();
            if threads.all.is_empty() {
                threads.looked_after = false;
                return;
            }
            threads
                .all
                .iter_mut()
                .filter(|thread| thread.tries < TRIES && !is_realtime(thread.id))
                .map(|thread| {
                    thread.tries += 1;
                    (thread.id, thread.name.clone(), thread.priority)
                })
                .collect()
        };
        for (id, thread, priority) in normal {
            let raised = match &service {
                Some(service) => raise(service, id, priority),
                None => connect().and_then(|connected| {
                    let raised = raise(&connected, id, priority);
                    service = Some(connected);
                    raised
                }),
            };
            match raised {
                Ok(()) => tracing::info!(
                    thread,
                    how = format!("RealtimeKit, SCHED_RR {priority}"),
                    "an audio thread raised its priority"
                ),
                Err(error) => {
                    tracing::info!(thread, %error, "an audio thread stays at normal priority");
                    // It says the same each time.
                    let mut threads = threads();
                    if let Some(thread) = threads.all.iter_mut().find(|thread| thread.id == id) {
                        thread.tries = TRIES;
                    }
                }
            }
        }
    }
}

/// RealtimeKit, with this process under the limit it asks for.
fn connect() -> zbus::Result<Proxy<'static>> {
    let bus: Connection = connection::Builder::system()?
        .method_timeout(ANSWER)
        .build()?;
    let service = Proxy::new(
        &bus,
        "org.freedesktop.RealtimeKit1",
        "/org/freedesktop/RealtimeKit1",
        "org.freedesktop.RealtimeKit1",
    )?;
    let most: i64 = service.get_property("RTTimeUSecMax")?;
    limit(u64::try_from(most).unwrap_or(0)).map_err(|error| zbus::Error::Failure(error.into()))?;
    Ok(service)
}

fn raise(service: &Proxy<'_>, id: libc::pid_t, priority: u32) -> zbus::Result<()> {
    let id = u64::try_from(id).map_err(|error| zbus::Error::Failure(error.to_string()))?;
    service
        .call_method("MakeThreadRealtime", &(id, priority))
        .map(drop)
}

/// Lets real-time threads run for `most` microseconds at a stretch, and has
/// them warned halfway there.
fn limit(most: u64) -> Result<(), &'static str> {
    static HANDLED: Once = Once::new();
    if most == 0 {
        return Err("RealtimeKit allows no time");
    }
    HANDLED.call_once(|| {
        // SAFETY: all zeros is a valid `sigaction`, with no signal blocked,
        // and the handler only makes calls a handler may.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = warned as extern "C" fn(c_int) as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            libc::sigaction(libc::SIGXCPU, &action, std::ptr::null_mut());
        }
    });
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` outlives both calls.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_RTTIME, &mut limit) != 0 {
            return Err("this process's limits can't be read");
        }
        limit.rlim_max = limit.rlim_max.min(most);
        limit.rlim_cur = limit.rlim_max / 2;
        if libc::setrlimit(libc::RLIMIT_RTTIME, &limit) != 0 {
            return Err("this process's limits can't be set");
        }
    }
    Ok(())
}

fn is_realtime(id: libc::pid_t) -> bool {
    // SAFETY: it only reads how the thread is scheduled.
    let policy = unsafe { libc::sched_getscheduler(id) };
    policy >= 0
        && matches!(
            policy & !libc::SCHED_RESET_ON_FORK,
            libc::SCHED_FIFO | libc::SCHED_RR
        )
}

/// A real-time thread ran for long at a stretch: it goes back to normal
/// priority. The kernel gives the signal to that thread; should another get
/// it, all go back.
extern "C" fn warned(_: c_int) {
    // SAFETY: each is a plain system call, which a handler may make, and what
    // it leaves in `errno` is put back for whoever was interrupted.
    unsafe {
        let error = libc::__errno_location();
        let before = *error;
        if is_realtime(0) {
            to_normal(0);
        } else {
            for id in &IDS {
                let id = id.load(Ordering::Relaxed);
                if id != 0 && is_realtime(id) {
                    to_normal(id);
                }
            }
        }
        *error = before;
    }
}

/// Puts a thread back to normal priority, 0 for the calling one.
fn to_normal(id: libc::pid_t) {
    let param = libc::sched_param { sched_priority: 0 };
    // SAFETY: `param` outlives the call.
    unsafe {
        libc::sched_setscheduler(id, libc::SCHED_OTHER | libc::SCHED_RESET_ON_FORK, &param);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Waits up to `seconds` for the calling thread to be real-time or not.
    fn becomes(realtime: bool, seconds: u64) -> bool {
        let until = Instant::now() + Duration::from_secs(seconds);
        while is_realtime(0) != realtime {
            if Instant::now() > until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    #[test]
    #[ignore = "needs RealtimeKit running, and a user it lends priority to"]
    fn a_thread_that_runs_for_long_goes_back_and_is_raised_again() {
        std::thread::spawn(|| {
            raise_soon("test", 9).unwrap();
            assert!(becomes(true, 10), "RealtimeKit raises it");
            // Longer than the kernel lets a real-time thread run.
            let until = Instant::now() + Duration::from_millis(600);
            let mut went_back = false;
            while Instant::now() < until {
                went_back |= !is_realtime(0);
            }
            assert!(went_back, "it went back while it ran");
            assert!(becomes(true, 10), "it's raised again");
        })
        .join()
        .unwrap();
        assert!(threads().all.is_empty());
        assert!(IDS.iter().all(|id| id.load(Ordering::Relaxed) == 0));
    }
}
