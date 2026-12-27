//! DMA-BUF pictures from the stream worker to the window, over a Unix
//! socket that carries the buffers' file descriptors (SCM_RIGHTS). A buffer
//! crosses once, with its files; after that each picture is a short
//! message naming its buffer, and the window says when it has let go of
//! one, so the worker may decode into it again. No pixel crosses.
//!
//! The window makes the pair with [`pair`] and hands one end to the worker
//! with [`hand_to_child`]; the worker takes it with [`FrameSender::from_env`].
//!
//! One socket can carry several streams, such as the cameras of a call:
//! each picture names its stream, and the window takes a stream's newest
//! through [`FrameReceiver::stream`].

use std::{
    collections::{HashMap, HashSet},
    io::{IoSlice, IoSliceMut},
    mem::MaybeUninit,
    os::fd::{AsFd, BorrowedFd, FromRawFd, OwnedFd, RawFd},
    process::Command,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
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
/// The most pictures of one stream the window may hold before the worker
/// stops sending it: one shown, one waiting, one in flight. More means it
/// isn't taking them.
pub const MOST_HELD: usize = 3;
/// How long the window may leave a picture untaken before the worker counts
/// the stream as unseen, as the shared frames file does.
const UNSEEN_AFTER: Duration = Duration::from_millis(250);
/// The most planes a buffer has, and so file descriptors in a message.
const MOST_PLANES: usize = 4;
const MESSAGE: usize = 512;

/// Binary tags on the private SEQPACKET socket between worker and window.
const TAG_FRAME: u8 = 1;
const TAG_FORGET: u8 = 2;
const TAG_BUFFER: u8 = 3;
const TAG_RELEASED: u8 = 1;
const TAG_HIDDEN: u8 = 2;

const FRAME_LEN: usize = 35;
const FORGET_LEN: usize = 9;
const RELEASED_LEN: usize = 9;
const HIDDEN_LEN: usize = 2;

#[derive(Debug, Serialize, Deserialize)]
struct BufferWire {
    id: u64,
    fourcc: u32,
    width: u32,
    height: u32,
    color: Color,
    /// Each plane's offset, stride and modifier.
    planes: Vec<(u32, u32, u64)>,
}

#[derive(Debug)]
enum ToWindow {
    /// A buffer, its planes' files attached in order.
    Buffer(BufferWire),
    /// A finished picture of `stream` in buffer `buffer`.
    Frame {
        stream: u64,
        buffer: u64,
        frame: u64,
        orientation: Orientation,
        /// When a video file's picture shows, in milliseconds.
        time_ms: Option<u64>,
    },
    /// The buffer is gone; pictures no longer come in it.
    Forget { id: u64 },
}

#[derive(Debug)]
enum ToWorker {
    Released {
        frame: u64,
    },
    /// Whether nothing on screen shows the pictures.
    Hidden {
        hidden: bool,
    },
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

fn send_bytes(socket: BorrowedFd<'_>, bytes: &[u8], fds: &[BorrowedFd<'_>]) -> Result<()> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MOST_PLANES))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !fds.is_empty() && !control.push(SendAncillaryMessage::ScmRights(fds)) {
        bail!("too many planes to send");
    }
    rustix::net::sendmsg(
        socket,
        &[IoSlice::new(bytes)],
        &mut control,
        SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
    )?;
    Ok(())
}

fn send_frame(
    socket: BorrowedFd<'_>,
    stream: u64,
    buffer: u64,
    frame: u64,
    orientation: Orientation,
    time_ms: Option<u64>,
) -> Result<()> {
    let mut bytes = [0u8; FRAME_LEN];
    bytes[0] = TAG_FRAME;
    bytes[1..9].copy_from_slice(&stream.to_le_bytes());
    bytes[9..17].copy_from_slice(&buffer.to_le_bytes());
    bytes[17..25].copy_from_slice(&frame.to_le_bytes());
    bytes[25] = orientation.turns;
    bytes[26] = u8::from(orientation.flip) | (u8::from(time_ms.is_some()) << 1);
    bytes[27..35].copy_from_slice(&time_ms.unwrap_or(0).to_le_bytes());
    send_bytes(socket, &bytes, &[])
}

