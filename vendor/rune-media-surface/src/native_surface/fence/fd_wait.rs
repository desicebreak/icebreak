//! Linux/Android `eventfd` wake handle and multi-fd `poll(2)` helper for [`super::DeferredWaiter`].

#![allow(unsafe_code, reason = "Linux/Android eventfd and poll(2) FFI")]

use super::PollStatus;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

/// Non-blocking `eventfd` used to interrupt a blocked multi-fd `poll(2)` immediately when jobs
/// are added, cancelled, retained out, cleared, retired, or stopped.
pub(super) struct WakeFd(OwnedFd);

impl WakeFd {
    pub(super) fn new() -> Option<Self> {
        // SAFETY: `eventfd` with valid flags returns a new owned fd on success or `-1` on error.
        let fd = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        // SAFETY: `eventfd` succeeded and transferred unique ownership of `fd`.
        Some(Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    pub(super) fn as_raw_fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }

    pub(super) fn notify(&self) {
        let val: u64 = 1;
        // SAFETY: `self.0` is a live owned `eventfd`; `val` is a valid 8-byte stack buffer.
        let _ = unsafe { libc::write(self.0.as_raw_fd(), (&raw const val).cast(), size_of::<u64>()) };
    }

    pub(super) fn drain(&self) {
        let mut buf = [0u8; 8];
        loop {
            // SAFETY: `self.0` is a live non-blocking `eventfd`; `buf` is a valid 8-byte buffer.
            let rc = unsafe { libc::read(self.0.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if rc <= 0 {
                break;
            }
        }
    }
}

/// Polls `wake` (if present) together with every fence fd in `fds` simultaneously.
///
/// Writes one `PollStatus` per fd into `out` in matching order. When `wake` becomes readable it is
/// drained and unsignaled fences remain `PollStatus::Pending`.
pub(super) fn poll_fds(
    wake: Option<&WakeFd>,
    fds: &[RawFd],
    timeout_ms: i32,
    out: &mut Vec<PollStatus>,
) {
    out.clear();
    out.resize(fds.len(), PollStatus::Pending);
    if fds.is_empty() {
        return;
    }
    let wake_offset = usize::from(wake.is_some());
    let mut pfds = Vec::with_capacity(wake_offset + fds.len());
    if let Some(w) = wake {
        pfds.push(libc::pollfd { fd: w.as_raw_fd(), events: libc::POLLIN, revents: 0 });
    }
    let mut has_valid = false;
    for (idx, &fd) in fds.iter().enumerate() {
        if fd < 0 {
            out[idx] = PollStatus::Failed("invalid sync_file fence descriptor".into());
            pfds.push(libc::pollfd { fd: -1, events: 0, revents: 0 });
        } else {
            has_valid = true;
            pfds.push(libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
        }
    }
    if !has_valid {
        return;
    }
    let rc = loop {
        // SAFETY: `pfds` holds valid `pollfd` entries referencing live fds owned by the caller
        // or `wake` for the duration of this `poll` call.
        let rc = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, timeout_ms) };
        if rc < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        break rc;
    };
    if rc < 0 {
        let err = std::io::Error::last_os_error();
        let msg = format!("poll sync_file fence: {err}");
        for (idx, status) in out.iter_mut().enumerate() {
            if fds[idx] >= 0 {
                *status = PollStatus::Failed(msg.clone());
            }
        }
        return;
    }
    if let Some(w) = wake
        && pfds[0].revents != 0
    {
        w.drain();
    }
    if rc == 0 {
        return;
    }
    for (idx, pfd) in pfds[wake_offset..].iter().enumerate() {
        if fds[idx] < 0 || pfd.revents == 0 {
            continue;
        }
        out[idx] = if pfd.revents & libc::POLLNVAL != 0 {
            PollStatus::Failed("invalid sync_file fence descriptor".into())
        } else if pfd.revents & libc::POLLERR != 0 {
            PollStatus::Failed("producer sync_file fence signaled with error".into())
        } else if pfd.revents & (libc::POLLIN | libc::POLLHUP) != 0 {
            PollStatus::Ready
        } else {
            PollStatus::Pending
        };
    }
}
