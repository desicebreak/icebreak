use super::*;

/// `media.get`: the bytes of an attachment, an avatar or an emoji Icebreak already
/// keeps, by its address.
///
/// The answer is `{ "bytes": 1234, "bytes_base64": "…" }`: the length, so a
/// plugin can decide before decoding, and the bytes, base64 because a frame's
/// payload is JSON. A picture larger than one frame is refused and never cut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaGet {
    pub url: String,
}

/// `ui.set_slot`: a widget tree to draw in one of the interface's slots.
///
/// `slot` is one of `banner`, `toast`, `composer`, `message.actions` or
/// `dialog`. `tree` is the widget tree the interface draws: rows of cells,
/// which `docs/plugins/interface.md` describes. It is untyped here because
/// the crate that checks it is the parent's. `part` is which of the names the
/// manifest's `parts` gives this slot the tree is drawn as; left out, it is the
/// first, or none when the manifest names none.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetSlot {
    pub slot: String,
    pub tree: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// For `profile.badges` and `profile.section`: whose profile the tree is
    /// for, as `profile_open` named them. Each person keeps their own drawing
    /// (the last [`SetSlot::PEOPLE`] people per plugin and slot); without it
    /// the tree is the plugin's drawing for every profile with none of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
}

impl SetSlot {
    /// How many people's profile drawings one plugin keeps in a slot.
    pub const PEOPLE: usize = 32;
}

/// `ui.mark_row`: what a plugin puts on one row of the channel list, or on
/// someone's row under a voice channel when `person` is given. Each badge is
/// a member badge's shape (`text`, `tone`, `look`, `icon`, `colour`,
/// `text_colour`); `tooltip` shows while the pointer rests on the row;
/// `hidden` keeps the row out of the list; `buttons` are icon buttons shown on
/// the row while the pointer is on it. A DM's row on the DM home is a room's
/// row too, and `order` sorts it there, lowest first, before the DMs no plugin
/// orders (it needs `ui.modify`). `name` shows in place of the room's or a
/// category's name in the list (`ui.modify`), and `line` is the plugin's own
/// words under a DM's name, in place of what the person is up to. `colour`
/// (`#rrggbb`, `ui.modify`) is the colour the row's or a category's name is
/// drawn in; `muted` draws the row as a muted channel's, faded; `section`
/// (`ui.modify`) groups a DM's row under a heading of that name on the DM
/// home, as PinDMs' categories. A row marked with nothing at all takes the
/// plugin's mark away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkRow {
    pub room: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub badges: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<RowButton>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    /// The colour the section's heading is drawn in, `#rrggbb`, as PinDMs
    /// shows a category's name in its colour; the first mark that names one
    /// for a section wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_colour: Option<String>,
}

impl MarkRow {
    /// The longest name, in characters, as Discord's channel names.
    pub const NAME_CHARS: usize = 100;
    /// The longest section heading on the DM home, in characters.
    pub const SECTION_CHARS: usize = 32;
    /// The longest line under a DM's name, in characters.
    pub const LINE_CHARS: usize = 128;
    /// How many badges one plugin puts on one row.
    pub const BADGES: usize = 3;
    /// How many buttons one plugin puts on one row: a row is a line, and its
    /// name keeps the room.
    pub const BUTTONS: usize = 3;
    /// The longest tooltip, in characters.
    pub const TOOLTIP_CHARS: usize = 200;
    /// The most lines a tooltip runs to.
    pub const TOOLTIP_LINES: usize = 4;
    /// The longest button label, in characters (its tooltip).
    pub const LABEL_CHARS: usize = 40;
    /// The longest id a button may have.
    pub const ID_BYTES: usize = 128;
}

/// A button on a marked row: an icon from the kit's set, and the words its
/// tooltip says. Pressing it reaches the plugin as a `widget` input from the
/// `channel.rows` slot with this `id`, the row's room as its `subject` and,
/// on a voice person's row, the person as its `value`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowButton {
    pub id: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub label: String,
}

/// `ui.clear_rows`: everything the plugin marked, or what it marked on one
/// room's row and the people under it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClearRows {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
}

/// `ui.set_slot` and `ui.clear_slot`'s answer: whether the interface drew
/// the tree, and, for what it can't draw, the sentence saying why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotDrawn {
    pub drawn: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl SlotDrawn {
    /// The interface drew it.
    pub fn yes() -> Self {
        Self {
            drawn: true,
            reason: None,
        }
    }

    /// It didn't, and this is why, in words a plugin's author can read.
    pub fn no(reason: impl Into<String>) -> Self {
        Self {
            drawn: false,
            reason: Some(reason.into()),
        }
    }
}

/// `ui.clear_slot`: the slot to empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClearSlot {
    pub slot: String,
    /// For a profile slot: only that person's drawing goes; without it, all
    /// of the plugin's in the slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
}

