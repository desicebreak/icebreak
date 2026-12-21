//! State the window keeps between frames for `view/chrome/emoji_suggest`, `view/chrome/tag_card`.

use icebreak_model::emoji::Found;

/// The composer's `:name` word and what it suggests.
#[derive(Default)]
pub struct Suggest {
    /// Where the word starts, and what's typed of it after the colon.
    pub word: Option<(usize, String)>,
    /// The word Escape closed, by where it starts.
    pub dismissed: Option<usize>,
    pub found: Vec<Found>,
    /// Each one's picture address, for a custom emoji.
    pub pictures: Vec<Option<String>>,
    pub lit: usize,
}

impl Suggest {
    /// Whether the bar shows.
    pub fn shown(&self) -> bool {
        !self.found.is_empty()
    }

    pub fn clear(&mut self) {
        self.word = None;
        self.found.clear();
        self.pictures.clear();
        self.lit = 0;
    }
}

/// A tag opened: its server, its letters and its badge.
#[derive(Clone)]
pub struct Shown {
    pub server: String,
    pub text: String,
}
