// The interface Icebreak gives a plugin (API 1), for TypeScript.
//
// The shapes are the Rust types of `crates/icebreak-plugin-api`, and
// `docs/plugins/abi.md` says what each means. A test there checks that every
// host method and event is named here.

/** Any value JSON can carry. */
type Json = string | number | boolean | null | Json[] | { [key: string]: Json | undefined };

/** What a host call answers. */
type HostReturn<T = any> =
    /** It ran, and this is its answer. */
    | { ok: T }
    /** Refused: a permission the manifest doesn't ask for, or a cap reached. */
    | { denied: { reason: string } }
    /** Understood, and failed. */
    | { error: { message: string } }
    /** Its answer comes later, in `results`, where `call` is `Number(tag)`. */
    | { pending: { tag: string } }
    /** This Icebreak doesn't have the method. */
    | "unsupported";

type EventKind =
    | "message_create"
    | "message_update"
    | "message_delete"
    | "reaction_add"
    | "reaction_remove"
    | "room_selected"
    | "voice_state"
    | "app_focus"
    | "account_ready"
    | "typing"
    | "presence"
    | "speaking"
    | "member_join"
    | "member_leave"
    | "spotify_state"
    | "startup_timing"
    | "relationship_add"
    | "relationship_remove"
    | "relationship_request"
    | "server_join"
    | "server_remove"
    | "group_dm_remove"
    | "game_start"
    | "game_stop"
    | "composer_change"
    | "profile_open"
    | "expression_pick"
    | "media_open"
    | "message_click"
    | "beside_change"
    | "voice_join"
    | "voice_leave"
    | "folders_change"
    | "reply_start"
    | "call_incoming"
    | "privacy_change"
    | "idle_change"
    | "folder_toggle"
    | "key_down"
    | "key_up"
    | "beside_focus"
    | "pane_fold";

interface PluginEvent {
    kind: EventKind;
    network: "discord" | "matrix" | "fluxer" | (string & {});
    /** Milliseconds since 1970. */
    at: number;
    room?: string | null;
    author?: string | null;
    /** Whether the person using Icebreak caused it. */
    own: boolean;
    payload: any;
}

interface EventBatch {
    events: PluginEvent[];
    /** Answers to calls that were `pending`. */
    results: { call: number; answer: HostReturn }[];
    /** What other plugins published to topics this one subscribed to. */
    topics?: { topic: string; from: string; at: number; payload: any }[];
    /** The tags of the timers that went off. */
    timers?: string[];
}

interface Draft {
    room: string;
    body: string;
    reply_to?: string | null;
    attachments: any[];
    [more: string]: any;
}

/** What a hook is asked about: the one key says which kind it is. */
interface HookSubject {
    draft?: Draft;
    typing?: { room: string };
    attachment?: any;
    activity?: any;
    link?: { url: string; offer?: { label: string; uri: string } | null };
    switcher?: { query: string; places: { id: string; name: string; kind: string }[] };
    notification?: any;
    toast?: any;
    voice_leave?: { room: string };
}

interface HookRequest {
    hook:
        | "message_pre_send"
        | "message_pre_edit"
        | "typing_pre_send"
        | "attachment_pre_upload"
        | "activity_pre_publish"
        | "link_open"
        | "switcher_rank"
        | "notification_pre_show"
        | "toast_pre_show"
        | "voice_pre_leave";
    subject: HookSubject;
}

/** Answering nothing is `"unchanged"`. */
type HookOutcome = "unchanged" | { changed: HookSubject } | { block: { reason: string } };

interface CommandInvocation {
    name: string;
    options: Record<string, any>;
    room?: string;
}

/** Answering nothing shows nothing. */
type CommandOutcome =
    | "none"
    /** A line for the person, in the room they typed it in. */
    | { notice: { text: string } }
    | { value: any }
    | { failed: { message: string } };

