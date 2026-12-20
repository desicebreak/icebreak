//! State the window keeps between frames for `view/channel_settings`.

use rune::TextEdit;

/// Window-local text fields while channel settings are open.
#[derive(Default)]
pub struct ChannelSettingsUi {
    pub room: Option<String>,
    pub name: TextEdit,
    pub told_name: String,
    pub topic: TextEdit,
    pub told_topic: String,
    pub add_query: TextEdit,
    pub told_add_query: String,
}
