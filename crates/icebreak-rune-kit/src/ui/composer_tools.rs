//! State the window keeps between frames for `view/composer_tools`.

use rune::TextEdit;

/// Window-local inputs for Create Poll, New DM, and composer tool state.
pub struct ComposerToolsUi {
    pub poll_question: TextEdit,
    pub poll_answers: Vec<(u32, TextEdit)>,
    pub poll_open: bool,
    pub told_poll_question: String,
    pub told_poll_answers: Vec<(u32, String)>,
    pub new_dm_query: TextEdit,
    pub new_dm_open: bool,
    pub told_new_dm_query: String,
    pub told_mention: Option<(char, String)>,
    pub tools_open: bool,
    /// The apps launcher shows, and what its search holds.
    pub apps_open: bool,
    pub apps_query: TextEdit,
}

impl Default for ComposerToolsUi {
    fn default() -> Self {
        Self {
            poll_question: TextEdit::new(""),
            poll_answers: Vec::new(),
            poll_open: false,
            told_poll_question: String::new(),
            told_poll_answers: Vec::new(),
            new_dm_query: TextEdit::new(""),
            new_dm_open: false,
            told_new_dm_query: String::new(),
            told_mention: None,
            tools_open: false,
            apps_open: false,
            apps_query: TextEdit::new(""),
        }
    }
}
