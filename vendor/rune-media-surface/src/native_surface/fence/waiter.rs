//! Lazily-spawned off-UI-thread readiness waiter for deferred producer acquire fences.

use super::super::{Frame, NativeSurface};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::{JoinHandle, ThreadId};

#[cfg(any(target_os = "linux", target_os = "android"))]
use super::fd_wait;

/// Non-blocking or bounded-timeout outcome of probing one deferred producer fence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PollStatus {
    Pending,
    Ready,
    Failed(String),
}

/// Platform or test callback polling a deferred producer fence for up to `timeout_ms`.
pub(crate) type WaitStep = Box<dyn FnMut(u32) -> PollStatus + Send>;

/// Result of attempting to import a frame whose producer fence may require off-UI-thread deferral.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux", target_os = "android", target_os = "windows"))]
pub(crate) enum ImportStep<T> {
    Ready(T),
    #[cfg_attr(any(target_os = "linux", target_os = "android"), allow(dead_code, reason = "Linux/Android defer via DeferredFd"))]
    Deferred(WaitStep),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    DeferredFd(std::os::fd::OwnedFd),
}

enum WaitTarget {
    Step(WaitStep),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    Fd(std::os::fd::OwnedFd),
}

struct WaitJob {
    surface_key: usize,
    frame_ptr: usize,
    frame: Weak<Frame>,
    surface: NativeSurface,
    target: WaitTarget,
}

struct InFlight {
    surface_key: usize,
    frame_ptr: usize,
    cancelled: bool,
}

#[derive(Default)]
struct WaiterState {
    jobs: VecDeque<WaitJob>,
    /// Jobs actively being polled off-lock so duplicate `watch` calls coalesce without spawning
    /// duplicates and surface removal discards in-flight waits.
    in_flight: Vec<InFlight>,
    /// When true, the worker exits cleanly once `jobs` drains instead of parking.
    exit_when_idle: bool,
    /// Immediate shutdown requested (or worker exiting); `run_waiter` returns promptly and only
    /// `WaiterExitGuard::drop` transitions `stopped = true` + `wake.notify_all()`.
    stop_requested: bool,
    /// Set only by `WaiterExitGuard::drop` after `run_waiter` exits and drops remaining jobs.
    stopped: bool,
}

struct WaiterShared {
    state: Mutex<WaiterState>,
    wake: Condvar,
    #[cfg(any(target_os = "linux", target_os = "android"))]
    wake_fd: Option<fd_wait::WakeFd>,
}

impl WaiterShared {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn notify_fd(&self) {
        if let Some(fd) = &self.wake_fd {
            fd.notify();
        }
    }

    fn notify_one(&self) {
        self.wake.notify_one();
        #[cfg(any(target_os = "linux", target_os = "android"))]
        self.notify_fd();
    }

    fn notify_all(&self) {
        self.wake.notify_all();
        #[cfg(any(target_os = "linux", target_os = "android"))]
        self.notify_fd();
    }
}

/// Marks a [`DeferredWaiter`] `stopped` on every thread exit path (normal stop, idle retirement,
/// or panic unwind) after dropping any queued jobs outside the lock.
struct WaiterExitGuard(Arc<WaiterShared>);

impl Drop for WaiterExitGuard {
    fn drop(&mut self) {
        let pending = {
            let mut st = self.0.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            st.stop_requested = true;
            st.in_flight.clear();
            std::mem::take(&mut st.jobs)
        };
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || drop(pending))).ok();
        let mut st = self.0.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        st.stopped = true;
        self.0.wake.notify_all();
    }
}

/// Single lazily-spawned background worker that waits on deferred [`ProducerFence`]s off the UI
/// thread. Zero threads are spawned until a frame actually defers.
///
/// Holds only [`Weak<Frame>`] references so superseded, cleared, or dropped frames release their
/// backing handles and fire `on_release` immediately without waiting for an unsignaled fence.
#[derive(Default)]
pub(crate) struct DeferredWaiter {
    shared: Option<Arc<WaiterShared>>,
    thread: Option<JoinHandle<()>>,
    worker_tid: Option<ThreadId>,
}