type InputEvent =
    | { kind: "menu"; action: string; target: string; room?: string; emoji?: any }
    | { kind: "widget"; slot: string; id: string; value: string; subject: string }
    | { kind: "dismissed"; slot: string }
    | { kind: "keybind"; action: string }
    | { kind: "overlay_frame"; at_ms: number; pointer?: [number, number]; width: number; height: number }
    | { kind: "overlay_click"; id: string }
    | { kind: "clicked"; from: string; id: string }
    | { kind: "row_click"; room: string; click: string }
    | { kind: "row_drop"; room: string; zone: string }
    | { kind: "tab_select"; id: string; bookmark?: boolean }
    | { kind: "tab_close"; id: string }
    | { kind: "tab_reorder"; id: string; to: number }
    | { kind: "tab_add" }
    | { kind: "column_click"; entry: string; id: string };

interface DecorateRequest {
    room: string;
    message: string;
    author: string;
    author_name?: string;
    body: string;
    body_raw?: string;
    own: boolean;
    pinned: boolean;
    stickers?: string[];
    previous_message?: string;
    previous_author?: string;
    first_of_group?: boolean;
}

interface DecorateMemberRequest {
    server: string;
    room: string;
    member: string;
    name: string;
    own: boolean;
    bot: boolean;
    roles: string[];
    /** In the order of `roles`. */
    role_names?: string[];
    /** Whether they own the server. */
    owner?: boolean;
    /** Their server-wide permission bits, as Discord writes them. */
    permissions?: string;
}

/**
 * The plugin, as `icebreak.register` takes it. Each handler answers at once: a
 * promise isn't an answer, and none is needed, because `icebreak.call` waits.
 */
interface Plugin {
    /** Answer `false` or an `error` to refuse to start. */
    activate?(context: { api: number; plugin: string; state: string | null }): void | boolean | { error: string };
    /** `state` is handed to the next `activate`, across an update or a pause. */
    deactivate?(): void | { state: string };
    event?(batch: EventBatch): void;
    hook?(request: HookRequest): void | HookOutcome;
    command?(command: CommandInvocation): void | CommandOutcome;
    input?(input: InputEvent): void;
    decorate?(message: DecorateRequest): void | Record<string, any>;
    member_decorate?(member: DecorateMemberRequest): void | Record<string, any>;
    identity?(person: { person: string; server?: string; name: string; username?: string; own: boolean }): void | Record<string, any>;
    code_block?(block: { block: string; language?: string; text: string }): any;
    /**
     * What other plugins reach with `plugin.call`. Each takes the caller's text
     * and answers a string as it is, or anything else as JSON.
     */
    exports?: Record<string, (input: string) => any>;
}

