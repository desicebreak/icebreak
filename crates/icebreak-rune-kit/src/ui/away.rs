//! State the window keeps between frames for `away`.

#[derive(Default)]
pub struct Away {
    pub inactive: bool,
    pub since: u64,
    pub next_check: Option<f64>,
    /// The desktop's own reading, where Rune has none.
    pub fallback: crate::idle::Fallback,
}
