// Those with typed payloads in this module.
pub const APP_VERSION: &str = "app.version";
pub const APP_LOCALE: &str = "app.locale";
pub const APP_THEME_MODE: &str = "app.theme_mode";
/// The time now, in Unix milliseconds: a guest has no clock of its own.
pub const APP_NOW: &str = "app.now";
pub const ACCOUNT_ME: &str = "account.me";
pub const ROOMS_SELECTED: &str = "rooms.selected";
pub const ROOMS_GET: &str = "rooms.get";
pub const ROOMS_LIST: &str = "rooms.list";
pub const MESSAGES_GET: &str = "messages.get";
pub const MESSAGES_HISTORY: &str = "messages.history";
pub const PEOPLE_GET: &str = "people.get";
pub const PEOPLE_MEMBER: &str = "people.member";
/// A person's Discord badges, as their profile shows them.
pub const PEOPLE_BADGES: &str = "people.badges";
/// How kept deleted messages are drawn.
pub const MESSAGES_RETAIN_STYLE: &str = "messages.retain_style";
/// A server's roles, emoji and stickers.
pub const SERVERS_DETAILS: &str = "servers.details";
/// The account's favourite GIFs.
pub const GIFS_FAVOURITES: &str = "gifs.favourites";
/// A picture from bytes the plugin holds, for its overlay's sprites.
pub const OVERLAY_PICTURE: &str = "overlay.picture";
pub const STORAGE_GET: &str = "storage.get";
pub const STORAGE_SET: &str = "storage.set";
pub const STORAGE_DELETE: &str = "storage.delete";
pub const STORAGE_LIST: &str = "storage.list";
pub const STORAGE_CLEAR: &str = "storage.clear";
pub const SETTINGS_GET: &str = "settings.get";
/// A key of the plugin's own settings file as it was saved, declared in
/// its manifest or not: what a renamed setting's old value is read with.
pub const SETTINGS_SAVED: &str = "settings.saved";
/// A person's whole profile.
pub const PEOPLE_PROFILE: &str = "people.profile";
/// The account's servers, with their names, icons and mutes.
pub const SERVERS_LIST: &str = "servers.list";
/// The rail's server list as Discord's settings keep it: each folder with
/// its name, colour and servers, and the servers outside one, in order.
pub const SERVERS_FOLDERS: &str = "servers.folders";
/// Write that list back whole, moved, renamed or recoloured:
/// `servers.arrange`.
pub const SERVERS_ARRANGE: &str = "servers.arrange";
/// The open conversation's member list.
pub const PEOPLE_MEMBERS: &str = "people.members";
/// The account's friends.
pub const PEOPLE_FRIENDS: &str = "people.friends";
/// Those the account blocked.
pub const PEOPLE_BLOCKED: &str = "people.blocked";
/// One of the plugin's own settings, written by the plugin.
pub const SETTINGS_SET: &str = "settings.set";
pub const SETTINGS_ON_CHANGE: &str = "settings.on_change";
pub const HTTP_FETCH: &str = "http.fetch";
/// A piece of a large answer's body, and letting it go.
pub const HTTP_READ: &str = "http.read";
pub const HTTP_RELEASE: &str = "http.release";
pub const TIMERS_AFTER: &str = "timers.after";
pub const TIMERS_EVERY: &str = "timers.every";
pub const TIMERS_CANCEL: &str = "timers.cancel";
pub const UI_SET_SLOT: &str = "ui.set_slot";
pub const UI_CLEAR_SLOT: &str = "ui.clear_slot";
pub const UI_NOTICE: &str = "ui.notice";
pub const UI_TOAST: &str = "ui.toast";
pub const UI_OPEN_DIALOG: &str = "ui.open_dialog";
/// Ask again what it draws under messages: decorations are asked for and
/// kept, and a plugin whose answer changed says so with this.
pub const UI_REDECORATE: &str = "ui.redecorate";
/// Ask again what badge it gives the people the member list shows
/// (`member.decorate`): its badges are kept and asked for once too.
pub const UI_REDECORATE_MEMBERS: &str = "ui.redecorate_members";
/// Mark a row of the channel list, or someone's row under a voice
/// channel: badges after its name, a tooltip, buttons, or hidden.
/// `channels.decorate`.
pub const UI_MARK_ROW: &str = "ui.mark_row";
/// Take back what it marked, on one room's rows or on all of them.
pub const UI_CLEAR_ROWS: &str = "ui.clear_rows";
/// Ask again how a person looks, or everyone: identities are kept too.
pub const IDENTITY_REFRESH: &str = "identity.refresh";
pub const MEDIA_GET: &str = "media.get";