fn send_forget(socket: BorrowedFd<'_>, id: u64) -> Result<()> {
    let mut bytes = [0u8; FORGET_LEN];
    bytes[0] = TAG_FORGET;
    bytes[1..9].copy_from_slice(&id.to_le_bytes());
    send_bytes(socket, &bytes, &[])
}

fn send_buffer(socket: BorrowedFd<'_>, wire: &BufferWire, fds: &[BorrowedFd<'_>]) -> Result<()> {
    let mut bytes = Vec::with_capacity(192);
    bytes.push(TAG_BUFFER);
    serde_json::to_writer(&mut bytes, wire)?;
    send_bytes(socket, &bytes, fds)
}

fn send_released(socket: BorrowedFd<'_>, frame: u64) -> Result<()> {
    let mut bytes = [0u8; RELEASED_LEN];
    bytes[0] = TAG_RELEASED;
    bytes[1..9].copy_from_slice(&frame.to_le_bytes());
    send_bytes(socket, &bytes, &[])
}

fn send_hidden(socket: BorrowedFd<'_>, hidden: bool) -> Result<()> {
    send_bytes(socket, &[TAG_HIDDEN, u8::from(hidden)], &[])
}

fn read_u64(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes.try_into().expect("8-byte slice"))
}

/// The next message from the window; `None` when nothing waits.
fn receive_to_worker(socket: BorrowedFd<'_>) -> Result<Option<ToWorker>> {
    let mut bytes = [0u8; 64];
    let mut control = RecvAncillaryBuffer::new(&mut []);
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
    if received.bytes == 0 {
        bail!("the other end closed");
    }
    let msg = &bytes[..received.bytes];
    match msg[0] {
        TAG_RELEASED if msg.len() == RELEASED_LEN => Ok(Some(ToWorker::Released {
            frame: read_u64(&msg[1..9]),
        })),
        TAG_HIDDEN if msg.len() == HIDDEN_LEN => Ok(Some(ToWorker::Hidden {
            hidden: msg[1] != 0,
        })),
        other => bail!(
            "invalid worker control message tag {other} ({} bytes)",
            msg.len()
        ),
    }
}

/// The next message from the worker, with any descriptors it carried; `None`
/// when nothing waits.
fn receive_to_window(socket: BorrowedFd<'_>) -> Result<Option<(ToWindow, Vec<OwnedFd>)>> {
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
    let msg = &bytes[..received.bytes];
    let parsed = match msg[0] {
        TAG_FRAME if msg.len() == FRAME_LEN => ToWindow::Frame {
            stream: read_u64(&msg[1..9]),
            buffer: read_u64(&msg[9..17]),
            frame: read_u64(&msg[17..25]),
            orientation: Orientation {
                turns: msg[25],
                flip: msg[26] & 1 != 0,
            },
            time_ms: (msg[26] & 2 != 0).then(|| read_u64(&msg[27..35])),
        },
        TAG_FORGET if msg.len() == FORGET_LEN => ToWindow::Forget {
            id: read_u64(&msg[1..9]),
        },
        TAG_BUFFER => ToWindow::Buffer(serde_json::from_slice(&msg[1..])?),
        other => bail!(
            "invalid GPU frame message tag {other} ({} bytes)",
            msg.len()
        ),
    };
    Ok(Some((parsed, fds)))
}

/// The worker's side: sends pictures, and hears which the window let go.
pub struct FrameSender {
    socket: OwnedFd,
    /// The buffers the window has.
    sent: HashSet<u64>,
    /// Pictures the window holds, with their stream, what keeps each buffer
    /// and since when.
    held: HashMap<u64, (u64, Hold, Instant)>,
    next: u64,
    /// The window's last word on whether anything shows the pictures.
    hidden: bool,
}