/// `ui.notice` and `ui.toast`.
///
/// A notice is a line for the person, drawn as Icebreak's own notices are, a
/// strip over the conversation, its plugin named on hover; `text` is markdown.
///
/// A toast is a small card of its own floating in a corner of the window,
/// over it, never pushing anything: each `ui.toast` adds one (or, with a
/// `key` already showing, changes that one in place), several stack, and
/// each goes on its own after the time the person chose (in Settings,
/// Plugins, Advanced, Toasts), the clock held while the pointer is on them. `text`
/// is plain text, its first lines shown. `title` (a person's name, say) is
/// bold over it, `from` small and muted between, `avatar` or `person` the
/// picture beside it. Without a `from`, a toast that names a `room` says
/// where that is (the server and `#channel`, or the DM).
///
/// A toast also takes `room`, `message` and `id`, as `notify.send` does: a
/// click on it opens `room` (at `message`, when given), closes the toast,
/// counts as the person's gesture for the plugin and hands it a `clicked`
/// input with `id`. A notice takes none of the toast's fields.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    /// One of Icebreak's icons by name (`ui::ICONS`), which leads the line
    /// in the notice mark's place; an unknown name is left out. A toast with
    /// an `avatar` or a `person` shows the picture instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// A toast's bold first line: who or what it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// A toast's small muted line under the title: where it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// A toast's picture, round: an `https://` address (a Discord avatar
    /// `people.get` gave, say) or one of the plugin's own assets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// A person a toast is about, by id: their avatar, and their name as the
    /// title, when the toast gives none, as Icebreak knows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    /// The message in `room` a click on a toast jumps to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// How long a toast shows, in milliseconds, in place of the person's
    /// choice; at most [`Line::LONGEST_MS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// A toast that stays until the person closes it (or the plugin takes
    /// it back with `ui.clear_slot("toast")`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sticky: bool,
    /// A toast's own name: a `ui.toast` with the key of one still showing
    /// changes that one rather than adding another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl Line {
    /// The longest a toast's own `timeout_ms` may keep it: a minute.
    pub const LONGEST_MS: u64 = 60_000;

    /// Whether it asks for any of a toast's own fields, which a notice
    /// doesn't take.
    pub fn toast_only(&self) -> bool {
        self.title.is_some()
            || self.from.is_some()
            || self.avatar.is_some()
            || self.person.is_some()
            || self.message.is_some()
            || self.timeout_ms.is_some()
            || self.sticky
            || self.key.is_some()
    }
}

/// `ui.open_dialog`: a widget tree to ask the person something with; the
/// first row, when it is a title or a heading alone, is what the dialog is
/// titled, beside its close button; else it takes the plugin's name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenDialog {
    pub tree: Value,
    /// What the dialog is about, which each widget input from it names as
    /// its `subject`: the message or person a menu row asked about, say.
    /// The open conversation when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// A dialog the person can't close: no close button, and Escape and a
    /// click outside do nothing, until the plugin takes it back
    /// (`ui.clear_slot` on `dialog`) or is turned off. Needs `ui.lock`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lock: bool,
}

/// `app.version` and `app.locale`'s answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    pub version: String,
    /// A language tag, such as `en-GB`.
    pub locale: String,
    /// `light` or `dark`.
    pub theme_mode: String,
    /// The system's time zone, as IANA names it (`Europe/London`), when the
    /// system says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    /// Minutes east of UTC now, daylight saving included: what a plugin adds
    /// to UTC for the person's local time.
    #[serde(default)]
    pub utc_offset_minutes: i32,
}

/// `account.me`'s answer: the account this Icebreak is signed in as.
///
/// It carries no token and no email: what a plugin may know about the person
/// is what every other surface shows of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountView {
    /// The user id on the account's network.
    pub id: String,
    /// The name it shows, which is its display name here.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// A `discord://` or `matrix://` reference, as [`crate::event::PersonView`]
    /// names one; never an authenticated address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// `online`, `idle`, `dnd` or `invisible`, when the network says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Whether this device is trusted, which is a thing only the person and
    /// Icebreak know; a plugin is told so it can say "this device" honestly.
    #[serde(default)]
    pub trusted: bool,
}

/// `rooms.get` and `messages.*`: which room, by the id the sidebar uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomGet {
    pub room: String,
}

/// `rooms.list`: every room the account can see, newest activity first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomsList {
    /// How many to answer with; the runtime's own cap applies on top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// `messages.get`: one message of a room.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageGet {
    pub room: String,
    pub message: String,
}

/// `messages.history`: a page of a room's timeline, oldest first, as the
/// timeline orders it: the newest message of the page is its last. The page
/// is the newest `limit` messages before `before` (or the newest of all).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageHistory {
    pub room: String,
    /// The message to stop before; the newest page when it is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// The message to start after, for a page going forward in time from
    /// it: `"0"` reads the conversation's first messages. Asked of Discord,
    /// never of the timeline on screen; not with `before`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// `people.badges`: a person's Discord badges, in a server's profile or
/// none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeopleBadges {
    pub person: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

/// `people.profile`'s answer: a person's profile as Discord's client shows
/// it, in a server or outside any.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileView {
    pub id: String,
    pub name: String,
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner: Option<String>,
    /// The banner's colour when it has no picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<u32>,
    /// The profile's two theme colours, its gradient, when Nitro set them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_colours: Option<[u32; 2]>,
    /// When the account was made, Unix milliseconds.
    pub created_ms: u64,
    /// When they joined this server, Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joined_ms: Option<u64>,
    /// When they became this account's friend, Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend_since_ms: Option<u64>,
    /// Their roles in this server, by name, highest first.
    #[serde(default)]
    pub role_names: Vec<String>,
    #[serde(default)]
    pub mutual_servers: Vec<MutualServerView>,
    #[serde(default)]
    pub mutual_friends: Vec<RelationView>,
    #[serde(default)]
    pub connections: Vec<ConnectionView>,
    /// What they're doing, as the open member list has it.
    #[serde(default)]
    pub activities: Vec<ActivityView>,
}

/// A server this account and the person are both in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutualServerView {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nick: Option<String>,
}

/// An account on another service the profile shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionView {
    pub kind: String,
    pub name: String,
    pub verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// One thing a person is doing. Discord sends other people's buttons as
/// labels only, never their addresses.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityView {
    /// `playing`, `streaming`, `listening`, `watching`, `competing` or `hang`.
    pub kind: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    /// A stream's address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// What its title opens, where Discord's client has one: a Spotify
    /// song's page (`https://open.spotify.com/track/<id>`). Discord never
    /// sends other people's activity buttons' addresses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub large_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_id: Option<String>,
}