// Named now, implemented with their capability.
pub const MESSAGES_SEND: &str = "messages.send";
pub const MESSAGES_EDIT: &str = "messages.edit";
pub const MESSAGES_DELETE: &str = "messages.delete";
pub const MESSAGES_REACT: &str = "messages.react";
pub const MESSAGES_JUMP_TO: &str = "messages.jump_to";
pub const COMPOSER_GET_DRAFT: &str = "composer.get_draft";
pub const COMPOSER_SET_DRAFT: &str = "composer.set_draft";
pub const COMPOSER_INSERT: &str = "composer.insert";
pub const PLUGIN_CALL: &str = "plugin.call";
pub const PLUGIN_PUBLISH: &str = "plugin.publish";
pub const PLUGIN_SUBSCRIBE: &str = "plugin.subscribe";
pub const NOTIFY_SEND: &str = "notify.send";
pub const CLIPBOARD_WRITE: &str = "clipboard.write";
pub const OPEN_URL: &str = "open.url";

// The curated actions of PLAN §17.2, and audio. Each wraps something
// Icebreak already does, so the token, the rate limiter and the person's
// own permissions stay here.
pub const DISCORD_SET_STATUS: &str = "discord.set_status";
pub const DISCORD_SET_CUSTOM_STATUS: &str = "discord.set_custom_status";
pub const DISCORD_SET_ACTIVITY: &str = "discord.set_activity";
pub const DISCORD_CLEAR_ACTIVITY: &str = "discord.clear_activity";
pub const DISCORD_MARK_READ: &str = "discord.mark_read";
pub const DISCORD_SET_MUTE: &str = "discord.set_mute";
pub const DISCORD_OPEN_ROOM: &str = "discord.open_room";
/// Open a person's full profile, behind a click.
pub const UI_OPEN_PROFILE: &str = "ui.open_profile";
/// Open a role in its server's settings, behind a click.
pub const UI_OPEN_ROLE_SETTINGS: &str = "ui.open_role_settings";
/// Show a Discord channel, thread or DM in the panel beside the open
/// conversation, where a thread opens, and keep it there while other
/// rooms show: split view. Behind a click.
pub const UI_OPEN_BESIDE: &str = "ui.open_beside";
/// Close what shows beside the conversation.
pub const UI_CLOSE_BESIDE: &str = "ui.close_beside";
/// Swap the room beside and the open one. Behind a click.
pub const UI_SWAP_BESIDE: &str = "ui.swap_beside";
pub const DISCORD_START_REPLY: &str = "discord.start_reply";
pub const DISCORD_START_EDIT: &str = "discord.start_edit";
pub const DISCORD_REACTORS: &str = "discord.reactors";
pub const DISCORD_PAUSE_INVITES: &str = "discord.pause_invites";
pub const DISCORD_ADD_EMOJI: &str = "discord.add_emoji";
pub const DISCORD_ADD_STICKER: &str = "discord.add_sticker";
/// What an invite to a Discord server shows before joining by it, by its
/// code or its link, answered once Discord has: `servers.read`.
pub const DISCORD_INVITE: &str = "discord.invite";
/// Moderate a server's member as the account: time out, kick, ban,
/// unban, give or take a role, mute, deafen, move or disconnect them in
/// voice. Discord's own permissions decide: `servers.manage`.
pub const DISCORD_MODERATE: &str = "discord.moderate";
/// Open an invite as a click on its link does: the server for a member,
/// else Icebreak's Join a Server dialog showing it. Behind a click.
pub const UI_OPEN_INVITE: &str = "ui.open_invite";
pub const AUDIO_PLAY: &str = "audio.play";
pub const AUDIO_SPEAK: &str = "audio.speak";

// Reads of the call, the save dialog, and the package's own assets.
pub const VOICE_STATE: &str = "voice.state";
// The person's own voice settings: read under `voice.read`, changed
// under `voice.control`, as the Voice & video page changes them.
pub const VOICE_SETTINGS: &str = "voice.settings";
pub const VOICE_SET: &str = "voice.set";
// Joining a voice channel's call, or a DM's, as a click on it does, and
// leaving the call: `voice.control`, behind a click.
pub const VOICE_JOIN: &str = "voice.join";
pub const VOICE_LEAVE: &str = "voice.leave";
pub const FILES_SAVE: &str = "files.save";
pub const FILES_OPEN: &str = "files.open";
pub const ASSETS_LIST: &str = "assets.list";
pub const ASSETS_GET: &str = "assets.get";

