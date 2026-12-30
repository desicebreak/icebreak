//! State the window keeps between frames for `view/peek`.

/// What peeking holds in the window.
#[derive(Default)]
pub struct Peeking {
    /// Alt alone is held.
    pub alt: bool,
    /// The sidebar row under the pointer.
    pub row: Option<String>,
    /// Where the pointer was as it came onto that row, which the cards' top
    /// follows; none until its next move says.
    pub at: Option<f32>,
    /// The room being peeked at, asked for or about to be.
    pub wanted: Option<String>,
    /// When it is asked for.
    pub due: Option<f64>,
    /// The room whose pictures were asked for.
    pub made_for: Option<String>,
    /// The place the pointer came onto, to load ahead of a click, and when.
    pub ahead: Option<(icebreak_app_state::Ahead, f64)>,
    /// The sidebar's rows on screen, whose likeliest conversations load.
    pub in_view: std::ops::Range<usize>,
    /// The row under the pointer changed since the peek last followed it.
    pub dirty: bool,
}
