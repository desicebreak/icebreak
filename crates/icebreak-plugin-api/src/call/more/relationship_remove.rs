use super::*;

/// `relationships.remove`: ends a friendship, ignores a request to the
/// account or cancels one it sent; with `relationships.write` and a click.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationshipRemove {
    pub person: String,
}

/// `channels.create`: a new channel in a server, as Create Channel makes
/// one: `kind` `text`, `voice`, `category`, `announcement`, `stage` or
/// `forum`, in the category `parent`, with `overwrites` as
/// [`OverwriteView`]s. With `servers.manage` and a click; Discord's Manage
/// Channels decides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelCreate {
    pub server: String,
    pub name: String,
    #[serde(default = "text_kind")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overwrites: Vec<OverwriteView>,
}

pub(super) fn text_kind() -> String {
    "text".to_owned()
}

/// `channels.delete`: deletes a server channel or category, with
/// `servers.manage` and a click.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelDelete {
    pub room: String,
}

/// `invites.create`: an invite to a channel, as Invite People makes one:
/// `max_age` seconds (0 never ends), `max_uses` (0 for any), `temporary`
/// membership. With `servers.manage` and a click; answered with its code.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InviteCreate {
    pub room: String,
    #[serde(default = "a_week")]
    pub max_age: u32,
    #[serde(default)]
    pub max_uses: u32,
    #[serde(default)]
    pub temporary: bool,
}

pub(super) fn a_week() -> u32 {
    604_800
}

/// `invites.get`: what an invite code leads to, as its embed shows: the
/// server, the channel, who made it and when it ends. With `servers.read`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InviteGet {
    pub code: String,
}

/// `servers.set_invites_disabled`: pauses a server's invites for good, or
/// lets them in again, as the `INVITES_DISABLED` feature; with
/// `servers.manage` and a click.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvitesDisabled {
    pub server: String,
    pub disabled: bool,
}

/// `voice.set_camera`: this account's camera on or off in the call it is in,
/// with `voice.control`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetCamera {
    pub on: bool,
}

/// `voice.go_live`: shares a screen, a window or a camera in the call, with
/// `voice.control`: `resolution` `480`, `720`, `1080`, `1440` or `source`,
/// `fps` from 1 to 120, as the encoder takes them; `source` what to share
/// and `audio` the share's sound, `all`, `off` or `window` (the shared
/// window's program's). Left out, what the person chose last: the screen or
/// window picked last, in a Wayland session what the system's dialog picks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoLive {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ShareSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,
}

/// What `voice.go_live` shares: a `kind`, `screen`, `window` or `camera`,
/// and which one, by the `id` Go Live's menu lists it with or a `name` its
/// title (a window's, or its program's) or a camera's name contains, any
/// case. A screen with neither is the whole screen; a camera with neither
/// the first. In a Wayland session the system's dialog picks a screen or
/// window, whatever is named.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareSource {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl ShareSource {
    /// The kinds a source is.
    pub const KINDS: [&'static str; 3] = ["screen", "window", "camera"];
    /// The audio a share may carry.
    pub const AUDIO: [&'static str; 3] = ["all", "off", "window"];
}

/// `voice.hide_video`, with `voice.control`: other people's cameras in the
/// call stop showing, and stop coming, while the plugin runs: everyone's with
/// `all`, or those of the `people` listed by their ids. Each call takes the
/// place of the plugin's last; `{}` shows them again. This account's own
/// camera and screen shares stay as they are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceHideVideo {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
}

impl VoiceHideVideo {
    /// The most people one plugin hides by name.
    pub const MAX_PEOPLE: usize = 256;
}

/// `composer.reply_ping`, with `messages.intercept`: the reply bar's @ in
/// `room` on (`ping`, the reply pings the person it answers) or off, as a
/// click on it sets it, for the reply being written there. Answers `true`,
/// or `false` when no reply is being written there.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComposerReplyPing {
    pub room: String,
    pub ping: bool,
}

/// `people.platforms`, with `people.read`: where each person is signed in
/// (desktop, mobile, web or a console), as the last presence Discord sent
/// about them said, answered later as `[{ id, platforms: { desktop?: status,
/// mobile?, web?, embedded?, vr? } }]`; someone no presence named answers `{}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeoplePlatforms {
    /// Person ids, bare or `discord:<id>`, at most [`PeoplePlatforms::MOST`].
    pub people: Vec<String>,
}

impl PeoplePlatforms {
    /// People asked about at once: a member list's screenful and more.
    pub const MOST: usize = 200;
}

/// `ui.link_options`, with `ui.modify`: how links open while the plugin
/// runs. `ask_masked: false` opens a masked link (words that aren't its
/// address) at once rather than asking first, as Vencord's AlwaysTrust does;
/// `{}` takes the plugin's ask back. Answers `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiLinkOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask_masked: Option<bool>,
}

