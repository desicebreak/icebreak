//! State the window keeps between frames for `area/messages`.

use std::sync::Arc;

use crate::ui::media_menu;
use crate::ui::message_menu;
use rune::TextEdit;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The desktop row under the pointer and its three quick reactions.
    pub hovered: Option<(String, Arc<[crate::ui::message_quick::Quick]>)>,
    /// Shift is held: see [`crate::message_shift`].
    pub shift: bool,
    /// Something was typed since the pointer last moved over a message.
    pub typed: bool,
    /// Cached quick reactions for the currently selected room.
    pub quick_cache: Option<(String, Arc<[crate::ui::message_quick::Quick]>)>,
    /// The message menu, while it's open.
    pub menu: Option<message_menu::Menu>,
    /// The menu of a picture or video, while it's open.
    pub media: Option<media_menu::Menu>,
    /// The header bell's popover is open.
    pub bell: bool,
    /// The words selected in the timeline, which the message menu offers to copy.
    pub selected: Option<String>,
    /// The picture viewer's zoom.
    pub zoom: crate::ui::viewer_zoom::ViewerZoom,
    /// The day message times were last worked out for.
    pub day: crate::ui::times::Day,
    /// Where the keyboard is in the messages.
    pub keys: crate::ui::message_keys::Keys,
    /// Where the timeline is scrolled to.
    pub place: crate::ui::timeline_place::Place,
    /// Messages whose body measured taller than fifteen lines, which fold.
    pub long: std::collections::HashSet<String>,
    /// The report dialog's fields.
    pub report: crate::ui::report::Ui,
    /// The friend filter of the add-people dialog.
    pub people: TextEdit,
}
