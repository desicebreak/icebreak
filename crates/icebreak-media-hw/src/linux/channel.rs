//! DMA-BUF pictures from the stream worker to the window, over a Unix
//! socket that carries the buffers' file descriptors (SCM_RIGHTS). A buffer
//! crosses once, with its files; after that each picture is a short
//! message naming its buffer, and the window says when it has let go of
//! one, so the worker may decode into it again. No pixel crosses.
//!
//! The window makes the pair with [`pair`] and hands one end to the worker
//! with [`hand_to_child`]; the worker takes it with [`FrameSender::from_env`].

use std::{
    collections::{HashMap, HashSet},
    io::{IoSlice, IoSliceMut},
    mem::MaybeUninit,
    os::fd::{AsFd, BorrowedFd, FromRawFd, OwnedFd, RawFd},
    process::Command,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use rustix::net::{
    AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, SocketFlags, SocketType,
};
use serde::{Deserialize, Serialize};

use crate::frame::{Color, DmabufBuffer, DmabufFrame, DmabufPlane, Hold, Orientation};

/// The variable that names the worker's end of the socket, by its number.
pub const VARIABLE: &str = "ICEBREAK_GPU_FRAMES";
/// The most pictures the window may hold before the worker stops sending:
/// one shown, one waiting, one in flight. More means it isn't taking them.
pub const MOST_HELD: usize = 3;
/// How long the window may leave a picture untaken before the worker counts
/// the stream as unseen, as the shared frames file does.
const UNSEEN_AFTER: Duration = Duration::from_millis(250);
/// The most planes a buffer has, and so file descriptors in a message.
const MOST_PLANES: usize = 4;
const MESSAGE: usize = 512;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ToWindow {
    /// A buffer, its planes' files attached in order.
    Buffer {
        id: u64,
        fourcc: u32,
        width: u32,
        height: u32,
        color: Color,
        /// Each plane's offset, stride and modifier.
        planes: Vec<(u32, u32, u64)>,
    },
    /// A finished picture in buffer `buffer`.
    Frame {
        buffer: u64,
        frame: u64,
        orientation: Orientation,
    },
    /// The buffer is gone; pictures no longer come in it.
    Forget { id: u64 },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ToWorker {
    Released { frame: u64 },
}

/// A connected pair: the window's receiver, and the end the worker gets.
pub fn pair() -> Result<(FrameReceiver, OwnedFd)> {
    let (window, worker) = rustix::net::socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .context("could not make the GPU frames socket")?;
    Ok((FrameReceiver::new(window), worker))
}

/// Lets the worker `command` starts inherit `fd` and find it by
/// [`VARIABLE`]. The descriptor stays close-on-exec in this process, so no
/// other program started meanwhile inherits it.
pub fn hand_to_child(command: &mut Command, fd: OwnedFd) {
    use std::os::{fd::AsRawFd, unix::process::CommandExt};

    command.env(VARIABLE, fd.as_raw_fd().to_string());
    // SAFETY: the closure runs in the child between fork and exec, and only
    // clears a descriptor flag with one system call, which is
    // async-signal-safe. `fd` lives as long as the command, so the number
    // names the socket when it runs.
    unsafe {
        command.pre_exec(move || {
            rustix::io::fcntl_setfd(&fd, rustix::io::FdFlags::empty())?;
            Ok(())
        });
    }
}

fn send(socket: BorrowedFd<'_>, message: &impl Serialize, fds: &[BorrowedFd<'_>]) -> Result<()> {
    let bytes = serde_json::to_vec(message)?;
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MOST_PLANES))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !fds.is_empty() && !control.push(SendAncillaryMessage::ScmRights(fds)) {
        bail!("too many planes to send");
    }
    rustix::net::sendmsg(
        socket,
        &[IoSlice::new(&bytes)],
        &mut control,
        SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
    )?;
    Ok(())
}

/// The next message, with any descriptors it carried; None when nothing
/// waits.
fn receive<T: for<'de> Deserialize<'de>>(
    socket: BorrowedFd<'_>,
) -> Result<Option<(T, Vec<OwnedFd>)>> {
    let mut bytes = [0u8; MESSAGE];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MOST_PLANES))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let received = match rustix::net::recvmsg(
        socket,
        &mut [IoSliceMut::new(&mut bytes)],
        &mut control,
        RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC,
    ) {
        Ok(received) => received,
        Err(rustix::io::Errno::AGAIN) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut fds = vec![];
    for message in control.drain() {
        if let RecvAncillaryMessage::ScmRights(received) = message {
            fds.extend(received);
        }
    }
    if received.bytes == 0 {
        bail!("the other end closed");
    }
    Ok(Some((
        serde_json::from_slice(&bytes[..received.bytes])?,
        fds,
    )))
}

/// The worker's side: sends pictures, and hears which the window let go.
pub struct FrameSender {
    socket: OwnedFd,
    /// The buffers the window has.
    sent: HashSet<u64>,
    /// Pictures the window holds, with what keeps each buffer and since when.
    held: HashMap<u64, (Hold, Instant)>,
    next: u64,
}

impl FrameSender {
    pub fn new(socket: OwnedFd) -> Self {
        Self {
            socket,
            sent: HashSet::new(),
            held: HashMap::new(),
            next: 0,
        }
    }

