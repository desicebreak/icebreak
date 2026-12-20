//! State the window keeps between frames for `view/servers`.

use icebreak_model::chat::ChannelKind;
use rune::TextEdit;

/// Window-local inputs for server and channel dialogs.
pub struct ServersUi {
    pub create_name: TextEdit,
    pub create_open: bool,
    pub told_create_name: String,
    pub join_input: TextEdit,
    pub join_open: bool,
    pub told_join_input: String,
    pub channel_name: TextEdit,
    pub channel_topic: TextEdit,
    pub channel_kind: ChannelKind,
    pub channel_open: bool,
    pub server_menu_open: bool,
}

impl Default for ServersUi {
    fn default() -> Self {
        Self {
            create_name: TextEdit::new(""),
            create_open: false,
            told_create_name: String::new(),
            join_input: TextEdit::new(""),
            join_open: false,
            told_join_input: String::new(),
            channel_name: TextEdit::new(""),
            channel_topic: TextEdit::new(""),
            channel_kind: ChannelKind::Text,
            channel_open: false,
            server_menu_open: false,
        }
    }
}
