//! Watched streams on Windows. The stream worker decodes them through
//! Direct3D 11 on the adapter the window draws on, copies each picture into
//! a shared texture, and names it to the window in a little shared memory
//! ([`crate::slots`]), which the window made and whose name it gave the
//! worker. See docs/client/video.md.

mod mapping;
mod window;

#[cfg(d3d11va)]
mod decoder;
#[cfg(d3d11va)]
mod device;
#[cfg(d3d11va)]
mod probe;
#[cfg(d3d11va)]
mod sender;
#[cfg(all(test, d3d11va))]
mod tests;

#[cfg(d3d11va)]
pub use decoder::{D3d11Decoder, D3d11Frame, Unsupported};
#[cfg(d3d11va)]
pub use device::Device;
#[cfg(d3d11va)]
pub use probe::probe;
#[cfg(d3d11va)]
pub use sender::Sender;
pub use window::{Receiver, SharedPicture};

/// The name of texture number `texture` of the pictures in the memory named
/// `mapping`, which both sides open it by.
fn texture_name(mapping: &str, texture: u32) -> String {
    format!("{mapping}-{texture}")
}
