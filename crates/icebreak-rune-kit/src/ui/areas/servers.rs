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
    /// What's typed into the sign-in screen.
    pub sign_in: crate::ui::signin::Fields,
    pub invite_open: bool,
    /// The choices for a new link are open, and the search for a friend.
    pub invite_edit: bool,
    pub invite_query: TextEdit,
    /// The tags picked in the thread-tags dialog, while it's open.
    pub tags: Vec<String>,
    pub tags_open: bool,
    /// Edit Group's name field, and what the core was told of it.
    pub group_name: TextEdit,
    pub told_group_name: String,
    pub group_open: bool,
    /// Folder Settings' name field and colour, none for the default.
    pub folder_name: TextEdit,
    pub folder_color: Option<u32>,
    pub folder_open: bool,
    /// What's typed and picked for a new scheduled event, while its dialog
    /// is open.
    pub event: Option<EventForm>,
}

/// A new scheduled event as it's being written.
pub struct EventForm {
    /// Somewhere else rather than in a channel, and which channel.
    pub elsewhere: bool,
    pub channel: usize,
    pub name: TextEdit,
    pub about: TextEdit,
    pub place: TextEdit,
    /// The day and the time it starts and ends.
    pub starts: [TextEdit; 2],
    pub ends: [TextEdit; 2],
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            invite_age: 0,
            invite_uses: 0,
            invite_copied: None,
            react_item: None,
            sign_in: Default::default(),
            invite_open: false,
            invite_edit: false,
            invite_query: TextEdit::new(""),
            tags: Vec::new(),
            tags_open: false,
            group_name: TextEdit::new(""),
            told_group_name: String::new(),
            group_open: false,
            folder_name: TextEdit::new(""),
            folder_color: None,
            folder_open: false,
            event: None,
        }
    }
}
