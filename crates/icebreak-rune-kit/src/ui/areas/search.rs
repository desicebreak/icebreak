//! State the window keeps between frames for `area/search`.

use crate::ui::search_filters;
use icebreak_model::chat::SearchSort;
use rune::TextEdit;
use std::collections::HashMap;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The popout shows: the box has the keys.
    pub open: bool,
    /// The popout steps aside until the box's words change.
    pub hidden: bool,
    /// The row lit, by its place among them all.
    pub lit: Option<usize>,
    /// The month a date filter's calendar shows, once changed.
    pub month: Option<(i32, u32)>,
    /// The Filters dialog, while it's open.
    pub filters: Option<search_filters::Filters>,
    /// What's typed in the dialog's open field.
    pub query: TextEdit,
    /// Each place's searches, newest first.
    pub history: HashMap<String, Vec<String>>,
    /// The box's words and focus last frame.
    pub told: String,
    pub was_focused: bool,
    /// A panel beside the conversation showed last frame.
    pub beside: bool,
    /// `history` was read from `layout.toml`.
    pub loaded: bool,
    /// The search last kept in `history`.
    pub recorded: Option<(String, String, SearchSort, u32)>,
}
