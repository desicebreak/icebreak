//! Capture on Linux through PipeWire. The screen cast portal picks a screen
//! or window, and a stream takes its pictures as DMA-BUFs in the modifiers
//! the encoder imports, or in shared memory where the compositor has
//! nothing else. A camera is a PipeWire node of its own, whose pictures
//! come in shared memory. See docs/client/video.md.

mod cameras;
mod colour;
#[cfg(all(test, feature = "vulkan", feature = "vaapi"))]
mod hdr_tests;
mod output;
mod pod;
#[cfg(all(test, feature = "vulkan"))]
mod pool_tests;
mod portal;
mod stream;
mod wayland;

pub use cameras::{Camera, cameras};
pub use output::{Kind, Source};
pub use pod::{Offer, SHOWN};
pub use portal::{Picked, Portal, Unpicked};
pub use stream::{MemoryFrame, Picture, Stream};

/// The pods the test screen's PipeWire source offers.
#[cfg(any(test, feature = "fixtures"))]
pub(crate) mod test_pods {
    pub(crate) use super::pod::{Chosen, enum_format, serialize};
}

/// What readies PipeWire's functions in a binary where another library
/// stands in for them: libwebrtc defines weak stubs of the `pw_*` functions
/// it uses, which the linker takes over libpipewire's own, and which call
/// nothing until libwebrtc has loaded libpipewire. A binary that links
/// libwebrtc names its loader here before it captures.
static LOADER: std::sync::OnceLock<fn() -> bool> = std::sync::OnceLock::new();

/// Names the function that readies PipeWire's functions; see [`LOADER`].
pub fn set_loader(load: fn() -> bool) {
    let _ = LOADER.set(load);
}

/// Runs the loader, if there is one, before anything calls PipeWire.
pub(crate) fn load() -> anyhow::Result<()> {
    if LOADER.get().is_some_and(|load| !load()) {
        anyhow::bail!("PipeWire's library didn't load");
    }
    Ok(())
}
