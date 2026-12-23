//! State the window keeps between frames for `area/rail`.

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    pub model: crate::rail::Model,
    /// Where the dragged tile would land: the tile and, as `FileServer`
    /// says it, before (`Some(true)`), after (`Some(false)`) or into it.
    pub over: Option<(String, Option<bool>)>,
    /// Where the pointer lifted the dragged tile.
    pub lifted: Option<[f32; 2]>,
    /// The revision of the preferences the plain folder icons were read at.
    pub read_at: Option<u64>,
    pub plain: bool,
    pub started: bool,
}
