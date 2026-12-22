//! The dialogs: the account's and profile's, servers', messages' and links'.

use std::sync::Arc;

use icebreak_app_state::{
    AddFriend, ChannelAsk, ChannelDialog, CreateServerDialog, EventDialog, GiftDialog, GroupEdit,
    InviteDialog, JoinDialog, LeaveDialog, ManageAccounts, MfaPrompt, MoveSync, Navigation, NewDm,
    OAuthDialog, PersonAsk, PersonDialog, PollDraft, ProfileEditor, ProfileView, ReactionsWindow,
    ReportDialog, ReportStage, ServerPrivacyDialog,
};
use icebreak_model::chat::{ChannelKind, Profile, ServerPrivacy};
use icebreak_protocol::chat::{DiscordAccount, MfaMethod, OAuthGuild, OAuthPreview};

use super::{Case, Close, check, conversation, own_message, room, settle, signed_in};
use crate::tests::press;
use crate::window::Window;
use rune::Runtime;

const SERVER: &str = "discord:1400000000000000100";

fn accounts(runtime: &mut Runtime<Window>) {
    signed_in(runtime);
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().saved = ["first", "second-account-with-a-long-name"]
        .iter()
        .enumerate()
        .map(|(index, name)| DiscordAccount {
            id: (index + 1).to_string(),
            username: (*name).into(),
            name: (*name).into(),
            avatar: None,
        })
        .collect();
    state.discord_mut().active = "1".into();
    state.manage_accounts = Some(ManageAccounts::default());
}

fn profile() -> Profile {
    Profile {
        id: "2".into(),
        name: "Bea".into(),
        handle: "bea".into(),
        ..Default::default()
    }
}

fn editor(runtime: &mut Runtime<Window>) {
    signed_in(runtime);
    runtime.state.client.app.state.profile_editor = Some(ProfileEditor {
        profile: Some(Default::default()),
        premium: 2,
        ..Default::default()
    });
}

#[test]
fn account_dialogs_fit_and_close() {
    check(&[
        Case {
            name: "Manage Accounts",
            card: "accounts",
            open: accounts,
            controls: &["accounts/switch/2", "accounts/more/2", "accounts/add"],
            close: Close::Key("accounts/close"),
        },
        Case {
            name: "Add Account",
            card: "accounts",
            open: |runtime| {
                accounts(runtime);
                settle(runtime);
                press(runtime, "accounts/add");
            },
            controls: &["accounts/back"],
            close: Close::Key("accounts/close"),
        },
        Case {
            name: "Change your username",
            card: "account/username-dialog",
            open: |runtime| {
                signed_in(runtime);
                runtime.state.areas.profile.username =
                    Some(icebreak_rune_kit::ui::settings::UsernameDraft { submitted: false });
            },
            controls: &[
                "account/username",
                "account/password",
                "account/username-done",
            ],
            close: Close::Key("account/username-close"),
        },
        Case {
            name: "Set a custom status",
            card: "status/dialog",
            open: |runtime| {
                signed_in(runtime);
                runtime.state.dispatch(icebreak_app_state::Action::Settings(
                    icebreak_app_state::SettingsAction::OpenStatusEditor,
                ));
            },
            controls: &["status/text", "status/clear/4", "status/save"],
            close: Close::Key("status/close"),
        },
    ]);
}

#[test]
fn profile_dialogs_fit_and_close() {
    check(&[
        Case {
            name: "Edit Profile",
            card: "profile-editor",
            open: editor,
            controls: &[
                "profile-editor/name",
                "profile-editor/bio",
                "profile-editor/tile-style",
                "profile-editor/add-connection",
                "profile-editor/note",
            ],
            close: Close::Key("profile-editor/close"),
        },
        Case {
            name: "Display Name Style",
            card: "name-style",
            open: |runtime| {
                editor(runtime);
                settle(runtime);
                icebreak_rune_people::name_style::open(&mut runtime.state);
            },
            controls: &["name-style/font/16", "name-style/surprise"],
            close: Close::Key("name-style/close"),
        },
        Case {
            name: "Full profile",
            card: "profile-full",
            open: |runtime| {
                signed_in(runtime);
                runtime.state.client.app.state.profile = Some(Arc::new(ProfileView {
                    profile: profile(),
                    large: true,
                    ..Default::default()
                }));
            },
            controls: &["profile-full/tab/Friends", "profile-full/tab/Servers"],
            close: Close::Key("profile-full/close"),
        },
    ]);
}

