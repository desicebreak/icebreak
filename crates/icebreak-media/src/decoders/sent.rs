//! An animation's frames that any thread can go on decoding, as the window's
//! pool of them does, from decoders that don't offer it themselves.

use icebreak_model::chat::{AnimationFormat, AnimationReader};
use image::codecs::{gif::GifDecoder, png::ApngDecoder, webp::WebPDecoder};

/// The frames of a GIF, an animated PNG or a WebP. The image crate boxes
/// them without saying they can be sent.
pub(super) struct Images(image::Frames<'static>);

/// Doesn't compile once a decoder keeps what can't be sent.
const fn can_be_sent<T: Send>() {}
const _: () = {
    can_be_sent::<GifDecoder<AnimationReader>>();
    can_be_sent::<ApngDecoder<AnimationReader>>();
    can_be_sent::<WebPDecoder<AnimationReader>>();
    can_be_sent::<image::ImageResult<image::Frame>>();
};

#[allow(
    unsafe_code,
    reason = "the image crate boxes sendable decoders without saying so"
)]
// SAFETY: the box holds one of the decoders above, which image_frames made it
// from, with counters and the canvases it draws the frames on: all plain
// buffers. Nothing else has hold of it, and only `next` reaches it, by &mut.
unsafe impl Send for Images {}

impl Images {
    pub fn new(file: AnimationReader, format: AnimationFormat) -> Option<Self> {
        super::image_frames(file, format).map(|(_, frames)| Self(frames))
    }
}

impl Iterator for Images {
    type Item = image::ImageResult<image::Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }
}

#[cfg(feature = "discord")]
pub(super) use lottie::Lottie;

#[cfg(feature = "discord")]
mod lottie {
    use std::{
        collections::HashMap,
        io::Read,
        sync::{
            LazyLock,
            atomic::{AtomicU64, Ordering},
            mpsc::{Receiver, Sender, channel},
        },
    };

    use icebreak_model::chat::AnimationReader;

    use crate::lottie::{Frames, MAX_BYTES};

    enum Ask {
        Open(u64, AnimationReader, u32, u32),
        Next(u64, Sender<Option<Vec<u8>>>),
        Close(u64),
    }

    /// A Lottie sticker's frames, all drawn by one thread: its renderer
    /// takes memory that belongs to the thread a sticker was opened on.
    pub(in super::super) struct Lottie(u64);

    static THREAD: LazyLock<Option<Sender<Ask>>> = LazyLock::new(|| {
        let (asks, asked) = channel();
        std::thread::Builder::new()
            .name("icebreak-lottie".into())
            .spawn(move || draw(&asked))
            .inspect_err(|error| tracing::warn!(%error, "could not start drawing stickers"))
            .ok()?;
        Some(asks)
    });

    fn ask(ask: Ask) -> Option<()> {
        THREAD.as_ref()?.send(ask).ok()
    }

    fn draw(asked: &Receiver<Ask>) {
        let mut open: HashMap<u64, Frames> = HashMap::new();
        while let Ok(ask) = asked.recv() {
            match ask {
                Ask::Open(id, file, width, height) => {
                    let frames = match &file {
                        // The JSON held already, rather than a copy of it.
                        AnimationReader::Memory(data) => Frames::new(data.get_ref(), width, height),
                        _ => {
                            let mut data = Vec::new();
                            file.take(MAX_BYTES as u64 + 1)
                                .read_to_end(&mut data)
                                .ok()
                                .and_then(|_| Frames::new(&data, width, height))
                        }
                    };
                    open.extend(frames.map(|frames| (id, frames)));
                }
                Ask::Next(id, to) => {
                    let _ = to.send(open.get_mut(&id).and_then(Iterator::next));
                }
                Ask::Close(id) => {
                    open.remove(&id);
                }
            }
        }
    }

    impl Lottie {
        pub fn new(file: AnimationReader, width: u32, height: u32) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let _ = ask(Ask::Open(id, file, width, height));
            Self(id)
        }
    }

    impl Iterator for Lottie {
        type Item = Vec<u8>;

        fn next(&mut self) -> Option<Vec<u8>> {
            let (to, drawn) = channel();
            ask(Ask::Next(self.0, to))?;
            drawn.recv().ok()?
        }
    }

    impl Drop for Lottie {
        fn drop(&mut self) {
            let _ = ask(Ask::Close(self.0));
        }
    }
}
