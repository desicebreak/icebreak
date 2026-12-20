//! State the window keeps between frames for `view/profile_full`.

use crate::view::profile_look::Tab;
use rune::TextEdit;
use std::collections::HashSet;

/// What the full profile keeps between frames.
#[derive(Default)]
pub struct FullUi {
    /// The tab shown; the profile's first while none was chosen.
    pub tab: Option<Tab>,
    /// The Mutual Friends search.
    pub search: TextEdit,
    /// The board's widgets showing all their games.
    pub expanded: HashSet<usize>,
    /// The card's More actions are open.
    pub more: bool,
    /// The profile and tab whose Discord data was asked for.
    pub asked: Option<(String, Tab)>,
}