// The powerful tier: a folder, the network past the manifest's hosts, and
// a local endpoint. Each is behind its capability, the Advanced switch and
// a first-use dialog.
pub const FS_LIST: &str = "fs.list";
pub const FS_STAT: &str = "fs.stat";
pub const FS_READ: &str = "fs.read";
pub const FS_WRITE: &str = "fs.write";
pub const FS_THUMBNAIL: &str = "fs.thumbnail";
pub const NET_LISTEN: &str = "net.listen";
pub const NET_RESPOND: &str = "net.respond";
// `net.socket`, powerful too: a raw TCP or WebSocket connection out, whose
// data arrives as further answers to `net.connect`.
pub const NET_CONNECT: &str = "net.connect";
pub const NET_SEND: &str = "net.send";
pub const NET_CLOSE: &str = "net.close";

// A few words after the window's title: `window.title`.
pub const WINDOW_SET_TITLE: &str = "window.set_title";

// Sending a plugin's own files, the account's own activity and profile,
// the reads of search, drafts and sessions, and the linked Spotify. Each
// has a capability of its own; see `crate::account` for the payloads.
pub const MESSAGES_ATTACH: &str = "messages.attach";
pub const ACTIVITY_SET: &str = "activity.set";
pub const ACTIVITY_CLEAR: &str = "activity.clear";
pub const PROFILE_SET: &str = "profile.set";
pub const MESSAGES_SEARCH: &str = "messages.search";
pub const DRAFTS_LIST: &str = "drafts.list";
pub const ACCOUNT_SESSIONS: &str = "account.sessions";
pub const SPOTIFY_NOW: &str = "spotify.now";
pub const SPOTIFY_PLAY: &str = "spotify.play";
pub const SPOTIFY_PAUSE: &str = "spotify.pause";
pub const SPOTIFY_NEXT: &str = "spotify.next";
pub const SPOTIFY_PREVIOUS: &str = "spotify.previous";
pub const SPOTIFY_SEEK: &str = "spotify.seek";
pub const SPOTIFY_VOLUME: &str = "spotify.volume";
pub const SPOTIFY_SHUFFLE: &str = "spotify.shuffle";
pub const SPOTIFY_REPEAT: &str = "spotify.repeat";
// The microphone: a recording the person sees being made, and a voice
// message sent from one. `microphone`.
pub const MICROPHONE_START: &str = "microphone.start";
pub const MICROPHONE_STOP: &str = "microphone.stop";
pub const MICROPHONE_READ: &str = "microphone.read";
pub const MESSAGES_VOICE: &str = "messages.voice";
// Plays one of its recordings here, so the person hears it before it
// goes, or stops it.
pub const MICROPHONE_PLAY: &str = "microphone.play";

// A free-floating layer over the window: `overlay`.
pub const OVERLAY_SET: &str = "overlay.set";
pub const OVERLAY_CLEAR: &str = "overlay.clear";

// Who Discord ranks closest to the account, read-only: `relationships.read`.
pub const RELATIONSHIPS_AFFINITIES: &str = "relationships.affinities";

// The bytes of a file `attachment_pre_upload` holds: read it in pieces,
// write the file that goes in its place, and say what goes.
// `uploads.intercept`.
pub const UPLOADS_READ: &str = "uploads.read";
pub const UPLOADS_WRITE: &str = "uploads.write";
pub const UPLOADS_FINISH: &str = "uploads.finish";

// A plugin's own login to a service, such as Spotify with its own app:
// `oauth.login`.
pub const OAUTH_LOGIN: &str = "oauth.login";
pub const OAUTH_TOKEN: &str = "oauth.token";
pub const OAUTH_LOGOUT: &str = "oauth.logout";

