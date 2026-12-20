//! State the window keeps between frames for `area/servers`.

use rune::TextEdit;

/// What this area keeps between frames.
pub struct Ui {
    /// The invite dialog's next link (each an index into its list), and the
    /// link last copied, while it's open.
    pub invite_age: usize,
    pub invite_uses: usize,
    pub invite_copied: Option<String>,
    /// The message the picker is choosing a reaction for (a forum post's).
    pub react_item: Option<String>,
    /// Sign-in: Matrix's fields, and whether Discord's token field is open.
    pub matrix: crate::view::signin_matrix::Fields,
    pub token_open: bool,
    pub invite_open: bool,
    /// The tags picked in the thread-tags dialog, while it's open.
    pub tags: Vec<String>,
    pub tags_open: bool,
    /// Edit Group's name field, and what the core was told of it.
    pub group_name: TextEdit,
    pub told_group_name: String,
    pub group_open: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            invite_age: 0,
            invite_uses: 0,
            invite_copied: None,
            react_item: None,
            matrix: Default::default(),
            token_open: false,
            invite_open: false,
            tags: Vec::new(),
            tags_open: false,
            group_name: TextEdit::new(""),
            told_group_name: String::new(),
            group_open: false,
        }
    }
}
