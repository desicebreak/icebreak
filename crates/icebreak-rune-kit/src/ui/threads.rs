//! State the window keeps between frames for `view/threads`.

use rune::TextEdit;

/// UI state for the beside thread composer, thread search, and new-thread form.
pub struct ThreadsUi {
    pub aside_composer: TextEdit,
    pub aside_room: Option<String>,
    pub told_aside_draft: String,
    pub search: TextEdit,
    pub new_name: TextEdit,
    pub new_body: TextEdit,
    pub new_room: Option<String>,
    pub told_new_name: String,
    pub told_new_body: String,
}

impl Default for ThreadsUi {
    fn default() -> Self {
        Self {
            aside_composer: TextEdit::new(""),
            aside_room: None,
            told_aside_draft: String::new(),
            search: TextEdit::new(""),
            new_name: TextEdit::new(""),
            new_body: TextEdit::new(""),
            new_room: None,
            told_new_name: String::new(),
            told_new_body: String::new(),
        }
    }
}