impl DeferredWaiter {
    /// Starts waiting on `frame` for `surface_key` unless that exact `Arc<Frame>` is already being
    /// watched. Replaces any earlier deferred wait for the same `surface_key`.
    pub(crate) fn watch(
        &mut self,
        surface_key: usize,
        surface: NativeSurface,
        frame: &Arc<Frame>,
        step: WaitStep,
    ) {
        self.watch_target(surface_key, surface, frame, WaitTarget::Step(step));
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(crate) fn watch_fd(
        &mut self,
        surface_key: usize,
        surface: NativeSurface,
        frame: &Arc<Frame>,
        fd: std::os::fd::OwnedFd,
    ) {
        self.watch_target(surface_key, surface, frame, WaitTarget::Fd(fd));
    }

    fn watch_target(
        &mut self,
        surface_key: usize,
        surface: NativeSurface,
        frame: &Arc<Frame>,
        target: WaitTarget,
    ) {
        let frame_ptr = Arc::as_ptr(frame).addr();
        if let Some(shared) = &self.shared {
            let need_respawn = {
                let mut st =
                    shared.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if st.stop_requested || st.stopped {
                    true
                } else {
                    st.exit_when_idle = false;
                    if st.in_flight.iter().any(|f| {
                        !f.cancelled && f.surface_key == surface_key && f.frame_ptr == frame_ptr
                    }) || st.jobs.iter().any(|j| {
                        j.surface_key == surface_key
                            && j.frame_ptr == frame_ptr
                            && j.frame.strong_count() > 0
                    }) {
                        return;
                    }
                    for f in &mut st.in_flight {
                        if f.surface_key == surface_key {
                            f.cancelled = true;
                        }
                    }
                    st.jobs.retain(|j| j.surface_key != surface_key);
                    st.jobs.push_back(WaitJob {
                        surface_key,
                        frame_ptr,
                        frame: Arc::downgrade(frame),
                        surface,
                        target,
                    });
                    shared.notify_one();
                    return;
                }
            };
            if need_respawn {
                self.stop();
            }
        }
        let shared = Arc::new(WaiterShared {
            state: Mutex::new(WaiterState {
                jobs: VecDeque::from([WaitJob {
                    surface_key,
                    frame_ptr,
                    frame: Arc::downgrade(frame),
                    surface,
                    target,
                }]),
                in_flight: Vec::new(),
                exit_when_idle: false,
                stop_requested: false,
                stopped: false,
            }),
            wake: Condvar::new(),
            #[cfg(any(target_os = "linux", target_os = "android"))]
            wake_fd: fd_wait::WakeFd::new(),
        });
        let worker_shared = shared.clone();
        match std::thread::Builder::new()
            .name("rune-fence-wait".into())
            .spawn(move || run_waiter(worker_shared))
        {
            Ok(handle) => {
                self.worker_tid = Some(handle.thread().id());
                self.shared = Some(shared);
                self.thread = Some(handle);
            }
            Err(_) => {
                let dropped = {
                    let mut st =
                        shared.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    std::mem::take(&mut st.jobs)
                };
                for job in dropped {
                    if let Some(frame) = job.frame.upgrade() {
                        job.surface.note_fence_ready(&frame);
                    }
                }
            }
        }
    }

    pub(crate) fn cancel(&mut self, surface_key: usize) {
        let Some(shared) = &self.shared else {
            return;
        };
        let mut notify = false;
        let removed = {
            let mut st = shared.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for f in &mut st.in_flight {
                if f.surface_key == surface_key && !f.cancelled {
                    f.cancelled = true;
                    notify = true;
                }
            }
            drain_matching(&mut st.jobs, |j| j.surface_key == surface_key)
        };
        if notify {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            shared.notify_fd();
        }
        drop(removed);
    }

    pub(crate) fn retain_surfaces(&mut self, mut keep: impl FnMut(usize) -> bool) {
        let Some(shared) = &self.shared else {
            return;
        };
        let mut notify = false;
        let removed = {
            let mut st = shared.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for f in &mut st.in_flight {
                if !f.cancelled && !keep(f.surface_key) {
                    f.cancelled = true;
                    notify = true;
                }
            }
            drain_matching(&mut st.jobs, |j| !keep(j.surface_key))
        };
        if notify {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            shared.notify_fd();
        }
        drop(removed);
    }

    pub(crate) fn clear(&mut self) {
        let Some(shared) = &self.shared else {
            return;
        };
        let mut notify = false;
        let removed = {
            let mut st = shared.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for f in &mut st.in_flight {
                if !f.cancelled {
                    f.cancelled = true;
                    notify = true;
                }
            }
            std::mem::take(&mut st.jobs)
        };
        if notify {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            shared.notify_fd();
        }
        drop(removed);
    }

    /// True when no deferred fence wait is queued or in flight (including when no waiter thread
    /// has been spawned).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn is_idle(&self) -> bool {
        let Some(shared) = &self.shared else {
            return true;
        };
        let st = shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.stopped
            || (st.in_flight.is_empty() && !st.jobs.iter().any(|j| j.frame.strong_count() > 0))
    }

