//! What the window draws with, as the rest of Icebreak needs to know it for
//! video: whether it draws on the GPU at all, on Windows which adapter, and
//! on Linux which render node and which DMA-BUF formats it imports. The
//! window says so once its GPU has started; a stream started before then, or
//! in a window drawn on the CPU, has no hardware video.

use std::sync::{Mutex, PoisonError};

use crate::{Capabilities, Direction, VideoCodec};

/// The window's renderer, as video needs it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Display {
    /// The window draws on the GPU. Under Rune's CPU painter no video
    /// shows, either way: nothing decodes or encodes on the CPU.
    pub gpu: bool,
    /// The render node of the GPU the window draws on, such as
    /// `/dev/dri/renderD128`: video decodes there, so the window imports
    /// its pictures without crossing GPUs.
    pub render_node: Option<String>,
    /// The `(fourcc, modifier)` pairs the window imports.
    pub formats: Vec<(u32, u64)>,
    /// The adapter the window draws on, as its LUID's high and low parts:
    /// video decodes there, into textures the window opens.
    #[cfg(windows)]
    pub adapter: Option<(i32, u32)>,
}

static DISPLAY: Mutex<Option<Display>> = Mutex::new(None);

/// Records what the window draws with; the window calls it as its renderer
/// starts, and again if it changes.
pub fn set(display: Display) {
    *DISPLAY.lock().unwrap_or_else(PoisonError::into_inner) = Some(display);
}

/// What the window draws with, once it has said.
pub fn get() -> Option<Display> {
    DISPLAY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Why video can't run one way here, for the UI to say. The window words
/// each one; see `icebreak-rune-calls`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// The window draws on the CPU.
    NeedsGpuRenderer,
    /// The GPU doesn't do H264 this way in hardware, so no peer can be
    /// reached.
    NoHardware(Direction),
    /// The GPU doesn't do this one codec this way; the call goes on, but
    /// this stream can't play.
    NoHardwareFor(VideoCodec, Direction),
}

/// Why `direction` can't run with this renderer and GPU, if it can't: the
/// CPU renderer first, then a GPU without H264.
pub fn unavailable(
    display: Option<&Display>,
    capabilities: &Capabilities,
    direction: Direction,
) -> Option<Unavailable> {
    if !display.is_some_and(|display| display.gpu) {
        return Some(Unavailable::NeedsGpuRenderer);
    }
    (!capabilities.video(direction)).then_some(Unavailable::NoHardware(direction))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Support;

    #[test]
    fn says_why_video_is_off() {
        let cpu = Display::default();
        let gpu = Display {
            gpu: true,
            ..Display::default()
        };
        let none = Capabilities::default();
        let h264 = Capabilities {
            h264: Support {
                decode: true,
                encode: false,
            },
            ..Capabilities::default()
        };
        assert_eq!(
            unavailable(Some(&cpu), &h264, Direction::Decode),
            Some(Unavailable::NeedsGpuRenderer)
        );
        assert_eq!(
            unavailable(None, &h264, Direction::Decode),
            Some(Unavailable::NeedsGpuRenderer)
        );
        assert_eq!(
            unavailable(Some(&gpu), &none, Direction::Decode),
            Some(Unavailable::NoHardware(Direction::Decode))
        );
        assert_eq!(unavailable(Some(&gpu), &h264, Direction::Decode), None);
        assert_eq!(
            unavailable(Some(&gpu), &h264, Direction::Encode),
            Some(Unavailable::NoHardware(Direction::Encode))
        );
    }
}