    /// The end the window handed this worker, if it did.
    pub fn from_env() -> Option<Self> {
        let raw: RawFd = std::env::var(VARIABLE).ok()?.parse().ok()?;
        // SAFETY: the window passed this descriptor to this process alone
        // (`hand_to_child`), and nothing else here takes it.
        let socket = unsafe { OwnedFd::from_raw_fd(raw) };
        // A worker of its own keeps it from the programs it starts.
        let _ = rustix::io::fcntl_setfd(&socket, rustix::io::FdFlags::CLOEXEC);
        Some(Self::new(socket))
    }

    /// Hears which pictures the window let go, giving their buffers back.
    pub fn poll(&mut self) -> Result<()> {
        while let Some((ToWorker::Released { frame }, _)) = receive(self.socket.as_fd())? {
            self.held.remove(&frame);
        }
        Ok(())
    }

    /// Sends `frame`, and its buffer first if the window hasn't it. False,
    /// dropping the frame, while the window holds [`MOST_HELD`] it hasn't
    /// let go: it isn't taking them.
    pub fn send(&mut self, frame: DmabufFrame) -> Result<bool> {
        self.poll()?;
        if self.held.len() >= MOST_HELD {
            return Ok(false);
        }
        let buffer = &frame.buffer;
        if !self.sent.contains(&buffer.id) {
            let fds: Vec<_> = buffer.planes.iter().map(|plane| plane.fd.as_fd()).collect();
            let message = ToWindow::Buffer {
                id: buffer.id,
                fourcc: buffer.fourcc,
                width: buffer.width,
                height: buffer.height,
                color: buffer.color,
                planes: buffer
                    .planes
                    .iter()
                    .map(|plane| (plane.offset, plane.stride, plane.modifier))
                    .collect(),
            };
            send(self.socket.as_fd(), &message, &fds)?;
            self.sent.insert(buffer.id);
        }
        self.next += 1;
        let message = ToWindow::Frame {
            buffer: buffer.id,
            frame: self.next,
            orientation: frame.orientation,
        };
        send(self.socket.as_fd(), &message, &[])?;
        self.held.insert(self.next, (frame.hold, Instant::now()));
        Ok(true)
    }

    /// Says buffer `id` is gone, if the window had it.
    pub fn forget(&mut self, id: u64) -> Result<()> {
        if self.sent.remove(&id) {
            send(self.socket.as_fd(), &ToWindow::Forget { id }, &[])?;
        }
        Ok(())
    }

    /// Whether the window has left a picture untaken for a while: nothing
    /// shows the stream, so decoding may rest until it takes one again. It
    /// hears which pictures the window let go first: a stream that sends
    /// none while it rests would never learn the window took them.
    pub fn unseen(&mut self) -> bool {
        // A closed socket shows at the next send.
        let _ = self.poll();
        self.held.len() >= MOST_HELD
            && self
                .held
                .values()
                .all(|(_, since)| since.elapsed() >= UNSEEN_AFTER)
    }

    /// How many pictures the window holds.
    pub fn held(&self) -> usize {
        self.held.len()
    }
}

/// The window's side: the newest picture, in buffers it imports once.
pub struct FrameReceiver {
    socket: Arc<OwnedFd>,
    buffers: Mutex<HashMap<u64, Arc<DmabufBuffer>>>,
}

impl std::fmt::Debug for FrameReceiver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FrameReceiver")
            .finish_non_exhaustive()
    }
}

impl FrameReceiver {
    fn new(socket: OwnedFd) -> Self {
        Self {
            socket: Arc::new(socket),
            buffers: Mutex::new(HashMap::new()),
        }
    }

    /// The newest picture since the last call, if one came; older ones are
    /// let go unshown. Errors when the worker has gone.
    pub fn take(&self) -> Result<Option<DmabufFrame>> {
        let mut buffers = self.buffers.lock().unwrap_or_else(PoisonError::into_inner);
        let mut newest = None;
        while let Some((message, fds)) = receive::<ToWindow>(self.socket.as_fd())? {
            match message {
                ToWindow::Buffer {
                    id,
                    fourcc,
                    width,
                    height,
                    color,
                    planes,
                } => {
                    if fds.len() != planes.len() {
                        bail!(
                            "a GPU buffer came with {} files for {} planes",
                            fds.len(),
                            planes.len()
                        );
                    }
                    let planes = fds
                        .into_iter()
                        .zip(planes)
                        .map(|(fd, (offset, stride, modifier))| DmabufPlane {
                            fd,
                            offset,
                            stride,
                            modifier,
                        })
                        .collect();
                    let buffer = DmabufBuffer {
                        id,
                        fourcc,
                        width,
                        height,
                        color,
                        planes,
                    };
                    buffers.insert(id, Arc::new(buffer));
                }
                ToWindow::Frame {
                    buffer,
                    frame,
                    orientation,
                } => {
                    let Some(buffer) = buffers.get(&buffer).cloned() else {
                        bail!("a picture came in a GPU buffer never sent");
                    };
                    let socket = self.socket.clone();
                    // Dropping the one before lets it go.
                    newest = Some(DmabufFrame {
                        buffer,
                        orientation,
                        hold: Hold::new(move || {
                            let _ = send(socket.as_fd(), &ToWorker::Released { frame }, &[]);
                        }),
                    });
                }
                ToWindow::Forget { id } => {
                    buffers.remove(&id);
                }
            }
        }
        Ok(newest)
    }
}

#[cfg(test)]
#[path = "channel_tests.rs"]
mod tests;