impl FrameSender {
    pub fn new(socket: OwnedFd) -> Self {
        Self {
            socket,
            sent: HashSet::new(),
            held: HashMap::new(),
            next: 0,
            hidden: false,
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

    /// Hears which pictures the window let go, giving their buffers back,
    /// and whether anything shows them.
    pub fn poll(&mut self) -> Result<()> {
        while let Some(message) = receive_to_worker(self.socket.as_fd())? {
            match message {
                ToWorker::Released { frame } => {
                    self.held.remove(&frame);
                }
                ToWorker::Hidden { hidden } => self.hidden = hidden,
            }
        }
        Ok(())
    }

    /// Whether the window last said nothing shows the pictures.
    pub fn hidden(&mut self) -> bool {
        // A closed socket shows at the next send.
        let _ = self.poll();
        self.hidden
    }

    /// Sends `frame` of the socket's one stream, as [`Self::send_in`].
    pub fn send(&mut self, frame: DmabufFrame) -> Result<bool> {
        self.send_in(0, frame)
    }

    /// Sends `frame` of `stream`, and its buffer first if the window hasn't
    /// it. False, dropping the frame, while the window holds [`MOST_HELD`]
    /// of the stream's it hasn't let go: it isn't taking them.
    pub fn send_in(&mut self, stream: u64, frame: DmabufFrame) -> Result<bool> {
        self.send_at(stream, frame, None)
    }

    /// Sends a video file's `frame`, which shows at `time_ms`, as
    /// [`Self::send`].
    pub fn send_timed(&mut self, frame: DmabufFrame, time_ms: u64) -> Result<bool> {
        self.send_at(0, frame, Some(time_ms))
    }

    fn send_at(&mut self, stream: u64, frame: DmabufFrame, time_ms: Option<u64>) -> Result<bool> {
        self.poll()?;
        if self.held_in(stream) >= MOST_HELD {
            return Ok(false);
        }
        let buffer = &frame.buffer;
        if !self.sent.contains(&buffer.id) {
            let fds: Vec<_> = buffer.planes.iter().map(|plane| plane.fd.as_fd()).collect();
            let message = BufferWire {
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
            send_buffer(self.socket.as_fd(), &message, &fds)?;
            self.sent.insert(buffer.id);
        }
        self.next += 1;
        send_frame(
            self.socket.as_fd(),
            stream,
            buffer.id,
            self.next,
            frame.orientation,
            time_ms,
        )?;
        self.held
            .insert(self.next, (stream, frame.hold, Instant::now()));
        Ok(true)
    }

    /// Says buffer `id` is gone, if the window had it.
    pub fn forget(&mut self, id: u64) -> Result<()> {
        if self.sent.remove(&id) {
            send_forget(self.socket.as_fd(), id)?;
        }
        Ok(())
    }

    /// [`Self::unseen_in`] of the socket's one stream.
    pub fn unseen(&mut self) -> bool {
        self.unseen_in(0)
    }

    /// Whether the window has left `stream`'s pictures untaken for a while:
    /// nothing shows the stream, so decoding may rest until it takes one
    /// again. It hears which pictures the window let go first: a stream that
    /// sends none while it rests would never learn the window took them.
    pub fn unseen_in(&mut self, stream: u64) -> bool {
        // A closed socket shows at the next send.
        let _ = self.poll();
        self.held_in(stream) >= MOST_HELD
            && self
                .held
                .values()
                .filter(|(of, ..)| *of == stream)
                .all(|(.., since)| since.elapsed() >= UNSEEN_AFTER)
    }

    /// How many of `stream`'s pictures the window holds.
    pub fn held_in(&self, stream: u64) -> usize {
        self.held.values().filter(|(of, ..)| *of == stream).count()
    }

    /// How many pictures the window holds, once it's heard which it let go:
    /// a worker that waits for room sends nothing that would hear it.
    pub fn held(&mut self) -> usize {
        // A closed socket shows at the next send.
        let _ = self.poll();
        self.held.len()
    }
}

/// The window's side of one stream on the socket: its newest picture, in
/// buffers the window imports once.
pub struct FrameReceiver {
    socket: Arc<OwnedFd>,
    received: Arc<Mutex<Received>>,
    stream: u64,
    /// What the worker was last told of whether the pictures show.
    hidden: AtomicBool,
}

/// What came over the socket, for every stream on it.
#[derive(Default)]
struct Received {
    buffers: HashMap<u64, Arc<DmabufBuffer>>,
    /// Each stream's newest picture not yet taken, and its time.
    waiting: HashMap<u64, (DmabufFrame, Option<u64>)>,
}

impl std::fmt::Debug for FrameReceiver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FrameReceiver")
            .field("stream", &self.stream)
            .finish_non_exhaustive()
    }
}

impl Drop for FrameReceiver {
    /// Lets go of a picture nothing will take now.
    fn drop(&mut self) {
        let waiting = self.lock().waiting.remove(&self.stream);
        drop(waiting);
    }
}

impl FrameReceiver {
    fn new(socket: OwnedFd) -> Self {
        Self {
            socket: Arc::new(socket),
            received: Arc::default(),
            stream: 0,
            hidden: AtomicBool::new(false),
        }
    }