/// `voice.decline`, with `voice.control`: declines the call ringing this
/// account in `room` (a DM or group DM, as `call_incoming` named it), as the
/// Decline button does; the room's call goes on for the others. Answers
/// `true`, or an error when nothing rings there.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceDecline {
    pub room: String,
}

/// `voice.ignore_call`, with `voice.control`: with `ignore` (the default), a
/// call in `room` neither rings nor notifies on this device while Icebreak
/// runs (the room still shows the call, and `call_incoming` is still told,
/// so the plugin may decline it); `false` takes it back. The list is the
/// plugin's to keep across runs. Answers `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceIgnoreCall {
    pub room: String,
    #[serde(default = "yes", skip_serializing_if = "std::ops::Not::not")]
    pub ignore: bool,
}

/// `ui.open_page`: opens one of Icebreak's own pages, as a click on it does.
/// `page` is one of [`Self::PAGES`], or `settings/<section>` with a section
/// of [`Self::SETTINGS`]. Behind a click, as `discord.open_room` is; a plugin
/// with `startup.open` opens one page once as Icebreak starts (what
/// StartUpPage does). Answers `true`. Icebreak has no Discover, Shop or Quests
/// page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiOpenPage {
    pub page: String,
}

impl UiOpenPage {
    /// The pages: the friends list, friend and message requests, the DM home,
    /// Favorites, and Settings on its first section.
    pub const PAGES: [&str; 5] = ["friends", "requests", "dms", "favorites", "settings"];
    /// Settings' sections, for `settings/<section>`.
    pub const SETTINGS: [&str; 14] = [
        "account",
        "voice",
        "messages",
        "accessibility",
        "notifications",
        "discord",
        "sounds",
        "advanced",
        "appearance",
        "themes",
        "games",
        "keybinds",
        "plugins",
        "about",
    ];

    /// The Settings section it names, if it names one: `settings` is the
    /// first, `settings/<section>` that one.
    pub fn settings_section(&self) -> Option<&str> {
        match self.page.as_str() {
            "settings" => Some(Self::SETTINGS[0]),
            page => page
                .strip_prefix("settings/")
                .filter(|section| Self::SETTINGS.contains(section)),
        }
    }

    /// Whether `page` is one Icebreak has.
    pub fn known(&self) -> bool {
        self.page == "favourites"
            || Self::PAGES.contains(&self.page.as_str())
            || self.settings_section().is_some()
    }
}

/// `privacy.request`: the plugin's say in streamer mode while it runs.
/// `on: true` holds it on (as a capture app running does), with
/// `ui.modify`; `on: false` keeps it off even while the screen is shared or
/// other plugins hold it on, with `privacy.override` (the person's own
/// switch still wins); `{}` or `on: null` takes the plugin's say back. A
/// stopped plugin's say goes with it. `reason` is what Settings shows as
/// why (at most [`PrivacyRequest::REASON`] characters). Answers `true`;
/// the window takes the say up as it next draws, and `privacy_change`
/// tells what came of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivacyRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl PrivacyRequest {
    /// The longest reason kept, in characters; longer is cut.
    pub const REASON: usize = 120;
}

/// `privacy.state`, no capability: whether streamer mode is on, why
/// (`hand`, `sharing`, `capture_app`, `plugin`), the level each covered
/// surface has (1 Soft, 2 Strong, 3 Hidden, 4 Redacted; a surface it
/// leaves alone is absent), and whether sounds and notifications are
/// silenced. The same object `privacy_change` carries. Takes `{}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivacyState {}

/// `ui.hide_parts`, with `ui.modify`: the parts of the window the plugin
/// hides while it runs, by the ids a manifest's `ui.parts.hide` takes
/// (`composer.gif`, `composer.sticker`, `composer.emoji`, `composer.plus`,
/// `timeline.typing`, `sidebar.banner`, `message.actions.reply`,
/// `message.actions.react`, `message.actions.more`, and the window's panes
/// `rail`, `sidebar`, `header`, `account.panel`), in place of its last list;
/// `{}` or an empty list shows them again, as the plugin stopping does. Answers `true`; an id that isn't a part, or one no plugin may hide,
/// is an error naming it, and nothing changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiHideParts {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
}

impl UiHideParts {
    /// The most parts one call names: more than the window has.
    pub const MAX_PARTS: usize = 64;
}