#[test]
fn server_dialogs_fit_and_close() {
    check(&[
        Case {
            name: "Join a Server",
            card: "server/join-modal",
            open: |runtime| {
                runtime.state.client.app.state.join = Some(JoinDialog::default());
            },
            controls: &["server/join-close"],
            close: Close::Key("server/join-close"),
        },
        Case {
            name: "Create server",
            card: "server/create-modal",
            open: |runtime| {
                runtime.state.client.app.state.create_server = Some(CreateServerDialog::default());
            },
            controls: &["server/create-icon"],
            close: Close::Key("server/create-close"),
        },
        Case {
            name: "Invite",
            card: "invite/modal",
            open: |runtime| {
                runtime.state.client.app.state.invite = Some(InviteDialog {
                    server: "Preview Server".into(),
                    room: "discord:1:2".into(),
                    channel: "general".into(),
                    voice: false,
                    max_age: 604_800,
                    max_uses: 0,
                    link: Some("https://discord.gg/abc123abc123abc123".into()),
                    making: false,
                    error: None,
                });
            },
            controls: &[
                "invite/link",
                "invite/age/2",
                "invite/uses/3",
                "invite/done",
            ],
            close: Close::Key("invite/close"),
        },
        Case {
            name: "Leave",
            card: "leave/modal",
            open: |runtime| {
                runtime.state.client.app.state.leave = Some(LeaveDialog {
                    place: "discord:dm:5".into(),
                    name: "Squad".into(),
                    group: true,
                    silent: false,
                    leaving: false,
                    error: None,
                });
            },
            controls: &["leave/silent", "leave/confirm"],
            close: Close::Key("leave/close"),
        },
        Case {
            name: "Create channel",
            card: "channel-dialog/modal",
            open: |runtime| {
                runtime.state.client.app.state.channel_dialog = Some(ChannelDialog {
                    ask: ChannelAsk::Create { parent: None },
                    server: SERVER.into(),
                    server_name: "Preview Server".into(),
                    name: String::new(),
                    kind: ChannelKind::Text,
                    settings: None,
                    saving: false,
                    error: None,
                });
            },
            controls: &["channel-dialog/kind/1", "channel-dialog/cancel"],
            close: Close::Key("channel-dialog/cancel"),
        },
        Case {
            name: "Edit Group",
            card: "group-edit/modal",
            open: |runtime| {
                runtime.state.client.app.state.group_edit = Some(GroupEdit {
                    room: "discord:dm:5".into(),
                    name: "Squad".into(),
                    initial_name: "Squad".into(),
                    placeholder: "A, B".into(),
                    ..GroupEdit::default()
                });
            },
            controls: &["group-edit/close"],
            close: Close::Key("group-edit/close"),
        },
        Case {
            name: "Sync permissions",
            card: "move-sync/modal",
            open: |runtime| {
                runtime.state.client.app.state.move_sync = Some(MoveSync {
                    channel: "general".into(),
                    category: "Text channels".into(),
                    server: SERVER.into(),
                    room: "discord:1:2".into(),
                    placements: Vec::new(),
                });
            },
            controls: &["move-sync/close"],
            close: Close::Key("move-sync/close"),
        },
        Case {
            name: "Privacy settings",
            card: "privacy/modal",
            open: |runtime| {
                runtime.state.client.app.state.server_privacy = Some(ServerPrivacyDialog {
                    server: SERVER.into(),
                    name: "Preview Server".into(),
                    privacy: ServerPrivacy::default(),
                    saving: false,
                    error: None,
                });
            },
            controls: &["privacy/close"],
            close: Close::Key("privacy/close"),
        },
        Case {
            name: "Server Boost",
            card: "boosts/dialog",
            open: |runtime| {
                let state = &mut runtime.state.client.app.state;
                let id = state.servers.first().expect("a server").id.clone();
                state.navigation = Navigation::Server(id);
                runtime.state.areas.server_admin.boosts_open = true;
            },
            controls: &["boosts/close"],
            close: Close::Key("boosts/close"),
        },
    ]);
}

