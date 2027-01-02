//! A picture's pixels as the window draws them: the bytes the state holds, with
//! a Rune handle made the first time it's drawn. Packed pixels are unpacked
//! then, and let go again once nothing draws them.

use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use icebreak_model::chat::{PackedPixels, Picture, PixelBuffer, PixelSource, set_pixel_buffers};
use rune::Pixels;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Unpacked pixels nothing draws are kept up to this, so that scrolling back
/// and forth, or the next view, finds them.
const SPARE: usize = 4 * 1024 * 1024;

pub(crate) struct Shared {
    pub(super) id: u64,
    pixels: Held,
    /// The colour that stands out most in it, once a banner asked.
    pub(crate) tone: OnceLock<Option<u32>>,
}

enum Held {
    Straight {
        bytes: Arc<[u8]>,
        handle: OnceLock<Pixels>,
    },
    Packed(PackedPixels),
}

impl PixelBuffer for Shared {
    fn bytes(&self) -> &[u8] {
        match &self.pixels {
            Held::Straight { bytes, .. } => bytes,
            Held::Packed(packed) => packed.bytes(),
        }
    }

    fn straight_rgba(&self) -> Vec<u8> {
        match &self.pixels {
            Held::Straight { bytes, .. } => bytes.to_vec(),
            Held::Packed(packed) => packed.unpack(),
        }
    }

    fn held(&self) -> usize {
        match &self.pixels {
            Held::Straight { bytes, .. } => bytes.len(),
            Held::Packed(packed) => packed.held(),
        }
    }
}

pub fn install() {
    set_pixel_buffers(|_, _, source| {
        Box::new(Shared {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            pixels: match source {
                PixelSource::Straight(bytes) => Held::Straight {
                    bytes: bytes.into(),
                    handle: OnceLock::new(),
                },
                PixelSource::Packed(packed) => Held::Packed(packed),
            },
            tone: OnceLock::new(),
        })
    });
}

impl Shared {
    /// The handle every element that draws `picture`, whose pixels these are,
    /// shares.
    pub(super) fn handle(&self, picture: &Picture) -> Pixels {
        match &self.pixels {
            Held::Straight { bytes, handle } => handle
                .get_or_init(|| Pixels::from_shared(picture.width, picture.height, bytes.clone()))
                .clone(),
            Held::Packed(packed) => UNPACKED.with(|unpacked| {
                unpacked.borrow_mut().handle(self.id, || {
                    let rgba = packed.unpack();
                    icebreak_memory::used(picture.width, picture.height);
                    let bytes = rgba.len();
                    (
                        Pixels::from_rgba(picture.width, picture.height, rgba),
                        bytes,
                    )
                })
            }),
        }
    }

    /// What puts the picture's pixels into `handle`, one of an animation's
    /// own, for another thread to run.
    pub(super) fn fill(&self, picture: &Picture, handle: &Pixels) -> Box<dyn FnOnce() + Send> {
        let (width, height, handle) = (picture.width, picture.height, handle.clone());
        match &self.pixels {
            Held::Straight { bytes, .. } => {
                let bytes = bytes.clone();
                Box::new(move || handle.set_shared(width, height, bytes))
            }
            Held::Packed(packed) => {
                let unpack = packed.unpacking();
                Box::new(move || handle.set(width, height, unpack()))
            }
        }
    }

    /// Whether an element draws it: Rune clones the handle into each that does.
    pub(super) fn drawn(&self) -> bool {
        match &self.pixels {
            Held::Straight { handle, .. } => handle.get().is_some_and(is_drawn),
            Held::Packed(_) => UNPACKED.with(|unpacked| {
                let unpacked = unpacked.borrow();
                let handle = unpacked.handles.get(&self.id);
                handle.is_some_and(|(pixels, _)| is_drawn(pixels))
            }),
        }
    }
}

fn is_drawn(pixels: &Pixels) -> bool {
    Arc::strong_count(&pixels.source) > 1
}

/// The handles of the packed pictures that are drawn, and of some that were.
#[derive(Default)]
struct Unpacked {
    /// By the picture's id, with how many bytes each takes.
    handles: HashMap<u64, (Pixels, usize)>,
    bytes: usize,
    /// How many of `bytes` were drawn when it last looked. It looks again
    /// once there are [`SPARE`] more, not at each picture.
    drawn: usize,
}

