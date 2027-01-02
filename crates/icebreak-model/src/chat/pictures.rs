use super::*;

/// A decoded, size-limited preview. Icebreak never hands undecoded media to the UI.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// The picture, or an animation's first frame.
    pub rgba: Pixels,
    /// What moves; none for a still.
    pub animation: Option<Animation>,
}

/// A picture's pixels. Once the UI has said how to make its own buffers
/// ([`set_pixel_buffers`]), they're made in one, in its format, which it shows
/// without a copy; until then, and without a UI, they're a plain vector of
/// straight RGBA. Anything leaving Icebreak takes [`Pixels::straight_rgba`].
pub struct Pixels(pub Storage);

pub enum Storage {
    Ready(Box<dyn PixelBuffer>),
    Icon(Box<Icon>),
}

/// A small icon usually needs just one fitted copy in the window. Give
/// its first fit the decoded pixels. A second size, a profile colour or
/// a full-size view promotes it to a permanent full-size buffer instead.
pub struct Icon {
    pub source: std::sync::Mutex<IconSource>,
    pub full: std::sync::OnceLock<Pixels>,
    /// Decodes the icon's PNG again, as the decoder that kept it does.
    pub restore: fn(&[u8]) -> Option<Pixels>,
}

pub struct IconSource {
    pub first: Option<Pixels>,
    pub png: Box<[u8]>,
}

impl Icon {
    pub(super) fn full(&self) -> &Pixels {
        self.full.get_or_init(|| {
            let mut source = self.source.lock().unwrap();
            let png = std::mem::take(&mut source.png);
            source.first.take().unwrap_or_else(|| {
                // The very same immutable, size-checked 128 px PNG already
                // decoded on the worker. No disk or network access here.
                (self.restore)(&png).expect("previously decoded icon")
            })
        })
    }
}

/// Memory a picture's pixels live in.
pub trait PixelBuffer: std::any::Any + Send + Sync {
    fn bytes(&self) -> &[u8];

    /// The pixels as straight RGBA, whatever format the buffer keeps.
    fn straight_rgba(&self) -> Vec<u8> {
        self.bytes().to_vec()
    }

    /// The bytes the buffer keeps, fewer than its pixels' while they're
    /// packed.
    fn held(&self) -> usize {
        self.bytes().len()
    }
}

/// What a buffer is made from.
pub enum PixelSource {
    /// Straight RGBA.
    Straight(Vec<u8>),
    Packed(PackedPixels),
}

impl PixelBuffer for Vec<u8> {
    fn bytes(&self) -> &[u8] {
        self
    }
}

/// Makes a buffer for a `width` by `height` picture of these pixels.
pub type MakePixels = fn(u32, u32, PixelSource) -> Box<dyn PixelBuffer>;

pub(super) static MAKE_PIXELS: std::sync::OnceLock<MakePixels> = std::sync::OnceLock::new();

/// Makes every picture's pixels with `make` from now on.
pub fn set_pixel_buffers(make: MakePixels) {
    let _ = MAKE_PIXELS.set(make);
}

impl Pixels {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self::of(width, height, PixelSource::Straight(rgba))
    }

    /// Pixels that stay packed until they're drawn.
    pub fn packed(width: u32, height: u32, pixels: PackedPixels) -> Self {
        Self::of(width, height, PixelSource::Packed(pixels))
    }

    fn of(width: u32, height: u32, source: PixelSource) -> Self {
        Self(Storage::Ready(match (MAKE_PIXELS.get(), source) {
            (Some(make), source) => make(width, height, source),
            (None, PixelSource::Straight(rgba)) => Box::new(rgba),
            (None, PixelSource::Packed(pixels)) => Box::new(pixels),
        }))
    }

    /// The bytes kept of the pixels, without unpacking them to count.
    pub fn held(&self) -> usize {
        match &self.0 {
            Storage::Ready(pixels) => pixels.held(),
            Storage::Icon(icon) => icon.full().held(),
        }
    }

    fn inner(&self) -> &dyn PixelBuffer {
        match &self.0 {
            Storage::Ready(pixels) => pixels.as_ref(),
            Storage::Icon(icon) => icon.full().inner(),
        }
    }

    /// The decoded source of a scaled copy. Call only on a cache miss.
    pub fn take_for_fit(&self) -> Option<Self> {
        if let Storage::Icon(icon) = &self.0 {
            return icon.source.lock().unwrap().first.take();
        }
        None
    }

    /// The buffer the pixels are in, when it's a `T`.
    pub fn buffer<T: PixelBuffer>(&self) -> Option<&T> {
        (self.inner() as &dyn std::any::Any).downcast_ref()
    }

    /// A copy as straight RGBA, as files, the clipboard and notifications
    /// take pictures: the UI's own buffers may keep another byte order.
    pub fn straight_rgba(&self) -> Vec<u8> {
        self.inner().straight_rgba()
    }
}

impl Default for Pixels {
    fn default() -> Self {
        Self(Storage::Ready(Box::new(Vec::new())))
    }
}

impl std::ops::Deref for Pixels {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.inner().bytes()
    }
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Pixels({} bytes)", self.held())
    }
}