    /// The receiver of `stream`'s pictures on the same socket. This one is
    /// of stream 0, which [`FrameSender::send`] sends.
    pub fn stream(&self, stream: u64) -> Self {
        Self {
            socket: self.socket.clone(),
            received: self.received.clone(),
            stream,
            hidden: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Received> {
        self.received.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells the worker whether anything shows the pictures, when that has
    /// changed.
    pub fn set_hidden(&self, hidden: bool) {
        if self.hidden.load(Ordering::Relaxed) == hidden {
            return;
        }
        // A full socket or a gone worker keeps the old word; the next call
        // tries again.
        if send_hidden(self.socket.as_fd(), hidden).is_ok() {
            self.hidden.store(hidden, Ordering::Relaxed);
        }
    }

    /// The newest picture since the last call, if one came; older ones are
    /// let go unshown. Errors when the worker has gone.
    pub fn take(&self) -> Result<Option<DmabufFrame>> {
        Ok(self.take_timed()?.map(|(frame, _)| frame))
    }

    /// As [`Self::take`], with when the picture shows in a video file.
    pub fn take_timed(&self) -> Result<Option<(DmabufFrame, Option<u64>)>> {
        let mut received = self.lock();
        while let Some((message, fds)) = receive_to_window(self.socket.as_fd())? {
            match message {
                ToWindow::Buffer(BufferWire {
                    id,
                    fourcc,
                    width,
                    height,
                    color,
                    planes,
                }) => {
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
                    received.buffers.insert(id, Arc::new(buffer));
                }
                ToWindow::Frame {
                    stream,
                    buffer,
                    frame,
                    orientation,
                    time_ms,
                } => {
                    let Some(buffer) = received.buffers.get(&buffer).cloned() else {
                        bail!("a picture came in a GPU buffer never sent");
                    };
                    let socket = self.socket.clone();
                    let picture = DmabufFrame {
                        buffer,
                        orientation,
                        hold: Hold::new(move || {
                            let _ = send_released(socket.as_fd(), frame);
                        }),
                    };
                    // Dropping the one before lets it go.
                    received.waiting.insert(stream, (picture, time_ms));
                }
                ToWindow::Forget { id } => {
                    received.buffers.remove(&id);
                }
            }
        }
        Ok(received.waiting.remove(&self.stream))
    }
}

#[cfg(test)]
#[path = "channel_tests.rs"]
mod tests;