thread_local! {
    static UNPACKED: RefCell<Unpacked> = RefCell::default();
}

impl Unpacked {
    fn handle(&mut self, id: u64, unpack: impl FnOnce() -> (Pixels, usize)) -> Pixels {
        if let Some((pixels, _)) = self.handles.get(&id) {
            return pixels.clone();
        }
        if self.bytes > self.drawn + SPARE {
            self.let_go();
        }
        let (pixels, bytes) = unpack();
        self.bytes += bytes;
        self.handles.insert(id, (pixels.clone(), bytes));
        pixels
    }

    /// Lets go of those nothing draws.
    fn let_go(&mut self) {
        self.handles.retain(|_, (pixels, _)| is_drawn(pixels));
        self.bytes = self.handles.values().map(|(_, bytes)| bytes).sum();
        self.drawn = self.bytes;
    }
}

/// Lets go of the unpacked pixels nothing draws, for a machine short of memory
/// or once nobody has scrolled for a while.
pub fn let_go_of_unpacked() {
    UNPACKED.with(|unpacked| unpacked.borrow_mut().let_go());
}

#[cfg(test)]
mod tests {
    use super::super::image;
    use super::*;
    use icebreak_model::chat;

    fn picture(rgba: chat::Pixels) -> Picture {
        Picture {
            width: 1,
            height: 1,
            rgba,
            animation: None,
        }
    }

    fn packed() -> Picture {
        let pixels = PackedPixels::new(Box::new([1_u8, 2, 3]), 4, |data, _| {
            let mut rgba = data.to_vec();
            rgba.push(255);
            rgba
        });
        picture(chat::Pixels::packed(1, 1, pixels))
    }

    fn shared(picture: &Picture) -> &Shared {
        picture.rgba.buffer::<Shared>().unwrap()
    }

    #[test]
    fn rows_share_the_decoded_bytes_and_the_same_rune_handle() {
        install();
        let picture = picture(chat::Pixels::new(1, 1, vec![1, 2, 3, 255]));
        let Held::Straight { bytes, handle } = &shared(&picture).pixels else {
            panic!("packed");
        };
        assert!(handle.get().is_none());
        let _first = image(&picture).unwrap();
        let handle = handle.get().unwrap();
        let _second = image(&picture).unwrap();
        assert_eq!(
            handle.with_rgba(|_, _, bytes| bytes.as_ptr()),
            Some(bytes.as_ptr())
        );
        assert_eq!(Arc::strong_count(bytes), 2);
    }

    /// What is let go while memory is short turns on this: an element that
    /// draws a picture holds a clone of its handle.
    #[test]
    fn a_picture_is_held_while_an_element_draws_it() {
        install();
        for picture in [
            picture(chat::Pixels::new(1, 1, vec![1, 2, 3, 255])),
            packed(),
        ] {
            assert!(!shared(&picture).drawn());
            let element = image(&picture).unwrap();
            assert!(shared(&picture).drawn());
            drop(element);
            assert!(!shared(&picture).drawn());
        }
    }

    #[test]
    fn a_packed_picture_is_unpacked_only_while_its_drawn() {
        install();
        let picture = packed();
        let element = image(&picture).unwrap();
        let first = shared(&picture).handle(&picture);
        assert_eq!(
            first.with_rgba(|_, _, bytes| bytes.to_vec()),
            Some(vec![1, 2, 3, 255])
        );
        // A second row, and a look for what to let go of, change nothing.
        let_go_of_unpacked();
        assert!(Arc::ptr_eq(
            &first.source,
            &shared(&picture).handle(&picture).source
        ));
        drop((element, first));
        let_go_of_unpacked();
        UNPACKED.with(|unpacked| assert!(unpacked.borrow().handles.is_empty()));
        assert_eq!(picture.rgba.held(), 3);
    }

    #[test]
    fn whats_no_longer_drawn_is_let_go_as_more_is() {
        let mut unpacked = Unpacked::default();
        let half = || (Pixels::new(), SPARE / 2);
        let drawn = unpacked.handle(1, half);
        for id in 2..20 {
            unpacked.handle(id, half);
            assert!(unpacked.bytes <= SPARE * 2);
        }
        assert!(unpacked.handles.contains_key(&1));
        drop(drawn);
        unpacked.let_go();
        assert_eq!((unpacked.handles.len(), unpacked.bytes), (0, 0));
    }
}