/// `ui.set_colors`, with `ui.modify`: the theme's colours by token, as a
/// manifest's `ui.colors` writes them (`#rgb`, `#rrggbb` or `#rrggbbaa`),
/// laid over the person's theme while the plugin runs, in place of its last;
/// `{}` takes them back. A colour that would leave text hard to read is left
/// out as a manifest's is, and the screens no plugin may restyle keep the
/// person's own. Answers `true`; a token Icebreak has no colour by, a locked
/// one (the danger tones) or a value that isn't a colour is an error naming
/// it, and nothing changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiSetColors {
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub colors: std::collections::BTreeMap<String, String>,
}

/// `ui.colors`, with no capability: the person's theme's colours by token,
/// each `#rrggbb` (`#rrggbbaa` when it has an alpha), as the theme has them
/// without any plugin's over it, so a plugin derives its own from them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiColors {}

/// `presence.idle_options`, with `presence.write`: how the account goes
/// idle while the plugin runs, as Vencord's CustomIdle has it.
/// `after_minutes` is how long after the person's last input Discord shows
/// them idle (Discord's client: 10; `0` never shows idle; left out keeps
/// Icebreak's), and `stay` keeps them shown idle once they're back until the
/// plugin calls `presence.wake` (or its options go). `{}` takes the options
/// back. Answers `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresenceIdleOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stay: bool,
}

impl PresenceIdleOptions {
    /// The longest a plugin may put off idle: a day, as a number that no
    /// longer means anything.
    pub const MAX_MINUTES: u32 = 24 * 60;
}

/// `presence.wake`, with `presence.write`: the account stops showing idle
/// as `presence.idle_options`'s `stay` kept it, and shows as the window
/// sees the person. Answers `true` (also when nothing was kept).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresenceWake {}

/// `ui.set_tabs`, with `ui.modify`: the tab strip a plugin keeps over the
/// conversation (or under it), as a browser's tabs. The window draws it in
/// Icebreak's own look, scrolls it when the tabs outgrow the window, and tells
/// the plugin what the person does with it: `tab_select` (a click, or a
/// bookmark's), `tab_close` (its close button or a middle click),
/// `tab_reorder` (a drag) and `tab_add` (the plus button), each an input of
/// the plugin's own; a tab's right-click menu takes the plugin's rows on the
/// `tab` menu target. One plugin's strip shows at a time, the first to set
/// one. A tab that names a `room` takes the room's own icon, unread dot and
/// mention count unless the plugin gives its own, and a click on it opens the
/// room too unless `opens_rooms` is false. The strip is the plugin's until
/// `ui.clear_tabs` or the plugin stops. Answers `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiSetTabs {
    #[serde(default)]
    pub tabs: Vec<TabView>,
    /// A second, lower row of smaller pills under the tabs; none hides it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bookmarks: Vec<TabView>,
    /// `top`, over the conversation's header (the default), or `bottom`,
    /// under its composer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
    /// A plus button after the tabs, whose click is `tab_add`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_button: Option<bool>,
    /// Close buttons on the tabs; on unless turned off (a middle click still
    /// closes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_buttons: Option<bool>,
    /// Number badges on the first nine tabs, for keybinds: `left` of the
    /// icon, `right` after the words, or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbers: Option<String>,
    /// A click on a tab that names a room opens the room (the default);
    /// false leaves the opening to the plugin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens_rooms: Option<bool>,
    /// How wide a tab is, in percent of Icebreak's own width (50 to 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_percent: Option<u16>,
}

impl UiSetTabs {
    /// The most tabs, and bookmarks, one strip takes: a wider strip scrolls
    /// past any screen, and a plugin that opens tabs in a loop stops here.
    pub const MOST: usize = 64;
    /// The positions the strip takes.
    pub const POSITIONS: [&str; 2] = ["top", "bottom"];
    /// Where the number badges go.
    pub const NUMBERS: [&str; 3] = ["none", "left", "right"];
    /// How wide a tab may be made, in percent.
    pub const WIDTH_PERCENT: std::ops::RangeInclusive<u16> = 50..=200;
}

/// One tab, or one bookmark, of a plugin's strip. `id` is the plugin's own
/// (what its inputs name); `label` is the words on it; `room` the
/// conversation it stands for, whose icon, unread dot and mention count the
/// window draws unless `icon`, `unread` or `mentions` say otherwise; `icon`
/// one of the kit's icons or a picture's address (`https://`, from the
/// plugin's `images.web` hosts or Discord's CDN); `compact` draws the icon
/// alone; `active` lights it as the open tab; `closable` false leaves its
/// close button out; `tooltip` is what shows on hover, else the label.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabView {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mentions: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub compact: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    /// A tab's own colour for its words or dot, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
}

impl TabView {
    /// The longest id, in bytes.
    pub const ID_BYTES: usize = 128;
    /// The longest label, in characters: a tab is a line.
    pub const LABEL_CHARS: usize = 64;
    /// The longest tooltip, in characters.
    pub const TOOLTIP_CHARS: usize = 200;
}
