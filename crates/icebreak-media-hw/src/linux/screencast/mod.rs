//! Screen capture on Linux: the screen cast portal picks a screen or
//! window, and a PipeWire stream takes its pictures as DMA-BUFs in the
//! modifiers the encoder imports, or in shared memory where the compositor
//! has nothing else. See docs/client/video.md.

mod pod;
mod portal;
mod stream;

pub use pod::Offer;
pub use portal::{Picked, Portal};
pub use stream::{MemoryFrame, Picture, Stream};

/// The pods a test's own PipeWire producer offers.
#[cfg(all(test, feature = "vaapi"))]
pub(crate) mod test_pods {
    pub(crate) use super::pod::{Chosen, enum_format, serialize};
}
