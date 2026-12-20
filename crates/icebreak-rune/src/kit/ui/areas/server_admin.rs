//! State the window keeps between frames for `area/server_admin`.

use icebreak_core::application::Navigation;
use rune::TextEdit;
use std::collections::HashSet;

/// What this area keeps between frames.
pub struct Ui {
    /// The DM list's filter, which goes when the rail goes elsewhere.
    pub filter: TextEdit,
    /// A channel or category being dragged in the sidebar.
    pub arranging: Option<crate::view::arrange::Arranging>,
    pub filtered_in: Option<Navigation>,
    /// The servers whose list shows all their voice channels, by id.
    pub voice_all: HashSet<String>,
    /// The open server's Events list shows under its row.
    pub events_open: bool,
    /// The open server's Server Boosts dialog shows.
    pub boosts_open: bool,
    /// The member list's Activity panel shows all its cards.
    pub activity_open: bool,
    /// Seconds left of the warning before a backup code, and which
    /// prompt's warning that counts, by its id and when it showed.
    pub mfa_left: u32,
    /// The open verification form's text answers, and what the core was told.
    pub answers: Vec<TextEdit>,
    pub answers_told: Vec<String>,
    /// Peeking at a room with Alt held.
    pub peek: crate::view::peek::Peeking,
    pub mfa_wait: Option<(u64, f64)>,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            filter: TextEdit::new(""),
            filtered_in: None,
            voice_all: HashSet::new(),
            events_open: false,
            boosts_open: false,
            activity_open: false,
            mfa_left: 0,
            answers: Vec::new(),
            answers_told: Vec::new(),
            peek: Default::default(),
            arranging: None,
            mfa_wait: None,
        }
    }
}