    /// Stops and joins the waiter immediately if idle or already stopped (returning `true`), or
    /// marks an active waiter to exit once its queue drains and detaches its `JoinHandle` so the
    /// OS/glibc can reap the thread and stack once it exits (returning `false`).
    /// `Self::stop` still fences on `stopped` via `worker_tid`.
    pub(crate) fn retire_when_idle(&mut self) -> bool {
        let Some(shared) = &self.shared else {
            return true;
        };
        let (stop_now, notify) = {
            let mut st = shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if st.stopped {
                (true, false)
            } else if st.stop_requested {
                (false, false)
            } else if st.in_flight.is_empty() && !st.jobs.iter().any(|j| j.frame.strong_count() > 0)
            {
                (true, false)
            } else {
                st.exit_when_idle = true;
                (false, true)
            }
        };
        if notify {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            shared.notify_fd();
        }
        if stop_now {
            self.stop();
            true
        } else {
            drop(self.thread.take());
            false
        }
    }

    pub(crate) fn stop(&mut self) {
        let shared = self.shared.take();
        if let Some(shared) = &shared {
            let removed = {
                let mut st =
                    shared.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                st.stop_requested = true;
                for f in &mut st.in_flight {
                    f.cancelled = true;
                }
                std::mem::take(&mut st.jobs)
            };
            drop(removed);
            shared.notify_all();
        }
        let current = std::thread::current().id();
        let worker_tid = self.worker_tid.take();
        if let Some(handle) = self.thread.take() {
            if handle.thread().id() != current {
                drop(handle.join());
            }
        } else if let Some(shared) = shared
            && worker_tid.is_some_and(|id| id != current)
        {
            let mut st = shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            while !st.stopped {
                st = shared
                    .wake
                    .wait(st)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn is_spawned(&self) -> bool {
        self.shared.as_ref().is_some_and(|shared| {
            !shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .stopped
        })
    }

    #[cfg(test)]
    pub(crate) fn has_join_handle(&self) -> bool {
        self.thread.is_some()
    }
}

impl Drop for DeferredWaiter {
    fn drop(&mut self) {
        self.stop();
    }
}

fn drain_matching(jobs: &mut VecDeque<WaitJob>, mut remove: impl FnMut(&WaitJob) -> bool) -> Vec<WaitJob> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < jobs.len() {
        if remove(&jobs[i]) {
            if let Some(job) = jobs.remove(i) {
                out.push(job);
            }
        } else {
            i += 1;
        }
    }
    out
}

enum Popped {
    Step(WaitJob, u32),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    Fds(Vec<WaitJob>),
}

fn deliver_status(job: &WaitJob, status: PollStatus) {
    match status {
        PollStatus::Pending => {}
        PollStatus::Ready => {
            if let Some(frame) = job.frame.upgrade() {
                job.surface.note_fence_ready(&frame);
            }
        }
        PollStatus::Failed(msg) => {
            if let Some(frame) = job.frame.upgrade() {
                job.surface.note_fence_error(&frame, msg);
            }
        }
    }
}

fn run_waiter(shared: Arc<WaiterShared>) {
    let _exit = WaiterExitGuard(shared.clone());
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let (mut fds, mut statuses) = (Vec::new(), Vec::new());
    loop {
        let popped = {
            let mut st = shared.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            st.in_flight.clear();
            loop {
                st.jobs.retain(|j| j.frame.strong_count() > 0);
                if st.stop_requested {
                    return;
                }
                #[cfg(any(target_os = "linux", target_os = "android"))]
                if !st.jobs.is_empty() && st.jobs.iter().all(|j| matches!(j.target, WaitTarget::Fd(_))) {
                    let mut batch = Vec::with_capacity(st.jobs.len());
                    while let Some(job) = st.jobs.pop_front() {
                        st.in_flight.push(InFlight {
                            surface_key: job.surface_key,
                            frame_ptr: job.frame_ptr,
                            cancelled: false,
                        });
                        batch.push(job);
                    }
                    break Popped::Fds(batch);
                }
                let count = st.jobs.len();
                if let Some(job) = st.jobs.pop_front() {
                    st.in_flight.push(InFlight {
                        surface_key: job.surface_key,
                        frame_ptr: job.frame_ptr,
                        cancelled: false,
                    });
                    let slice_ms = if count == 1 { 8 } else { 2 };
                    break Popped::Step(job, slice_ms);
                }
                if st.exit_when_idle {
                    st.stop_requested = true;
                    return;
                }
                st = shared.wake.wait(st).unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };

        match popped {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            Popped::Fds(mut batch) => {
                use std::os::fd::AsRawFd;
                fds.clear();
                fds.extend(batch.iter().filter_map(|j| match &j.target {
                    WaitTarget::Fd(fd) => Some(fd.as_raw_fd()),
                    WaitTarget::Step(_) => None,
                }));
                let timeout_ms = if shared.wake_fd.is_some() { 1000 } else { 50 };
                fd_wait::poll_fds(shared.wake_fd.as_ref(), &fds, timeout_ms, &mut statuses);
                let mut notify = Vec::new();
                {
                    let mut st = shared.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    let in_flight = std::mem::take(&mut st.in_flight);
                    for ((job, inflight), status) in batch.drain(..).zip(in_flight).zip(statuses.drain(..)) {
                        if st.stop_requested || inflight.cancelled || job.frame.strong_count() == 0 {
                            continue;
                        }
                        if matches!(status, PollStatus::Pending) {
                            if !st.jobs.iter().any(|j| j.surface_key == job.surface_key) {
                                st.jobs.push_back(job);
                            }
                        } else {
                            notify.push((job, status));
                        }
                    }
                }
                for (job, status) in notify {
                    deliver_status(&job, status);
                }
            }
            Popped::Step(mut job, slice_ms) => {
                if job.frame.strong_count() == 0 {
                    continue;
                }
                let status = match &mut job.target {
                    WaitTarget::Step(step) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        step(slice_ms)
                    }))
                    .unwrap_or_else(|_| PollStatus::Failed("producer fence wait panicked".into())),
                    #[cfg(any(target_os = "linux", target_os = "android"))]
                    WaitTarget::Fd(fd) => {
                        use std::os::fd::AsRawFd;
                        super::poll_sync_fd(fd.as_raw_fd(), i32::try_from(slice_ms).unwrap_or(i32::MAX))
                    }
                };
                let cancelled = {
                    let mut st = shared.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    let in_flight_cancelled = st.in_flight.pop().is_none_or(|f| f.cancelled);
                    let cancelled = st.stop_requested || in_flight_cancelled;
                    if !cancelled
                        && matches!(status, PollStatus::Pending)
                        && job.frame.strong_count() > 0
                        && !st.jobs.iter().any(|j| j.surface_key == job.surface_key)
                    {
                        st.jobs.push_back(job);
                        continue;
                    }
                    cancelled
                };
                if !cancelled {
                    deliver_status(&job, status);
                }
            }
        }
    }
}
impl NativeSurface {
    pub(crate) fn note_fence_ready(&self, frame: &Arc<Frame>) {
        let wake = {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if !s.latest.as_ref().is_some_and(|l| Arc::ptr_eq(l, frame)) {
                return;
            }
            s.revision = super::super::next_revision();
            s.waker.clone()
        };
        if let Some(wake) = wake {
            wake();
        }
    }

    pub(crate) fn note_fence_error(&self, frame: &Arc<Frame>, error: String) {
        let wake = {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if !s.latest.as_ref().is_some_and(|l| Arc::ptr_eq(l, frame)) {
                return;
            }
            s.error = Some(error);
            s.revision = super::super::next_revision();
            s.waker.clone()
        };
        if let Some(wake) = wake {
            wake();
        }
    }
}