// Round 14b: more of what ported plugins need.
pub const UI_MARK_PLACE: &str = "ui.mark_place";
pub const UI_CLEAR_PLACES: &str = "ui.clear_places";
pub const UI_PICKER_OPTIONS: &str = "ui.picker_options";
pub const UI_SET_SUGGESTIONS: &str = "ui.set_suggestions";
pub const UI_MEDIA_OPTIONS: &str = "ui.media_options";
pub const MESSAGES_SUPPRESS_EMBEDS: &str = "messages.suppress_embeds";
pub const DISCORD_UNFURL: &str = "discord.unfurl";
pub const MESSAGES_REVEAL_SPOILERS: &str = "messages.reveal_spoilers";
pub const MESSAGES_PIN: &str = "messages.pin";
pub const VOICE_SET_PERSON_VOLUME: &str = "voice.set_person_volume";
pub const VOICE_PERSON_VOLUME: &str = "voice.person_volume";
pub const DISCORD_REACTION_USERS: &str = "discord.reaction_users";
pub const UI_TIME_OPTIONS: &str = "ui.time_options";
pub const ROOMS_OVERWRITES: &str = "rooms.overwrites";
pub const ROOMS_HIDDEN: &str = "rooms.hidden";
pub const RELATIONSHIPS_ADD: &str = "relationships.add";
pub const RELATIONSHIPS_REMOVE: &str = "relationships.remove";
pub const FRIENDS_INVITES: &str = "friends.invites";
pub const FRIENDS_INVITE_CREATE: &str = "friends.invite_create";
pub const FRIENDS_INVITES_REVOKE: &str = "friends.invites_revoke";
pub const CHANNELS_CREATE: &str = "channels.create";
pub const CHANNELS_DELETE: &str = "channels.delete";
pub const INVITES_CREATE: &str = "invites.create";
pub const INVITES_GET: &str = "invites.get";
pub const SERVERS_SET_INVITES_DISABLED: &str = "servers.set_invites_disabled";
pub const VOICE_SET_CAMERA: &str = "voice.set_camera";
pub const VOICE_GO_LIVE: &str = "voice.go_live";
pub const VOICE_STOP_LIVE: &str = "voice.stop_live";
/// Keep other people's cameras from showing in the call: `voice.control`.
pub const VOICE_HIDE_VIDEO: &str = "voice.hide_video";
/// The reply bar's @, on or off: `messages.intercept`.
pub const COMPOSER_REPLY_PING: &str = "composer.reply_ping";
/// Where people are signed in: `people.read`.
pub const PEOPLE_PLATFORMS: &str = "people.platforms";
/// How links open: `ui.modify`.
pub const UI_LINK_OPTIONS: &str = "ui.link_options";
/// Declines a call ringing this account, as its Decline button does:
/// `voice.control`.
pub const VOICE_DECLINE: &str = "voice.decline";
/// Keeps a room's calls from ringing or notifying here, for this run:
/// `voice.control`.
pub const VOICE_IGNORE_CALL: &str = "voice.ignore_call";
/// Opens one of Icebreak's own pages (friends, requests, DMs, favourites,
/// Settings): behind a click, or once at start with `startup.open`.
pub const UI_OPEN_PAGE: &str = "ui.open_page";
/// Streamer mode held on (`ui.modify`) or kept off
/// (`privacy.override`).
pub const PRIVACY_REQUEST: &str = "privacy.request";
/// Whether streamer mode is on, why, and what it covers how: no
/// capability.
pub const PRIVACY_STATE: &str = "privacy.state";
/// Hides parts of the window while the plugin runs: `ui.modify`.
pub const UI_HIDE_PARTS: &str = "ui.hide_parts";
/// Lays colours over the person's theme while the plugin runs:
/// `ui.modify`.
pub const UI_SET_COLORS: &str = "ui.set_colors";
/// The person's theme's colours, as they are.
pub const UI_COLORS: &str = "ui.colors";
/// When the account shows idle, and whether it stays idle once the
/// person is back: `presence.write`.
pub const PRESENCE_IDLE_OPTIONS: &str = "presence.idle_options";
/// Lets an idle the plugin kept go: `presence.write`.
pub const PRESENCE_WAKE: &str = "presence.wake";
pub const UI_SET_TABS: &str = "ui.set_tabs";
pub const UI_CLEAR_TABS: &str = "ui.clear_tabs";
pub const UI_SET_COLUMN: &str = "ui.set_column";
pub const UI_CLEAR_COLUMN: &str = "ui.clear_column";
pub const UI_OPEN_FOLDER: &str = "ui.open_folder";
/// A soundboard sound into the call: `voice.soundboard`.
pub const VOICE_SOUNDBOARD_PLAY: &str = "voice.soundboard_play";
/// One of the app's own sounds, by its name or Discord's: `audio.play`.
pub const AUDIO_PLAY_BUILTIN: &str = "audio.play_builtin";
/// What one of the app's sounds plays while the plugin runs, and undoing
/// it: `sounds.replace`.
pub const SOUNDS_REPLACE: &str = "sounds.replace";
pub const SOUNDS_CLEAR: &str = "sounds.clear";
/// Decodes a sound once and names it, so `audio.play` plays it by name
/// with no bytes: `audio.play`.
pub const AUDIO_LOAD: &str = "audio.load";
/// Moves typing into or out of the composer of the room in split view.
/// Behind a click.
pub const UI_FOCUS_BESIDE: &str = "ui.focus_beside";
/// A dot by the name of the room in split view: `channels.decorate`.
pub const UI_MARK_BESIDE: &str = "ui.mark_beside";
/// Folds the channel list and the member list to a sliver that unrolls
/// under the pointer, while the plugin runs: `ui.modify`.
pub const UI_FOLD_PANES: &str = "ui.fold_panes";
/// Pins a folded pane open, or unpins it: `ui.modify`, behind a click.
pub const UI_PIN_PANE: &str = "ui.pin_pane";

