//! What a GPU share takes its pictures from: a PipeWire stream, of the
//! portal's pick or a camera; an X11 screen or window, outside Wayland; or
//! the test pattern. The last two come in shared memory, which the encoder
//! copies to the GPU once.

use icebreak_media_hw::{
    frame::DRM_FORMAT_XRGB8888,
    linux::x11::{self, Target, X11Capture},
};

use super::*;

/// The test pattern's size.
const PATTERN: (u32, u32) = (640, 360);

pub(in crate::stream_worker) enum Capture {
    PipeWire(Stream),
    // Boxed: an X11 connection keeps its buffers inline.
    X11(Box<X11Capture>),
    Pattern(Pattern),
}

impl Capture {
    /// The buffers the capture has dropped, which the encoder and the
    /// window let go of.
    pub(super) fn take_removed(&self) -> Vec<u64> {
        match self {
            Self::PipeWire(stream) => stream.take_removed(),
            _ => Vec::new(),
        }
    }

    /// Whether the window may hold two of the capture's own buffers, one shown
    /// and the next: beside them the share keeps the newest, and the
    /// compositor needs one to draw into, or nothing new comes at all.
    pub(super) fn lends(&self) -> bool {
        match self {
            Self::PipeWire(stream) => stream.lends(),
            _ => false,
        }
    }

    /// Why the capture stopped for good, once it has.
    pub(super) fn ended(&self) -> Option<String> {
        match self {
            Self::PipeWire(stream) => stream.ended(),
            _ => None,
        }
    }

    /// Whether each picture is taken anew when asked, so the share needn't
    /// keep the last: X11's and the test pattern's. Let go of first, its
    /// memory takes the next, and one picture's worth does.
    pub(super) fn retakes(&self) -> bool {
        matches!(self, Self::X11(_) | Self::Pattern(_))
    }

    /// The newest picture since the last, waiting up to `wait` for one a
    /// compositor or a camera is yet to give.
    pub(super) fn take(&mut self, wait: Duration) -> Result<Option<Picture>> {
        Ok(match self {
            Self::PipeWire(stream) => stream.take(wait),
            Self::X11(capture) => capture.take()?.map(|picture| {
                let size = (picture.width, picture.height);
                // SAFETY: the capture writes a segment only while it holds
                // the one reference, and a segment's memory stays put.
                Picture::Memory(unsafe {
                    MemoryFrame::kept(DRM_FORMAT_XRGB8888, size, picture.stride, picture.bytes)
                })
            }),
            Self::Pattern(pattern) => Some(pattern.take()),
        })
    }
}

/// What a share casts, and the portal session that keeps it shared, which
/// the rest do without.
pub(in crate::stream_worker) struct Casting {
    pub(in crate::stream_worker) capture: Capture,
    /// Kept until what's cast is replaced or the share ends, which ends
    /// the session.
    pub(in crate::stream_worker) _portal: Option<Portal>,
    /// What the Stream tab calls it: a screen, a camera or the test
    /// pattern.
    pub(in crate::stream_worker) what: &'static str,
    /// What the window calls it, where the capture says: a camera's name.
    pub(in crate::stream_worker) title: Option<String>,
}

impl Casting {
    /// The screen or window the portal's dialog picked.
    pub(super) fn connect((portal, picked): (Portal, Picked), offer: Offer) -> Result<Self> {
        let capture = Stream::picked(picked, offer)?;
        Ok(Self {
            capture: Capture::PipeWire(capture),
            _portal: Some(portal),
            what: "screen",
            title: None,
        })
    }

    /// A screen or window listed on the X server, the first screen where
    /// nothing was picked, or the test pattern.
    pub(super) fn open(source: &Source, cursor: bool) -> Result<Self> {
        if *source == Source::Screen {
            let first = x11::screens(None)?
                .first()
                .context("This X server shows no screen.")?
                .id;
            return Self::open(&Source::Display(first), cursor);
        }
        let (target, what) = match *source {
            Source::Display(id) => (Target::Screen(id), "screen"),
            Source::Window(id) => (Target::Window(id), "window"),
            Source::TestPattern => {
                return Ok(Self {
                    capture: Capture::Pattern(Pattern::default()),
                    _portal: None,
                    what: "test pattern",
                    title: None,
                });
            }
            _ => bail!("not an X11 screen or window"),
        };
        Ok(Self {
            capture: Capture::X11(Box::new(X11Capture::open(None, target, cursor)?)),
            _portal: None,
            what,
            title: super::super::desktop_capture::title(source),
        })
    }
}

/// Moving colour bars, made in memory the encoder uploads from.
#[derive(Default)]
pub(in crate::stream_worker) struct Pattern {
    frame: u64,
    /// One while the share lets each picture go before the next; another
    /// while one is held.
    kept: Vec<Arc<Vec<u8>>>,
}

impl Pattern {
    fn take(&mut self) -> Picture {
        let (width, height) = PATTERN;
        let index = match self
            .kept
            .iter_mut()
            .position(|kept| Arc::get_mut(kept).is_some())
        {
            Some(index) => index,
            None => {
                self.kept
                    .push(Arc::new(vec![0; (width * height * 4) as usize]));
                self.kept.len() - 1
            }
        };
        let pixels = Arc::get_mut(&mut self.kept[index]).expect("no picture holds it");
        for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (index as u32 % width, index as u32 / width);
            let [red, green, blue] = super::super::watch::bars(x, y, self.frame, PATTERN);
            *pixel = [blue, green, red, 255];
        }
        self.frame += 1;
        let bytes = self.kept[index].clone();
        // SAFETY: a Vec's memory stays put, and this writes it only while
        // it holds the one reference.
        Picture::Memory(unsafe {
            MemoryFrame::kept(DRM_FORMAT_XRGB8888, PATTERN, width * 4, bytes)
        })
    }
}
