//! State the window keeps between frames for `area/display`.

use crate::placement::Placement;
use crate::ui::theme_run::Run;
use crate::zoom::Zoom;
use std::cell::Cell;
use std::time::Instant;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    pub zoom: Zoom,
    pub theme: Run,
    /// The place waiting to be kept, and when.
    pub keeping: Option<(Instant, Placement)>,
    /// Rune told the window's place: where it doesn't (Wayland), the size
    /// the view was laid out in is what's kept.
    pub placed: bool,
    pub seen: Seen,
}

/// What the view saw of the window as it was laid out.
#[derive(Default)]
pub struct Seen {
    /// Physical pixels to each point, the zoom left out.
    pub scale: Cell<f64>,
    /// The zoom the view last asked for, text size included.
    pub zoom: Cell<Option<f32>>,
    pub maximized: Cell<bool>,
}
