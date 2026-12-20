//! State the window keeps between frames for `view/media_menu`.

/// The attachment a menu is about, and where it opened.
#[derive(Clone)]
pub struct Menu {
    pub item: String,
    pub index: usize,
    pub at: (f32, f32),
    pub video: bool,
}
