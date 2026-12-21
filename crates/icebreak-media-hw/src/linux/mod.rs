//! Linux: render nodes, DMA-BUF pictures between processes, VA-API, Vulkan
//! Video, and screen capture through the portal and PipeWire, or X11.

pub mod channel;
#[cfg(feature = "vaapi")]
pub mod cuda;
pub mod nodes;
#[cfg(feature = "screencast")]
pub mod screencast;
#[cfg(all(feature = "vaapi", feature = "vulkan"))]
pub mod share;
#[cfg(all(feature = "vaapi", feature = "vulkan"))]
pub mod simulcast;
#[cfg(any(test, feature = "fixtures"))]
pub mod test_screen;
#[cfg(feature = "vaapi")]
pub mod vaapi;
#[cfg(feature = "vulkan")]
pub mod vulkan;
#[cfg(feature = "x11")]
pub mod x11;

pub use channel::{FrameReceiver, FrameSender};
pub use nodes::{RenderNode, render_nodes};

pub use crate::frame::{DmabufBuffer, DmabufFrame, DmabufPlane, Hold};
