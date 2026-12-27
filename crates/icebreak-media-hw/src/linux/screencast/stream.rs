//! A PipeWire stream that takes a screen's or a camera's pictures, on a
//! thread of its own running PipeWire's loop. Each picture stays with the
//! capture until whoever encodes it lets go; only the newest waits, and one
//! it replaces goes back to the compositor unread.

use std::{
    cell::RefCell,
    collections::HashMap,
    os::fd::{BorrowedFd, OwnedFd},
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, anyhow};
use pipewire::{
    self as pw,
    context::ContextRc,
    main_loop::MainLoopRc,
    properties::properties,
    spa::{param::ParamType, sys as spa_sys, utils::Direction},
    stream::{StreamFlags, StreamRc, StreamState},
};

use super::{
    colour,
    output::{Output, Source},
    pod::{self, Chosen, Format, Offer, SHOWN},
    portal::Picked,
    wayland,
};
use crate::frame::{Color, DmabufBuffer, DmabufFrame, DmabufPlane, Hold, Orientation};

/// A captured picture.
#[derive(Debug)]
pub enum Picture {
    /// In GPU memory, as the compositor drew it.
    Dmabuf(DmabufFrame),
    /// In shared memory, from a compositor that has no DMA-BUF to give.
    Memory(MemoryFrame),
}

/// A picture in shared memory, mapped while it's held.
#[derive(Debug)]
pub struct MemoryFrame {
    pub fourcc: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    data: *const u8,
    len: usize,
    pub hold: Hold,
}

// SAFETY: the mapping stays until the hold gives the buffer back, and is
// only read.
unsafe impl Send for MemoryFrame {}

impl MemoryFrame {
    /// A picture in `bytes`, from another capture than PipeWire's: an X11
    /// server's, or the test pattern. It holds them until it drops.
    ///
    /// # Safety
    ///
    /// `bytes.as_ref()` gives the same memory for as long as `bytes` lives,
    /// and nothing writes it while the frame holds it.
    pub unsafe fn kept<B: AsRef<[u8]> + Send + Sync + 'static>(
        fourcc: u32,
        (width, height): (u32, u32),
        stride: u32,
        bytes: Arc<B>,
    ) -> Self {
        let slice = (*bytes).as_ref();
        let (data, len) = (slice.as_ptr(), slice.len());
        Self {
            fourcc,
            width,
            height,
            stride,
            data,
            len,
            hold: Hold::new(move || drop(bytes)),
        }
    }

    pub fn bytes(&self) -> &[u8] {
        // SAFETY: PipeWire mapped `len` bytes there, or `kept`'s bytes lie
        // there, kept until the hold drops.
        unsafe { std::slice::from_raw_parts(self.data, self.len) }
    }
}

#[derive(Default)]
struct Latest {
    picture: Option<Picture>,
    size: Option<(u32, u32)>,
    ended: Option<String>,
    /// The DMA-BUFs the compositor took back, by id, for whoever imported
    /// them to forget.
    removed: Vec<u64>,
    /// How many buffers the compositor has given.
    pool: usize,
}

#[derive(Default)]
struct Shared {
    latest: Mutex<Latest>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Latest> {
        self.latest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn end(&self, why: String) {
        self.lock().ended.get_or_insert(why);
        self.changed.notify_all();
    }
}

enum Control {
    /// A held buffer, by its address and the id it was added with, goes
    /// back to the compositor.
    Requeue(usize, u64),
    Quit,
}

/// A running capture of one PipeWire node.
pub struct Stream {
    shared: Arc<Shared>,
    control: pw::channel::Sender<Control>,
    thread: Option<JoinHandle<()>>,
}

impl Stream {
    /// Captures `node`, on the PipeWire remote `remote` opens (the portal's)
    /// or the user's own, in the formats `offer` lists. Nothing says what
    /// the node shows, so only what its producer says of its colours counts.
    pub fn connect(remote: Option<OwnedFd>, node: u32, offer: Offer) -> Result<Self> {
        let target = Target {
            remote,
            node,
            source: None,
            outputs: wayland::outputs,
        };
        Self::start(target, offer)
    }

    /// Captures what the portal's dialog `picked`, whose output says what a
    /// picture that says nothing of its colours holds.
    pub fn picked(picked: Picked, offer: Offer) -> Result<Self> {
        let target = Target {
            remote: Some(picked.remote),
            node: picked.node,
            source: Some(picked.source),
            outputs: wayland::outputs,
        };
        Self::start(target, offer)
    }

