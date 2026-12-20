//! State the window keeps between frames for `area/chrome`.

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The draft's formatting preview shows over the composer.
    pub preview: bool,
    pub labels: bool,
    /// Rooms of the Unreads tab folded to their header.
    pub folded: std::collections::HashSet<String>,
    /// Mark All as Read asks first.
    pub confirm_all: bool,
    /// A room whose notification settings show.
    pub bell: Option<String>,
    /// The Mentions tab's filter shows.
    pub filter_open: bool,
    /// A message whose embeds Remove All Embeds asks about.
    pub suppressing: Option<String>,
    /// Rooms marked read here, with their read mark then: they stay out of
    /// the Unreads tab until Discord's mark moves.
    pub read: std::collections::HashMap<String, Option<String>>,
    /// A server tag whose card shows.
    pub tag: Option<crate::view::chrome::tag_card::Shown>,
    /// The composer's `:name` word and the emoji it suggests.
    pub emoji: crate::view::chrome::emoji_suggest::Suggest,
    /// The link dialogs' server list and the address last copied.
    pub link: crate::view::link_dialogs::LinkUi,
}
