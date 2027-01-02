//! A picture's pixels packed small, for one held in case it's shown.

use super::pictures::PixelBuffer;

/// What unpacks pixels: their packed bytes and how many they unpack to.
pub type Unpack = fn(&[u8], usize) -> Vec<u8>;

/// Packed bytes, wherever they are kept.
pub type PackedBytes = Box<dyn AsRef<[u8]> + Send + Sync>;

/// Straight RGBA, packed without loss. The code that packed it says how it
/// unpacks, as an animation carries its decoder.
pub struct PackedPixels {
    data: std::sync::Arc<PackedBytes>,
    length: usize,
    unpack: Unpack,
    /// The pixels unpacked for good, once something read them in place.
    whole: std::sync::OnceLock<Vec<u8>>,
}

impl PackedPixels {
    pub fn new(data: PackedBytes, length: usize, unpack: Unpack) -> Self {
        Self {
            data: std::sync::Arc::new(data),
            length,
            unpack,
            whole: std::sync::OnceLock::new(),
        }
    }

    /// The pixels, as long as they were before.
    pub fn unpack(&self) -> Vec<u8> {
        self.unpacking()()
    }

    /// What unpacks them, for another thread to run.
    pub fn unpacking(&self) -> impl FnOnce() -> Vec<u8> + Send + 'static {
        let (data, length, unpack) = (self.data.clone(), self.length, self.unpack);
        move || {
            let mut pixels = unpack((**data).as_ref(), length);
            pixels.resize(length, 0);
            pixels
        }
    }
}

impl PixelBuffer for PackedPixels {
    fn bytes(&self) -> &[u8] {
        self.whole.get_or_init(|| self.unpack())
    }

    fn straight_rgba(&self) -> Vec<u8> {
        self.unpack()
    }

    fn held(&self) -> usize {
        (**self.data).as_ref().len() + self.whole.get().map_or(0, Vec::len)
    }
}
