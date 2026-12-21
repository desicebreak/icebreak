//! State the window keeps between frames for `view/forum`.

use rune::TextEdit;

/// UI state for the forum search box, the menus and the inline "New Post"
/// form.
pub struct ForumUi {
    pub search: TextEdit,
    pub told_search: String,
    pub post_title: TextEdit,
    pub post_body: TextEdit,
    pub post_room: Option<String>,
    pub told_title: String,
    pub told_body: String,
    /// The Sort & View menu, and the new post's tags menu, while open.
    pub sort_menu: bool,
    pub tags_menu: bool,
    pub guidelines_hidden: bool,
    /// What the forum's pictures were last asked for at.
    pub pictures_for: usize,
}

impl Default for ForumUi {
    fn default() -> Self {
        Self {
            search: TextEdit::new(""),
            told_search: String::new(),
            post_title: TextEdit::new(""),
            post_body: TextEdit::new(""),
            post_room: None,
            told_title: String::new(),
            told_body: String::new(),
            sort_menu: false,
            tags_menu: false,
            guidelines_hidden: false,
            pictures_for: usize::MAX,
        }
    }
}
