//! State the window keeps between frames for `view/discover`.

use rune::TextEdit;

/// Window-local search field state for Server Discovery.
pub struct DiscoverUi {
    pub query: TextEdit,
    pub told_query: String,
}

impl Default for DiscoverUi {
    fn default() -> Self {
        Self {
            query: TextEdit::new(""),
            told_query: String::new(),
        }
    }
}