type HostMethod =
    | "app.version"
    | "app.locale"
    | "app.theme_mode"
    | "app.now"
    | "account.me"
    | "rooms.selected"
    | "rooms.get"
    | "rooms.list"
    | "messages.get"
    | "messages.history"
    | "people.get"
    | "people.member"
    | "people.badges"
    | "overlay.picture"
    | "servers.details"
    | "messages.retain_style"
    | "settings.set"
    | "servers.list"
    | "servers.folders"
    | "servers.arrange"
    | "people.members"
    | "people.friends"
    | "people.blocked"
    | "people.profile"
    | "gifs.favourites"
    | "storage.get"
    | "storage.set"
    | "storage.delete"
    | "storage.list"
    | "storage.clear"
    | "settings.get"
    | "settings.saved"
    | "settings.on_change"
    | "http.fetch"
    | "http.read"
    | "http.release"
    | "timers.after"
    | "timers.every"
    | "timers.cancel"
    | "ui.set_slot"
    | "ui.clear_slot"
    | "ui.notice"
    | "ui.toast"
    | "ui.open_dialog"
    | "ui.redecorate"
    | "ui.redecorate_members"
    | "ui.mark_row"
    | "ui.clear_rows"
    | "identity.refresh"
    | "media.get"
    | "messages.send"
    | "messages.edit"
    | "messages.delete"
    | "messages.react"
    | "messages.jump_to"
    | "composer.get_draft"
    | "composer.set_draft"
    | "composer.insert"
    | "plugin.call"
    | "plugin.publish"
    | "plugin.subscribe"
    | "notify.send"
    | "clipboard.write"
    | "open.url"
    | "discord.set_status"
    | "discord.set_custom_status"
    | "discord.set_activity"
    | "discord.clear_activity"
    | "discord.mark_read"
    | "discord.set_mute"
    | "discord.open_room"
    | "ui.open_profile"
    | "ui.open_role_settings"
    | "ui.open_beside"
    | "ui.close_beside"
    | "ui.swap_beside"
    | "discord.start_reply"
    | "discord.start_edit"
    | "discord.reactors"
    | "discord.pause_invites"
    | "discord.add_emoji"
    | "discord.add_sticker"
    | "discord.invite"
    | "discord.moderate"
    | "ui.open_invite"
    | "audio.play"
    | "audio.speak"
    | "voice.state"
    | "voice.settings"
    | "voice.set"
    | "voice.join"
    | "voice.leave"
    | "files.save"
    | "files.open"
    | "assets.list"
    | "assets.get"
    | "fs.list"
    | "fs.stat"
    | "fs.read"
    | "fs.write"
    | "fs.thumbnail"
    | "net.listen"
    | "net.respond"
    | "net.connect"
    | "net.send"
    | "net.close"
    | "window.set_title"
    | "messages.attach"
    | "activity.set"
    | "activity.clear"
    | "profile.set"
    | "messages.search"
    | "drafts.list"
    | "account.sessions"
    | "spotify.now"
    | "spotify.play"
    | "spotify.pause"
    | "spotify.next"
    | "spotify.previous"
    | "spotify.seek"
    | "spotify.volume"
    | "spotify.shuffle"
    | "spotify.repeat"
    | "relationships.affinities"
    | "overlay.set"
    | "overlay.clear"
    | "microphone.start"
    | "microphone.stop"
    | "microphone.read"
    | "messages.voice"
    | "microphone.play"
    | "uploads.read"
    | "uploads.write"
    | "uploads.finish"
    | "oauth.login"
    | "oauth.token"
    | "oauth.logout"
    | "ui.mark_place"
    | "ui.clear_places"
    | "ui.picker_options"
    | "ui.set_suggestions"
    | "ui.media_options"
    | "messages.suppress_embeds"
    | "discord.unfurl"
    | "messages.reveal_spoilers"
    | "messages.pin"
    | "voice.set_person_volume"
    | "voice.person_volume"
    | "discord.reaction_users"
    | "ui.time_options"
    | "rooms.overwrites"
    | "rooms.hidden"
    | "relationships.add"
    | "relationships.remove"
    | "friends.invites"
    | "friends.invite_create"
    | "friends.invites_revoke"
    | "channels.create"
    | "channels.delete"
    | "invites.create"
    | "invites.get"
    | "servers.set_invites_disabled"
    | "voice.set_camera"
    | "voice.go_live"
    | "voice.stop_live"
    | "voice.hide_video"
    | "composer.reply_ping"
    | "people.platforms"
    | "ui.link_options"
    | "voice.decline"
    | "voice.ignore_call"
    | "ui.open_page"
    | "privacy.request"
    | "privacy.state"
    | "ui.hide_parts"
    | "ui.set_colors"
    | "ui.colors"
    | "presence.idle_options"
    | "presence.wake"
    | "ui.set_tabs"
    | "ui.clear_tabs"
    | "ui.set_column"
    | "ui.clear_column"
    | "ui.open_folder"
    | "voice.soundboard_play"
    | "audio.play_builtin"
    | "sounds.replace"
    | "sounds.clear"
    | "audio.load"
    | "ui.focus_beside"
    | "ui.mark_beside"
    | "ui.fold_panes"
    | "ui.pin_pane";

declare const icebreak: {
    /** Says what the plugin is. The script calls it once, as it loads. */
    register(plugin: Plugin): void;
    /** Asks Icebreak, and waits for its answer. */
    call<T = any>(method: HostMethod, payload?: object): HostReturn<T>;
    /** Tells Icebreak, and waits for nothing: a failure isn't reported. */
    post(method: HostMethod | "log", payload?: object): void;
    encodeUtf8(text: string): Uint8Array;
    /** `undefined` for bytes that aren't UTF-8, unless `lossy`. */
    decodeUtf8(bytes: Uint8Array, lossy?: boolean): string | undefined;
};

/** Writes to the plugin's own log, on its page. */
declare const console: Record<"debug" | "log" | "info" | "warn" | "error", (...values: unknown[]) => void>;
