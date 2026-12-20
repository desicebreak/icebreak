//! State the window keeps between frames for `view/message_keys`.

/// Where the keys are in the messages.
#[derive(Default)]
pub struct Keys {
    /// The message stepped on.
    pub item: Option<String>,
    /// Where its row is, for the menu to open at.
    pub at: (f32, f32),
    /// How many rows the list shows, for Page Up and Down.
    pub page: usize,
}

impl crate::window::Window {
    /// Keeps `page` as the list reports its rows.
    pub fn note_page(&mut self, rows: usize) {
        self.areas.messages.keys.page = rows;
    }
}
