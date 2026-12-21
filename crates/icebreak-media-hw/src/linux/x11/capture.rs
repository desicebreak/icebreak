//! Pictures of a screen or window through MIT-SHM: the server writes each
//! into memory shared with it, from which the encoder copies it to the GPU
//! once. A window comes from Composite's copy of it where the server has
//! Composite, so what covers it doesn't show; the cursor, which X11 keeps
//! out of its pictures, is drawn in from XFixes.

use std::{ptr::NonNull, sync::Arc};

use anyhow::{Context, Result, bail};
use rustix::{
    fs::{MemfdFlags, ftruncate, memfd_create},
    mm::{MapFlags, ProtFlags, mmap, munmap},
};
use x11rb::{
    connection::Connection,
    protocol::{
        composite::{ConnectionExt as _, Redirect},
        shm::ConnectionExt as _,
        xfixes::ConnectionExt as _,
        xproto::{self, ConnectionExt as _, ImageFormat, MapState},
    },
    rust_connection::RustConnection,
};

use super::{Monitor, connect, monitors};

/// What to capture: a screen by its [`Monitor::id`], or a window by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Screen(u64),
    Window(u64),
}

/// A picture: XRGB8888 rows of `stride` bytes at the start of `bytes`,
/// which the capture doesn't write again while this holds them.
pub struct X11Picture {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub bytes: Arc<Segment>,
}

/// Memory the server writes pictures into.
pub struct Segment {
    /// The server's name for it.
    id: u32,
    map: NonNull<u8>,
    len: usize,
}

// SAFETY: the mapping is plain memory, kept until the segment drops. The
// capture writes it only while it holds the one reference.
unsafe impl Send for Segment {}
// SAFETY: as above; through a shared reference it's only read.
unsafe impl Sync for Segment {}

impl Segment {
    fn new(connection: &RustConnection, len: usize) -> Result<Self> {
        let fd = memfd_create("icebreak-x11-capture", MemfdFlags::CLOEXEC)?;
        ftruncate(&fd, len as u64)?;
        // SAFETY: a new shared mapping of the whole file, which nothing
        // else in this process maps.
        let map = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &fd,
                0,
            )?
        };
        let map = NonNull::new(map.cast()).context("mmap gave no address")?;
        let segment = Self {
            id: connection.generate_id()?,
            map,
            len,
        };
        // The server writes into it; the descriptor goes with the request.
        connection
            .shm_attach_fd(segment.id, fd, false)?
            .check()
            .context("the X server didn't take the shared memory")?;
        Ok(segment)
    }

    fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: mapped `len` bytes long until drop; `&mut self` is the
        // only reference.
        unsafe { std::slice::from_raw_parts_mut(self.map.as_ptr(), self.len) }
    }
}

impl AsRef<[u8]> for Segment {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: mapped `len` bytes long until drop.
        unsafe { std::slice::from_raw_parts(self.map.as_ptr(), self.len) }
    }
}

impl Drop for Segment {
    fn drop(&mut self) {
        // SAFETY: mapped in `new`, and nothing refers to it any more.
        let _ = unsafe { munmap(self.map.as_ptr().cast(), self.len) };
    }
}

enum Area {
    Screen(Monitor),
    /// A window, and whether Composite keeps a copy of it.
    Window(xproto::Window, bool),
}

/// A screen or window being captured.
pub struct X11Capture {
    connection: RustConnection,
    root: xproto::Window,
    area: Area,
    cursor: bool,
    /// One while whoever takes the pictures lets each go before the next,
    /// as a share does; another while one is held.
    segments: Vec<Arc<Segment>>,
}

impl X11Capture {
    /// Captures `target` on the server `display` names, or `DISPLAY` does,
    /// with the cursor drawn in if `cursor`.
    pub fn open(display: Option<&str>, target: Target, cursor: bool) -> Result<Self> {
        let (connection, root) = connect(display)?;
        let shm = connection
            .shm_query_version()?
            .reply()
            .context("This X server has no MIT-SHM, which sharing needs.")?;
        if (shm.major_version, shm.minor_version) < (1, 2) {
            bail!("This X server's MIT-SHM is too old to share from.");
        }
        let cursor = cursor
            && connection
                .xfixes_query_version(4, 0)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .is_some();
        let area = match target {
            Target::Screen(id) => Area::Screen(
                monitors(&connection, root)?
                    .into_iter()
                    .find(|monitor| monitor.id == id)
                    .context("That screen is gone.")?,
            ),
            Target::Window(id) => {
                let window = u32::try_from(id).ok().context("That window is gone.")?;
                connection
                    .get_geometry(window)?
                    .reply()
                    .ok()
                    .context("That window is gone.")?;
                let composited = connection
                    .composite_query_version(0, 4)
                    .ok()
                    .and_then(|cookie| cookie.reply().ok())
                    .is_some_and(|version| {
                        (version.major_version, version.minor_version) >= (0, 2)
                    })
                    && connection
                        .composite_redirect_window(window, Redirect::AUTOMATIC)?
                        .check()
                        .is_ok();
                Area::Window(window, composited)
            }
        };
        Ok(Self {
            connection,
            root,
            area,
            cursor,
            segments: Vec::new(),
        })
    }