#[test]
fn message_dialogs_fit_and_close() {
    check(&[
        Case {
            name: "New message",
            card: "new-dm/modal",
            open: |runtime| {
                runtime.state.client.app.state.new_dm = Some(NewDm {
                    query: String::new(),
                    discord: Vec::new(),
                    matrix: Vec::new(),
                    starting: false,
                    error: None,
                });
            },
            controls: &["new-dm/query"],
            close: Close::Key("new-dm/close"),
        },
        Case {
            name: "Create a Poll",
            card: "poll-draft/modal",
            open: |runtime| {
                let room = room(runtime);
                runtime.state.client.app.state.poll_draft = Some(PollDraft {
                    room,
                    question: String::new(),
                    answers: Vec::new(),
                    next: 0,
                    duration: 0,
                    multiselect: false,
                    posting: false,
                    error: None,
                });
            },
            controls: &["poll-draft/question", "poll-draft/post"],
            close: Close::Key("poll-draft/close"),
        },
        Case {
            name: "Forward",
            card: "forward",
            open: |runtime| {
                let room = room(runtime);
                let item = own_message(runtime);
                runtime.state.client.app.state.forwarding = Some(icebreak_app_state::Forwarding {
                    room,
                    item,
                    quote: "A rather long message that is being forwarded elsewhere".into(),
                    ..Default::default()
                });
            },
            controls: &["forward/search", "forward/send"],
            close: Close::Key("forward/cancel"),
        },
        Case {
            name: "Who reacted",
            card: "reactions/window",
            open: |runtime| {
                let room = room(runtime);
                let item = own_message(runtime);
                runtime.state.client.app.state.reactions = Some(ReactionsWindow {
                    room,
                    item,
                    key: "👍".into(),
                    ..Default::default()
                });
            },
            controls: &["reactions/close"],
            close: Close::Key("reactions/close"),
        },
        Case {
            name: "Delete message",
            card: "delete/prompt",
            open: |runtime| {
                let item = own_message(runtime);
                runtime.state.client.app.state.confirm_delete = Some(item);
            },
            controls: &["delete/cancel", "delete/confirm"],
            close: Close::Key("delete/cancel"),
        },
        Case {
            name: "Report Message",
            card: "report/modal",
            open: |runtime| {
                let room = room(runtime);
                let item = own_message(runtime);
                runtime.state.client.app.state.report = Some(Box::new(ReportDialog {
                    request: 1,
                    room,
                    item,
                    author: "Bea".into(),
                    user: None,
                    excerpt: "Buy gold".into(),
                    stage: ReportStage::Loading,
                }));
            },
            controls: &["report/cancel"],
            close: Close::Key("report/cancel"),
        },
        Case {
            name: "Remove embeds",
            card: "suppress",
            open: |runtime| {
                conversation(runtime);
                let item = own_message(runtime);
                runtime.state.areas.chrome.suppressing = Some(item);
            },
            controls: &["suppress/confirm"],
            close: Close::Key("suppress/cancel"),
        },
    ]);
}