    /// As [`Self::picked`], of the user's own PipeWire, with a made-up
    /// compositor to ask.
    #[cfg(all(test, feature = "vulkan", feature = "vaapi"))]
    pub(super) fn seeing(
        node: u32,
        offer: Offer,
        source: Source,
        outputs: Outputs,
    ) -> Result<Self> {
        let target = Target {
            remote: None,
            node,
            source: Some(source),
            outputs,
        };
        Self::start(target, offer)
    }

    fn start(target: Target, offer: Offer) -> Result<Self> {
        super::load()?;
        let shared = Arc::new(Shared::default());
        let (control, receiver) = pw::channel::channel();
        let (started, start) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("screencast".to_owned())
            .spawn({
                let (shared, control) = (shared.clone(), control.clone());
                move || {
                    if let Err(error) = run(target, &offer, &shared, control, receiver, &started) {
                        let _ = started.send(Err(anyhow!("{error:#}")));
                        shared.end(format!("{error:#}"));
                    }
                }
            })?;
        let stream = Self {
            shared,
            control,
            thread: Some(thread),
        };
        start
            .recv()
            .map_err(|_| anyhow!("the capture thread stopped"))??;
        Ok(stream)
    }

    /// The newest picture, waiting up to `timeout` for one.
    pub fn take(&self, timeout: Duration) -> Option<Picture> {
        let deadline = Instant::now() + timeout;
        let mut latest = self.shared.lock();
        loop {
            if let Some(picture) = latest.picture.take() {
                return Some(picture);
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            if latest.ended.is_some() {
                return None;
            }
            latest = self
                .shared
                .changed
                .wait_timeout(latest, left)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
    }

    /// The size the compositor sends, once it has said.
    pub fn size(&self) -> Option<(u32, u32)> {
        self.shared.lock().size
    }

    /// How many buffers the compositor draws its pictures into. It has no
    /// next one to give while all of them are held.
    pub fn pool(&self) -> usize {
        self.shared.lock().pool
    }

    /// Whether the compositor draws into enough buffers for the window to
    /// hold [`SHOWN`] of them while the encoder has one.
    pub fn lends(&self) -> bool {
        self.pool() >= SHOWN + 2
    }

    /// The ids of the DMA-BUFs the compositor took back since this was
    /// last asked.
    pub fn take_removed(&self) -> Vec<u64> {
        std::mem::take(&mut self.shared.lock().removed)
    }

    /// Why the capture stopped, once it has.
    pub fn ended(&self) -> Option<String> {
        self.shared.lock().ended.clone()
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The next id a captured buffer gets.
static NEXT_BUFFER: AtomicU64 = AtomicU64::new(1);

/// The buffers the compositor gave, by address: the id each was added with
/// and, once seen, the DMA-BUF it is.
#[derive(Default)]
struct Buffers {
    added: HashMap<usize, (u64, Option<Arc<DmabufBuffer>>)>,
}

/// The PipeWire node a capture takes, what the portal said it shows, and
/// how the compositor's outputs are asked for.
struct Target {
    remote: Option<OwnedFd>,
    node: u32,
    source: Option<Source>,
    outputs: Outputs,
}

type Outputs = fn() -> Result<Vec<Output>>;

struct State {
    offer: Offer,
    source: Option<Source>,
    outputs: Outputs,
    format: Option<Format>,
    /// The colours of `format`'s pictures.
    color: Color,
    buffers: Rc<RefCell<Buffers>>,
    shared: Arc<Shared>,
    control: pw::channel::Sender<Control>,
}

fn run(
    Target {
        remote,
        node,
        source,
        outputs,
    }: Target,
    offer: &Offer,
    shared: &Arc<Shared>,
    control: pw::channel::Sender<Control>,
    receiver: pw::channel::Receiver<Control>,
    started: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    pw::init();
    let main_loop = MainLoopRc::new(None).context("PipeWire's loop")?;
    let context = ContextRc::new(&main_loop, None).context("PipeWire's context")?;
    let core = match remote {
        Some(fd) => context.connect_fd_rc(fd, None),
        None => context.connect_rc(None),
    }
    .context("no PipeWire to capture from")?;
    let (name, role) = match offer.camera {
        Some(_) => ("Icebreak camera", "Camera"),
        None => ("Icebreak screen capture", "Screen"),
    };
    let stream = StreamRc::new(
        core,
        name,
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => role,
        },
    )?;
    let buffers = Rc::new(RefCell::new(Buffers::default()));
    let state = State {
        offer: offer.clone(),
        source,
        outputs,
        format: None,
        color: Color::SRGB,
        buffers: buffers.clone(),
        shared: shared.clone(),
        control,
    };
    let _listener = stream
        .add_local_listener_with_user_data(state)
        .state_changed(|_, state, _, now| match now {
            StreamState::Error(error) => state.shared.end(refused(&state.offer, error)),
            StreamState::Unconnected => state.shared.end("the capture ended".to_owned()),
            _ => {}
        })
        .param_changed(param_changed)
        .add_buffer(|_, state, buffer| {
            let mut buffers = state.buffers.borrow_mut();
            // Unique in the process, so the window never mistakes one
            // capture's buffer for another's.
            let id = NEXT_BUFFER.fetch_add(1, Ordering::Relaxed);
            buffers.added.insert(buffer as usize, (id, None));
            state.shared.lock().pool = buffers.added.len();
        })
        .remove_buffer(|_, state, buffer| {
            let mut buffers = state.buffers.borrow_mut();
            let removed = buffers.added.remove(&(buffer as usize));
            state.shared.lock().pool = buffers.added.len();
            if let Some((id, Some(_))) = removed {
                state.shared.lock().removed.push(id);
            }
        })
        .process(process)
        .register()?;
    let formats = offer.formats();
    stream.connect(
        Direction::Input,
        Some(node),
        StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
        &mut pod::pods(&formats),
    )?;
    let _control = receiver.attach(main_loop.loop_(), {
        let (main_loop, stream) = (main_loop.clone(), stream.clone());
        move |control| match control {
            Control::Requeue(address, id) => {
                if buffers
                    .borrow()
                    .added
                    .get(&address)
                    .map(|(added, _)| *added)
                    == Some(id)
                {
                    // SAFETY: the stream gave it and still has it, under the
                    // same id, and it was dequeued until now.
                    unsafe { stream.queue_raw_buffer(address as *mut pw::sys::pw_buffer) };
                }
            }
            Control::Quit => main_loop.quit(),
        }
    });
    let _ = started.send(Ok(()));
    main_loop.run();
    let _ = stream.disconnect();
    shared.end("the capture stopped".to_owned());
    Ok(())
}

/// Why the stream failed. Where nothing offered takes 10 bits, as with an
/// encoder that can't tone map, a 10-bit or HDR screen is a likely reason,
/// so it's named.
fn refused(offer: &Offer, error: String) -> String {
    let ten_bit = offer
        .formats
        .iter()
        .any(|&(fourcc, _)| colour::ten_bit(fourcc));
    if offer.camera.is_some() || ten_bit {
        return error;
    }
    format!(
        "{error}. If the screen is in 10 bits or HDR: only Vulkan Video shares one, \
         and it isn't what encodes here"
    )
}

fn param_changed(
    stream: &pw::stream::Stream,
    state: &mut State,
    id: u32,
    param: Option<&pw::spa::pod::Pod>,
) {
    if id != ParamType::Format.as_raw() {
        return;
    }
    let Some(param) = param else {
        state.format = None;
        return;
    };
    let result = match state.offer.chosen(param) {
        // The compositor allocates, so it fixates and says again.
        Some(Chosen::Unfixed) => return,
        Some(Chosen::Settled(format)) => {
            state.format = Some(format);
            state.color = colour::describe(&format, state.source.as_ref(), state.outputs);
            state.shared.lock().size = Some((format.width, format.height));
            state.shared.changed.notify_all();
            let buffers = pod::buffers(format.modifier.is_some());
            stream.update_params(&mut pod::pods(&buffers))
        }
        None => {
            state
                .shared
                .end("the compositor offered no picture Icebreak can encode".to_owned());
            return;
        }
    };
    if let Err(error) = result {
        state
            .shared
            .end(format!("PipeWire refused the format: {error}"));
    }
}

/// Keeps the newest buffer the compositor queued and gives the others back.
fn process(stream: &pw::stream::Stream, state: &mut State) {
    let mut newest: *mut pw::sys::pw_buffer = std::ptr::null_mut();
    loop {
        // SAFETY: the stream's own; each one is queued back exactly once.
        let buffer = unsafe { stream.dequeue_raw_buffer() };
        if buffer.is_null() {
            break;
        }
        if !newest.is_null() {
            // SAFETY: dequeued just now.
            unsafe { stream.queue_raw_buffer(newest) };
        }
        newest = buffer;
    }
    if newest.is_null() {
        return;
    }
    // SAFETY: dequeued, so PipeWire leaves it alone until it is queued.
    match unsafe { picture(state, newest) } {
        Some(picture) => {
            let replaced = state.shared.lock().picture.replace(picture);
            state.shared.changed.notify_all();
            drop(replaced);
        }
        // SAFETY: dequeued above and not handed on.
        None => unsafe { stream.queue_raw_buffer(newest) },
    }
}

/// The picture in `buffer`, held until dropped; none for a buffer that
/// carries only the cursor or was damaged.
///
/// # Safety
///
/// `buffer` is dequeued from the stream and not yet queued back.
unsafe fn picture(state: &State, buffer: *mut pw::sys::pw_buffer) -> Option<Picture> {
    let format = state.format?;
    // SAFETY: a dequeued buffer's spa_buffer and its datas stay valid.
    let datas = unsafe {
        let spa = (*buffer).buffer;
        std::slice::from_raw_parts((*spa).datas, (*spa).n_datas as usize)
    };
    let first = datas.first()?;
    // SAFETY: every data has a chunk.
    let chunk = unsafe { &*first.chunk };
    if chunk.size == 0 || chunk.flags & spa_sys::SPA_CHUNK_FLAG_CORRUPTED as i32 != 0 {
        return None;
    }
    let address = buffer as usize;
    let mut buffers = state.buffers.borrow_mut();
    let (id, known) = buffers.added.get_mut(&address)?;
    let id = *id;
    let control = state.control.clone();
    let hold = Hold::new(move || {
        let _ = control.send(Control::Requeue(address, id));
    });
    if first.type_ == spa_sys::SPA_DATA_DmaBuf {
        let modifier = format.modifier?;
        let same = known.as_ref().is_some_and(|known| {
            known.color == state.color
                && known.planes.len() == datas.len()
                && known.planes.iter().zip(datas).all(|(plane, data)| {
                    // SAFETY: every data in a dequeued spa_buffer has a valid chunk.
                    let chunk = unsafe { &*data.chunk };
                    plane.offset == chunk.offset && plane.stride as i32 == chunk.stride
                })
        });
        if !same {
            let planes = datas
                .iter()
                .map(|data| {
                    // SAFETY: as above; the compositor's file is open while
                    // the buffer is the stream's, and the copy is the capture's own.
                    let chunk = unsafe { &*data.chunk };
                    // SAFETY: PipeWire owns this DMA-BUF fd for the duration of the buffer borrow,
                    // and `try_clone_to_owned` duplicates it immediately without taking ownership.
                    let fd =
                        unsafe { BorrowedFd::borrow_raw(data.fd as i32) }.try_clone_to_owned()?;
                    Ok(DmabufPlane {
                        fd,
                        offset: chunk.offset,
                        stride: chunk.stride as u32,
                        modifier,
                    })
                })
                .collect::<std::io::Result<Vec<_>>>()
                .ok()?;
            *known = Some(Arc::new(DmabufBuffer {
                id,
                fourcc: format.fourcc,
                width: format.width,
                height: format.height,
                color: state.color,
                planes,
            }));
        }
        return Some(Picture::Dmabuf(DmabufFrame {
            buffer: known.clone()?,
            orientation: Orientation::default(),
            hold,
        }));
    }
    if first.data.is_null() || chunk.stride <= 0 {
        return None;
    }
    let len = (chunk.size as usize).min(first.maxsize.saturating_sub(chunk.offset) as usize);
    Some(Picture::Memory(MemoryFrame {
        fourcc: format.fourcc,
        width: format.width,
        height: format.height,
        stride: chunk.stride as u32,
        // SAFETY: mapped by the stream, `maxsize` long.
        data: unsafe { first.data.cast::<u8>().add(chunk.offset as usize) },
        len,
        hold,
    }))
}