impl PartialEq for Pixels {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for Pixels {}

/// An animation, kept as its file and decoded a frame at a time as it shows:
/// decoded whole, a few seconds of a GIF take tens of megabytes.
#[derive(Debug, PartialEq, Eq)]
pub struct Animation {
    /// How long each frame shows, in milliseconds.
    pub delays: Vec<u32>,
    /// How many times its file says it plays, before holding its last frame;
    /// 0 for ever.
    pub plays: u32,
    pub file: AnimationFile,
    pub format: AnimationFormat,
    /// Decodes its frames, as the code that made it does.
    pub decoder: FrameDecoder,
}

/// An animation's frames as RGBA, each decoded as it's taken, by whichever
/// thread takes it.
pub type Frames = Box<dyn Iterator<Item = Vec<u8>> + Send>;

/// Reads an animation's frames from the start, at `width` by `height`.
pub type DecodeFrames = fn(AnimationFormat, AnimationReader, u32, u32) -> Frames;

/// The function that decodes an animation's frames. The pictures are made by
/// the decoders, which know the formats; this crate only holds the animation.
#[derive(Clone, Copy)]
pub struct FrameDecoder(pub DecodeFrames);

impl std::fmt::Debug for FrameDecoder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("FrameDecoder")
    }
}

// What decodes an animation follows from its format, so two animations of
// one file are equal whichever function they hold.
impl PartialEq for FrameDecoder {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for FrameDecoder {}

/// Where an animation's file is: in memory, or on disk, where Icebreak keeps
/// the pictures it downloaded, and where it takes no memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnimationFile {
    Memory(Arc<[u8]>),
    Disk(PathBuf),
    /// As Discord's cache keeps it, perhaps encrypted.
    Kept(Arc<dyn crate::kept::KeptFile>),
}

impl AnimationFile {
    /// `data`, or `kept` when that's its file.
    pub fn of(data: &[u8], kept: Option<&std::path::Path>) -> Self {
        kept.map_or_else(
            || Self::Memory(Arc::from(data)),
            |file| Self::Disk(file.to_owned()),
        )
    }

    pub(super) fn open(&self) -> Option<AnimationReader> {
        match self {
            Self::Memory(data) => Some(AnimationReader::Memory(std::io::Cursor::new(data.clone()))),
            Self::Disk(path) => std::fs::File::open(path)
                .inspect_err(|error| tracing::debug!(%error, "could not read an animation"))
                .ok()
                .map(|file| AnimationReader::Disk(std::io::BufReader::new(file))),
            Self::Kept(kept) => kept
                .open()
                .inspect_err(|error| tracing::debug!(%error, "could not read an animation"))
                .ok()
                .map(|file| AnimationReader::Kept(std::io::BufReader::new(file))),
        }
    }
}

/// An animation's frames apart from its picture, which the window keeps.
pub struct FrameSource {
    file: AnimationFile,
    format: AnimationFormat,
    decoder: FrameDecoder,
    size: (u32, u32),
    count: usize,
}

impl FrameSource {
    /// The frames from the first; none when its file is gone.
    pub fn open(&self) -> Frames {
        let Some(file) = self.file.open() else {
            return Box::new(std::iter::empty());
        };
        let (width, height) = self.size;
        Box::new((self.decoder.0)(self.format, file, width, height).take(self.count))
    }
}

/// An animation's file, read from the start.
pub enum AnimationReader {
    Memory(std::io::Cursor<Arc<[u8]>>),
    Disk(std::io::BufReader<std::fs::File>),
    Kept(std::io::BufReader<Box<dyn crate::kept::KeptRead>>),
}

impl std::io::Read for AnimationReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Memory(reader) => reader.read(buffer),
            Self::Disk(reader) => reader.read(buffer),
            Self::Kept(reader) => reader.read(buffer),
        }
    }
}

impl std::io::BufRead for AnimationReader {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        match self {
            Self::Memory(reader) => reader.fill_buf(),
            Self::Disk(reader) => reader.fill_buf(),
            Self::Kept(reader) => reader.fill_buf(),
        }
    }

    fn consume(&mut self, amount: usize) {
        match self {
            Self::Memory(reader) => reader.consume(amount),
            Self::Disk(reader) => reader.consume(amount),
            Self::Kept(reader) => reader.consume(amount),
        }
    }
}

impl std::io::Seek for AnimationReader {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        match self {
            Self::Memory(reader) => reader.seek(to),
            Self::Disk(reader) => reader.seek(to),
            Self::Kept(reader) => reader.seek(to),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationFormat {
    Gif,
    Png,
    WebP,
    Video,
    Lottie,
}

impl Picture {
    /// An animation's frames from the first, as RGBA at the picture's size,
    /// each decoded as it's taken; none for a still.
    pub fn frames(&self) -> Frames {
        match self.frame_source() {
            Some(source) => source.open(),
            None => Box::new(std::iter::empty()),
        }
    }

    /// Where an animation's frames come from, for another thread to decode;
    /// none for a still.
    pub fn frame_source(&self) -> Option<FrameSource> {
        let animation = self.animation.as_ref()?;
        Some(FrameSource {
            file: animation.file.clone(),
            format: animation.format,
            decoder: animation.decoder,
            size: (self.width, self.height),
            count: animation.delays.len(),
        })
    }

    /// Reads an animation's frames from `kept` from now on, rather than
    /// keeping its bytes in memory: `kept` is the picture it was decoded
    /// from, kept on disk. One of another size isn't, and is left alone.
    pub fn read_from(&mut self, kept: Arc<dyn crate::kept::KeptFile>) {
        let Some(animation) = &mut self.animation else {
            return;
        };
        let AnimationFile::Memory(data) = &animation.file else {
            return;
        };
        if kept.length() == Some(data.len() as u64) {
            animation.file = AnimationFile::Kept(kept);
        }
    }
}
