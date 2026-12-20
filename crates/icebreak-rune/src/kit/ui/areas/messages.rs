//! State the window keeps between frames for `area/messages`.

use crate::view::media_menu;
use crate::view::message_menu;
use rune::TextEdit;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The message menu, while it's open.
    pub menu: Option<message_menu::Menu>,
    /// The menu of a picture or video, while it's open.
    pub media: Option<media_menu::Menu>,
    /// The header bell's popover is open.
    pub bell: bool,
    /// The words selected in the timeline, which the message menu offers to copy.
    pub selected: Option<String>,
    /// The picture viewer's zoom.
    pub zoom: crate::view::viewer_zoom::ViewerZoom,
    /// The day message times were last worked out for.
    pub day: crate::view::times::Day,
    /// Where the keyboard is in the messages.
    pub keys: crate::view::message_keys::Keys,
    /// Messages whose body measured taller than fifteen lines, which fold.
    pub long: std::collections::HashSet<String>,
    /// The friend filter of the add-people dialog.
    pub people: TextEdit,
}