/// Every name above, in the order they are declared.
///
/// The helper forwards these names to the parent for authorization.
pub const ALL: [&str; 193] = [
    APP_VERSION,
    APP_LOCALE,
    APP_THEME_MODE,
    APP_NOW,
    ACCOUNT_ME,
    ROOMS_SELECTED,
    ROOMS_GET,
    ROOMS_LIST,
    MESSAGES_GET,
    MESSAGES_HISTORY,
    PEOPLE_GET,
    PEOPLE_MEMBER,
    PEOPLE_BADGES,
    OVERLAY_PICTURE,
    SERVERS_DETAILS,
    MESSAGES_RETAIN_STYLE,
    SETTINGS_SET,
    SERVERS_LIST,
    SERVERS_FOLDERS,
    SERVERS_ARRANGE,
    PEOPLE_MEMBERS,
    PEOPLE_FRIENDS,
    PEOPLE_BLOCKED,
    PEOPLE_PROFILE,
    GIFS_FAVOURITES,
    STORAGE_GET,
    STORAGE_SET,
    STORAGE_DELETE,
    STORAGE_LIST,
    STORAGE_CLEAR,
    SETTINGS_GET,
    SETTINGS_SAVED,
    SETTINGS_ON_CHANGE,
    HTTP_FETCH,
    HTTP_READ,
    HTTP_RELEASE,
    TIMERS_AFTER,
    TIMERS_EVERY,
    TIMERS_CANCEL,
    UI_SET_SLOT,
    UI_CLEAR_SLOT,
    UI_NOTICE,
    UI_TOAST,
    UI_OPEN_DIALOG,
    UI_REDECORATE,
    UI_REDECORATE_MEMBERS,
    UI_MARK_ROW,
    UI_CLEAR_ROWS,
    IDENTITY_REFRESH,
    MEDIA_GET,
    MESSAGES_SEND,
    MESSAGES_EDIT,
    MESSAGES_DELETE,
    MESSAGES_REACT,
    MESSAGES_JUMP_TO,
    COMPOSER_GET_DRAFT,
    COMPOSER_SET_DRAFT,
    COMPOSER_INSERT,
    PLUGIN_CALL,
    PLUGIN_PUBLISH,
    PLUGIN_SUBSCRIBE,
    NOTIFY_SEND,
    CLIPBOARD_WRITE,
    OPEN_URL,
    DISCORD_SET_STATUS,
    DISCORD_SET_CUSTOM_STATUS,
    DISCORD_SET_ACTIVITY,
    DISCORD_CLEAR_ACTIVITY,
    DISCORD_MARK_READ,
    DISCORD_SET_MUTE,
    DISCORD_OPEN_ROOM,
    UI_OPEN_PROFILE,
    UI_OPEN_ROLE_SETTINGS,
    UI_OPEN_BESIDE,
    UI_CLOSE_BESIDE,
    UI_SWAP_BESIDE,
    DISCORD_START_REPLY,
    DISCORD_START_EDIT,
    DISCORD_REACTORS,
    DISCORD_PAUSE_INVITES,
    DISCORD_ADD_EMOJI,
    DISCORD_ADD_STICKER,
    DISCORD_INVITE,
    DISCORD_MODERATE,
    UI_OPEN_INVITE,
    AUDIO_PLAY,
    AUDIO_SPEAK,
    VOICE_STATE,
    VOICE_SETTINGS,
    VOICE_SET,
    VOICE_JOIN,
    VOICE_LEAVE,
    FILES_SAVE,
    FILES_OPEN,
    ASSETS_LIST,
    ASSETS_GET,
    FS_LIST,
    FS_STAT,
    FS_READ,
    FS_WRITE,
    FS_THUMBNAIL,
    NET_LISTEN,
    NET_RESPOND,
    NET_CONNECT,
    NET_SEND,
    NET_CLOSE,
    WINDOW_SET_TITLE,
    MESSAGES_ATTACH,
    ACTIVITY_SET,
    ACTIVITY_CLEAR,
    PROFILE_SET,
    MESSAGES_SEARCH,
    DRAFTS_LIST,
    ACCOUNT_SESSIONS,
    SPOTIFY_NOW,
    SPOTIFY_PLAY,
    SPOTIFY_PAUSE,
    SPOTIFY_NEXT,
    SPOTIFY_PREVIOUS,
    SPOTIFY_SEEK,
    SPOTIFY_VOLUME,
    SPOTIFY_SHUFFLE,
    SPOTIFY_REPEAT,
    RELATIONSHIPS_AFFINITIES,
    OVERLAY_SET,
    OVERLAY_CLEAR,
    MICROPHONE_START,
    MICROPHONE_STOP,
    MICROPHONE_READ,
    MESSAGES_VOICE,
    MICROPHONE_PLAY,
    UPLOADS_READ,
    UPLOADS_WRITE,
    UPLOADS_FINISH,
    OAUTH_LOGIN,
    OAUTH_TOKEN,
    OAUTH_LOGOUT,
    UI_MARK_PLACE,
    UI_CLEAR_PLACES,
    UI_PICKER_OPTIONS,
    UI_SET_SUGGESTIONS,
    UI_MEDIA_OPTIONS,
    MESSAGES_SUPPRESS_EMBEDS,
    DISCORD_UNFURL,
    MESSAGES_REVEAL_SPOILERS,
    MESSAGES_PIN,
    VOICE_SET_PERSON_VOLUME,
    VOICE_PERSON_VOLUME,
    DISCORD_REACTION_USERS,
    UI_TIME_OPTIONS,
    ROOMS_OVERWRITES,
    ROOMS_HIDDEN,
    RELATIONSHIPS_ADD,
    RELATIONSHIPS_REMOVE,
    FRIENDS_INVITES,
    FRIENDS_INVITE_CREATE,
    FRIENDS_INVITES_REVOKE,
    CHANNELS_CREATE,
    CHANNELS_DELETE,
    INVITES_CREATE,
    INVITES_GET,
    SERVERS_SET_INVITES_DISABLED,
    VOICE_SET_CAMERA,
    VOICE_GO_LIVE,
    VOICE_STOP_LIVE,
    VOICE_HIDE_VIDEO,
    COMPOSER_REPLY_PING,
    PEOPLE_PLATFORMS,
    UI_LINK_OPTIONS,
    VOICE_DECLINE,
    VOICE_IGNORE_CALL,
    UI_OPEN_PAGE,
    PRIVACY_REQUEST,
    PRIVACY_STATE,
    UI_HIDE_PARTS,
    UI_SET_COLORS,
    UI_COLORS,
    PRESENCE_IDLE_OPTIONS,
    PRESENCE_WAKE,
    UI_SET_TABS,
    UI_CLEAR_TABS,
    UI_SET_COLUMN,
    UI_CLEAR_COLUMN,
    UI_OPEN_FOLDER,
    VOICE_SOUNDBOARD_PLAY,
    AUDIO_PLAY_BUILTIN,
    SOUNDS_REPLACE,
    SOUNDS_CLEAR,
    AUDIO_LOAD,
    UI_FOCUS_BESIDE,
    UI_MARK_BESIDE,
    UI_FOLD_PANES,
    UI_PIN_PANE,
];

/// The Spotify calls, which share one capability.
pub const SPOTIFY: [&str; 9] = [
    SPOTIFY_NOW,
    SPOTIFY_PLAY,
    SPOTIFY_PAUSE,
    SPOTIFY_NEXT,
    SPOTIFY_PREVIOUS,
    SPOTIFY_SEEK,
    SPOTIFY_VOLUME,
    SPOTIFY_SHUFFLE,
    SPOTIFY_REPEAT,
];