#[test]
fn person_and_security_dialogs_fit_and_close() {
    check(&[
        Case {
            name: "Ban a member",
            card: "person-dialog",
            open: |runtime| {
                runtime.state.client.app.state.person_dialog = Some(PersonDialog {
                    user: "12".into(),
                    name: "Brian".into(),
                    ask: PersonAsk::Ban,
                    location: "ContextMenu",
                    text: Some(String::new()),
                    saving: false,
                    error: None,
                    server: Some(SERVER.into()),
                    choice: 0,
                });
            },
            controls: &["person-dialog/option/6", "person-dialog/cancel"],
            close: Close::Key("person-dialog/cancel"),
        },
        Case {
            name: "Two-factor code",
            card: "mfa/modal",
            open: |runtime| {
                runtime.state.client.app.state.mfa = vec![MfaPrompt {
                    id: 1,
                    methods: vec![MfaMethod::App, MfaMethod::Backup],
                    method: Some(MfaMethod::App),
                    code: String::new(),
                    phone: None,
                    busy: false,
                    error: None,
                    warned: false,
                }]
                .into();
            },
            controls: &["mfa/code", "mfa/confirm"],
            close: Close::Key("mfa/cancel"),
        },
        Case {
            name: "Add Friend",
            card: "friends/dialog",
            open: |runtime| {
                runtime.state.client.app.state.add_friend = Some(AddFriend {
                    sending: false,
                    outcome: None,
                });
            },
            controls: &[],
            close: Close::Outside,
        },
    ]);
}

#[test]
fn link_dialogs_fit_and_close() {
    check(&[
        Case {
            name: "Event",
            card: "link/event",
            open: |runtime| {
                runtime.state.client.app.state.scheduled_event = Some(EventDialog {
                    event: Some("1".into()),
                    resolving: true,
                    ..Default::default()
                });
            },
            controls: &["link/event/close"],
            close: Close::Key("link/event/close"),
        },
        Case {
            name: "Gift",
            card: "link/gift",
            open: |runtime| {
                runtime.state.client.app.state.gift = Some(GiftDialog {
                    code: "abc".into(),
                    resolving: true,
                    ..Default::default()
                });
            },
            controls: &["link/gift/close"],
            close: Close::Key("link/gift/close"),
        },
        Case {
            name: "Authorize an application",
            card: "link/oauth",
            open: |runtime| {
                runtime.state.client.app.state.oauth = Some(OAuthDialog {
                    query: Some("client_id=1".into()),
                    preview: Some(OAuthPreview {
                        query: "client_id=1".into(),
                        name: "Helper".into(),
                        about: Some("Helps with everything a server could ask".into()),
                        icon: None,
                        bot: None,
                        wants: vec![
                            "Add a bot to a server",
                            "Know who you are",
                            "See your email address",
                            "See the servers you're in",
                            "Join servers for you",
                            "See your connections",
                            "Read messages in your servers",
                            "Send messages as you",
                        ],
                        permissions: None,
                        controls_client: true,
                        authorized: false,
                        redirect: Some(
                            "https://example.org/a/very/long/redirect/address/indeed".into(),
                        ),
                        guild_install: true,
                        guild_locked: false,
                        wanted_guild: None,
                        guilds: vec![OAuthGuild {
                            id: "1".into(),
                            name: "Rustaceans".into(),
                            icon: None,
                            can_add: true,
                        }],
                    }),
                    guild: Some("1".into()),
                    ..OAuthDialog::default()
                });
            },
            controls: &["link/oauth/guild", "link/oauth/close"],
            close: Close::Key("link/oauth/close"),
        },
    ]);
}

#[cfg(feature = "plugins")]
#[test]
fn plugin_dialogs_fit_and_close() {
    use icebreak_app_plugins::ConsentAsk;
    use icebreak_plugin_api::PluginId;

    check(&[
        Case {
            name: "Plugin host consent",
            card: "plugin-consent",
            open: |runtime| {
                runtime.state.client.app.state.plugin_consent = Some(ConsentAsk {
                    plugin: PluginId::parse("com.example.net").expect("valid id"),
                    name: "Net Helper".into(),
                    host: "a-rather-long-host-name.api.example.com".into(),
                });
            },
            controls: &["plugin-consent/remember", "plugin-consent/allow"],
            close: Close::Key("plugin-consent/deny"),
        },
        Case {
            name: "Plugin link",
            card: "plugin-confirm-open",
            open: |runtime| {
                runtime.state.plugins_ui.confirm_open = Some((
                    format!("https://example.org/{}", "long/".repeat(120)),
                    "Link Plugin".into(),
                ));
            },
            controls: &["plugin-confirm-open/open"],
            close: Close::Key("plugin-confirm-open/cancel"),
        },
    ]);
}
