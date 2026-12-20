//! What the window asks for server settings, sign-in checks, person
//! dialogs and Discord accounts.

use crate::state::prelude::*;

/// What the window asks for server settings, sign-in checks, person
/// dialogs and Discord accounts, as [`Action::Settings`].
pub enum SettingsAction {
    /// Open a Discord server's settings, by its server id or one of its
    /// channels' room ids; go to another page; change a text of the page,
    /// read a picture chosen for the server or remove one; undo or save
    /// what changed, as the bar's Reset and Save Changes do; or close
    /// them. Leaving a page with unsaved changes shakes the bar instead.
    OpenServerSettings(String),
    ServerSettingsSection(icebreak_protocol::chat::SettingsSection),
    WriteServerSetting {
        field: SettingsText,
        text: String,
    },
    ToggleServerSetting(SettingsToggle),
    ChooseServerSetting(SettingsChoice),
    PickServerPicture {
        kind: icebreak_protocol::chat::ServerPicture,
        path: PathBuf,
    },
    RemoveServerPicture(icebreak_protocol::chat::ServerPicture),
    UndoServerSettings,
    SaveServerSettings,
    CloseServerSettings,
    /// Something done on Roles in a server's settings.
    Roles(RoleInput),
    /// Something done on Emoji in a server's settings.
    Emoji(EmojiInput),
    /// Something done on Stickers in a server's settings.
    Stickers(StickerInput),
    /// Something done on Soundboard in a server's settings.
    Soundboard(SoundInput),
    /// Something done on Integrations or Server Template in a server's settings.
    ServerExtra(ServerExtraInput),
    /// Something done on Members in a server's settings.
    Members(MemberInput),
    /// Something done in Delete Server's or Transfer Ownership's dialog.
    Ownership(OwnershipInput),
    /// Something done on Invites in a server's settings.
    Invites(InviteInput),
    /// Something done on Bans in a server's settings.
    Bans(BanInput),
    /// Something done on Audit Log in a server's settings.
    AuditLog(AuditInput),
    /// Answer the two-factor prompt: use another method, or with none
    /// list them; write the code; have Discord text it again; confirm; or
    /// cancel, which fails the request waiting on it.
    ChooseMfa(Option<icebreak_protocol::chat::MfaMethod>),
    WriteMfa(String),
    ResendMfa,
    ConfirmMfa,
    CancelMfa,
    /// Change how the Discord account stands with someone, from `location`
    /// in Discord's client, such as "ContextMenu". Unfriending and blocking
    /// ask first, through [`Action::AskPerson`].
    ChangeRelationship {
        user: String,
        change: icebreak_protocol::chat::RelationshipChange,
        location: &'static str,
    },
    /// Open a dialog about a Discord user, from their DM's menu or
    /// `location` in Discord's client; carry out what it asks for, with the
    /// note or nickname written; or close it.
    AskPerson {
        user: String,
        ask: PersonAsk,
        location: &'static str,
    },
    AnswerPerson(String),
    /// Take someone out of the open Discord group DM this account owns, at
    /// once, as Discord's Remove From Group does.
    RemoveFromGroup(String),
    /// Save this account's note on a Discord user, as the full profile's
    /// note field does; empty removes it.
    SaveNote {
        user: String,
        note: String,
    },
    ClosePersonDialog,
    // A server member's menu; see `members.rs`.
    /// Put a mention of someone in the open channel's composer.
    MentionPerson(String),
    /// Open the DM with someone and start its call, starting the DM first
    /// with a friend Icebreak has none with.
    CallPerson(String),
    /// Open a dialog about a member of a Discord server, by its server id
    /// or one of its channels' room ids, when this account may. With
    /// [`PersonAsk::ServerNickname`] and this account's own id it changes
    /// its own nickname there.
    AskMember {
        place: String,
        user: String,
        ask: PersonAsk,
    },
    /// Choose a timeout's length or how much a ban deletes, by its index in
    /// [`TIMEOUT_TIMES`] or [`BAN_HISTORY`].
    ChoosePersonOption(usize),
    /// Give a member a role or take it away, or end their timeout, when this
    /// account may; the rest of [`icebreak_protocol::chat::MemberChange`] goes through
    /// [`Action::AskMember`].
    ChangeMember {
        place: String,
        user: String,
        change: icebreak_protocol::chat::MemberChange,
    },
    /// Open the dialog that adds a friend by Discord username, send the
    /// request, or close it.
    OpenAddFriend,
    AddFriend(String),
    CloseAddFriend,
    /// Link a Discord account by QR code, or start again with a new code;
    /// link one with a pasted token; open the captcha Discord asked for
    /// again; with no keyring running on Linux, keep the logins in a file
    /// from now on and link again (with the token, if one was pasted), or
    /// open the guide to setting a keyring up; stop linking; or forget the
    /// linked account on this device.
    LinkDiscord,
    LinkDiscordToken(String),
    OpenDiscordCaptcha,
    KeepDiscordLoginInFile(Option<String>),
    OpenKeyringGuide,
    CancelDiscordLink,
    UnlinkDiscord,
    /// Open Manage Accounts, or close it. Closing it stops linking too.
    OpenManageAccounts,
    CloseManageAccounts,
    /// Open one account's "more" menu in Manage Accounts, or close the one
    /// open with an empty id.
    OpenAccountMenu(String),
    /// Make this Discord account, by id, the active one.
    SwitchDiscordAccount(String),
    /// Log this Discord account, by id, out on this device.
    LogOutDiscordAccount(String),
    /// Open the custom status dialog, set the status, clear it, or close it.
    /// The emoji is a Unicode one or a custom one's `:name:`, which needs Nitro.
    OpenStatusEditor,
    SetCustomStatus {
        emoji: Option<String>,
        text: String,
        clear_after: ClearAfter,
    },
    ClearCustomStatus,
    CloseStatusEditor,
}