    /// A picture of what it captures now; none while a window isn't shown.
    pub fn take(&mut self) -> Result<Option<X11Picture>> {
        let connection = &self.connection;
        let (drawable, at, width, height, pixmap) = match self.area {
            Area::Screen(monitor) => (
                self.root,
                (monitor.x, monitor.y),
                monitor.width,
                monitor.height,
                None,
            ),
            Area::Window(window, composited) => {
                let attributes = connection
                    .get_window_attributes(window)?
                    .reply()
                    .ok()
                    .context("That window is gone.")?;
                if attributes.map_state != MapState::VIEWABLE {
                    return Ok(None);
                }
                let geometry = connection
                    .get_geometry(window)?
                    .reply()
                    .ok()
                    .context("That window is gone.")?;
                let pixmap = if composited {
                    let pixmap = connection.generate_id()?;
                    connection
                        .composite_name_window_pixmap(window, pixmap)?
                        .check()?;
                    Some(pixmap)
                } else {
                    None
                };
                let drawable = pixmap.unwrap_or(window);
                (drawable, (0, 0), geometry.width, geometry.height, pixmap)
            }
        };
        if width == 0 || height == 0 {
            return Ok(None);
        }
        let stride = u32::from(width) * 4;
        let index = self.segment(stride as usize * usize::from(height))?;
        let id = self.segments[index].id;
        let image = self.connection.shm_get_image(
            drawable,
            at.0,
            at.1,
            width,
            height,
            !0,
            ImageFormat::Z_PIXMAP.into(),
            id,
            0,
        );
        let image = image?.reply();
        if let Some(pixmap) = pixmap {
            self.connection.free_pixmap(pixmap)?;
        }
        let image = image.context("the X server gave no picture")?;
        if !matches!(image.depth, 24 | 32) {
            bail!(
                "This X server's pictures are {} bits deep, not 24.",
                image.depth
            );
        }
        let size = (u32::from(width), u32::from(height));
        if self.cursor
            && let Err(error) = self.draw_cursor(index, size, stride)
        {
            tracing::debug!(error = format!("{error:#}"), "no cursor drawn");
        }
        Ok(Some(X11Picture {
            width: size.0,
            height: size.1,
            stride,
            bytes: self.segments[index].clone(),
        }))
    }

    /// A segment no picture holds, at least `needed` bytes long: one kept,
    /// or a new one in place of those too small.
    fn segment(&mut self, needed: usize) -> Result<usize> {
        if let Some(index) = self
            .segments
            .iter_mut()
            .position(|segment| Arc::get_mut(segment).is_some_and(|free| free.len >= needed))
        {
            return Ok(index);
        }
        let connection = &self.connection;
        self.segments.retain_mut(|segment| {
            let held = Arc::get_mut(segment).is_none();
            if !held {
                let _ = connection.shm_detach(segment.id);
            }
            held
        });
        self.segments
            .push(Arc::new(Segment::new(&self.connection, needed)?));
        Ok(self.segments.len() - 1)
    }

    /// Draws the cursor into the picture in segment `index`, `size` large,
    /// over what's under it.
    fn draw_cursor(&mut self, index: usize, size: (u32, u32), stride: u32) -> Result<()> {
        let cursor = self.connection.xfixes_get_cursor_image()?.reply()?;
        let origin = match self.area {
            Area::Screen(monitor) => (i32::from(monitor.x), i32::from(monitor.y)),
            Area::Window(window, _) => {
                let at = self
                    .connection
                    .translate_coordinates(window, self.root, 0, 0)?
                    .reply()?;
                (i32::from(at.dst_x), i32::from(at.dst_y))
            }
        };
        let left = i32::from(cursor.x) - i32::from(cursor.xhot) - origin.0;
        let top = i32::from(cursor.y) - i32::from(cursor.yhot) - origin.1;
        let pixels = Arc::get_mut(&mut self.segments[index])
            .context("a picture holds the segment")?
            .bytes_mut();
        let width = usize::from(cursor.width);
        for (row, line) in cursor.cursor_image.chunks(width.max(1)).enumerate() {
            let Ok(y) = u32::try_from(top + row as i32) else {
                continue;
            };
            if y >= size.1 {
                break;
            }
            for (column, &pixel) in line.iter().enumerate() {
                let Ok(x) = u32::try_from(left + column as i32) else {
                    continue;
                };
                let alpha = pixel >> 24;
                if x >= size.0 || alpha == 0 {
                    continue;
                }
                let at = (y * stride + x * 4) as usize;
                // Premultiplied ARGB over XRGB, both B, G, R in memory.
                for (channel, under) in pixels[at..at + 3].iter_mut().enumerate() {
                    let over = (pixel >> (8 * channel)) & 0xff;
                    *under = (over + u32::from(*under) * (255 - alpha) / 255) as u8;
                }
            }
        }
        Ok(())
    }
}
