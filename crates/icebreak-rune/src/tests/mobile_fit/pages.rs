//! The full-page screens: each page of Settings, Server Settings and Channel
//! Settings, the panels over a conversation, the pickers and the screens
//! that take the conversation's place.

use std::sync::Arc;

use icebreak_app_state::aside::Aside;
use icebreak_app_state::{
    AccessPage, AutoModPage, BrowseChannels, ChannelSection, ChannelSettingsScreen, CommunityPage,
    DmScreen, EmojiPage, IntegrationsPage, Navigation, Overwrites, Pins, ProfilePage, ProfileView,
    RolesPage, RuleDraft, Search, ServerSettings, SettingsPage, SoundDraft, SoundboardPage,
    StickerDraft, StickersPage, TemplatePage,
};
use icebreak_model::capability::Capability;
use icebreak_model::chat::{ChannelKind, ChannelSettings, Profile, SearchSort};
use icebreak_protocol::chat::{
    AutoModRule, AutoModTrigger, ChannelOverwrite, GuildSettings, ServerAccess, ServerCommunity,
    ServerEmoji, ServerIntegration, ServerProfile, ServerRoles, ServerSound, ServerSticker,
    ServerWebhook, SettingsSection, SoundForm, StickerForm,
};
use icebreak_rune_kit::ui::settings::Section;
use rune::Runtime;

use super::{
    Case, Close, check, conversation, past_the_sides, phone, press, reach, room, settle, signed_in,
};
use crate::window::Window;

const SERVER: &str = "1400000000000000100";

const SECTIONS: [Section; 19] = [
    Section::Account,
    Section::Profiles,
    Section::Voice,
    Section::Messages,
    Section::LanguageTime,
    Section::Accessibility,
    Section::Notifications,
    Section::Discord,
    Section::Sounds,
    Section::Networks,
    Section::Advanced,
    Section::Appearance,
    Section::Themes,
    Section::Window,
    Section::Games,
    Section::ConnectedApps,
    Section::Keybinds,
    Section::StreamerMode,
    Section::About,
];

/// Looks at one Settings page as a signed-in account has it.
fn settings_page(section: Section) -> Vec<String> {
    let mut runtime = phone();
    signed_in(&mut runtime);
    if !section.shown(&runtime.state) {
        return Vec::new();
    }
    runtime.state.open_settings();
    settle(&mut runtime);
    runtime.state.settings.section = section;
    runtime.state.mobile.detail = true;
    settle(&mut runtime);
    let mut wrong = past_the_sides(&runtime);
    wrong.extend(reach(&mut runtime, "mobile/back").err());
    wrong
}

#[test]
fn every_settings_page_fits_and_has_back() {
    let report: Vec<String> = SECTIONS
        .into_iter()
        .flat_map(|section| {
            settings_page(section)
                .into_iter()
                .map(move |wrong| format!("{}: {wrong}", section.key()))
        })
        .collect();
    assert!(report.is_empty(), "\n{}", report.join("\n"));
}

#[test]
fn games_are_not_offered_on_a_phone() {
    let mut runtime = phone();
    signed_in(&mut runtime);
    assert!(!Section::Games.shown(&runtime.state));
    runtime.set_viewport((1120.0, 760.0), 1.0);
    settle(&mut runtime);
    assert!(Section::Games.shown(&runtime.state), "the desktop has it");
}

fn server_page(runtime: &mut Runtime<Window>, section: SettingsSection, page: SettingsPage) {
    runtime.state.client.app.state.server_settings = Some(ServerSettings {
        server: SERVER.into(),
        section,
        page: Some(page),
        reading: None,
        saving: false,
        error: None,
        nudge: 0,
        ownership: None,
    });
    runtime.state.mobile.detail = true;
}

fn server_pages() -> Vec<(&'static str, SettingsSection, SettingsPage)> {
    let original = ServerProfile {
        name: "A server with a rather long name".into(),
        description: "We draw windows.".into(),
        ..Default::default()
    };
    let emoji = EmojiPage::new(
        vec![ServerEmoji {
            id: "e1".into(),
            name: "a_rather_long_emoji_name".into(),
            available: true,
            ..Default::default()
        }],
        GuildSettings::default(),
    );
    let mut stickers = StickersPage::new(
        vec![ServerSticker {
            id: "s1".into(),
            form: StickerForm {
                name: "Hi".into(),
                tags: "wave".into(),
                description: "Friendly wave".into(),
            },
            format: 1,
            available: true,
            ..Default::default()
        }],
        GuildSettings::default(),
    );
    stickers.draft = Some(StickerDraft::default());
    let mut sounds = SoundboardPage::new(
        vec![ServerSound {
            id: "snd1".into(),
            form: SoundForm {
                name: "Airhorn".into(),
                volume_pct: 80,
                emoji_name: None,
            },
            available: true,
            ..Default::default()
        }],
        GuildSettings::default(),
    );
    sounds.draft = Some(SoundDraft::default());
    let integrations = IntegrationsPage {
        webhooks: Some(vec![ServerWebhook {
            id: "wh1".into(),
            kind: 1,
            channel_id: Some("c1".into()),
            name: "A webhook with a long name".into(),
            token: None,
            ..Default::default()
        }]),
        integrations: Some(vec![ServerIntegration {
            id: "i1".into(),
            name: "GitHub Bot".into(),
            kind: "discord".into(),
            enabled: true,
            account_name: Some("organisation".into()),
            ..Default::default()
        }]),
        ..Default::default()
    };
    vec![
        (
            "server profile",
            SettingsSection::Profile,
            SettingsPage::Profile(Box::new(ProfilePage::new(original))),
        ),
        (
            "emoji",
            SettingsSection::Emoji,
            SettingsPage::Emoji(Box::new(emoji)),
        ),
        (
            "stickers",
            SettingsSection::Stickers,
            SettingsPage::Stickers(Box::new(stickers)),
        ),
        (
            "soundboard",
            SettingsSection::Soundboard,
            SettingsPage::Soundboard(Box::new(sounds)),
        ),
        (
            "integrations",
            SettingsSection::Integrations,
            SettingsPage::Integrations(Box::new(integrations)),
        ),
        (
            "template",
            SettingsSection::Template,
            SettingsPage::Template(Box::<TemplatePage>::default()),
        ),
        (
            "access",
            SettingsSection::Access,
            SettingsPage::Access(Box::new(AccessPage::new(ServerAccess {
                rules_on: true,
                rules: vec!["Be respectful to everyone in the server".into()],
                ..ServerAccess::default()
            }))),
        ),
        (
            "automod",
            SettingsSection::AutoMod,
            SettingsPage::AutoMod(Box::new(AutoModPage::new(vec![AutoModRule {
                id: "1".into(),
                name: "A rule with a long name that goes on".into(),
                block: true,
                ..AutoModRule::default()
            }]))),
        ),
        (
            "automod rule",
            SettingsSection::AutoMod,
            SettingsPage::AutoMod(Box::new(AutoModPage {
                open: Some(RuleDraft::new(AutoModTrigger::Words)),
                ..AutoModPage::default()
            })),
        ),
        (
            "community",
            SettingsSection::Community,
            SettingsPage::Community(Box::new(CommunityPage::new(ServerCommunity::default()))),
        ),
        (
            "roles",
            SettingsSection::Roles,
            SettingsPage::Roles(Box::new(RolesPage {
                original: ServerRoles::default(),
                order: Vec::new(),
                open: None,
                search: String::new(),
                permission_search: String::new(),
                confirm: None,
                adding: None,
            })),
        ),
    ]
}

#[test]
fn server_settings_pages_fit() {
    let mut report = Vec::new();
    for (name, section, page) in server_pages() {
        let mut runtime = phone();
        server_page(&mut runtime, section, page);
        settle(&mut runtime);
        let mut wrong = past_the_sides(&runtime);
        wrong.extend(reach(&mut runtime, "mobile/back").err());
        report.extend(wrong.into_iter().map(|wrong| format!("{name}: {wrong}")));
    }
    assert!(report.is_empty(), "\n{}", report.join("\n"));
}

#[test]
fn channel_settings_pages_fit() {
    let mut report = Vec::new();
    for section in [ChannelSection::Overview, ChannelSection::Permissions] {
        let mut runtime = phone();
        let settings = ChannelSettings {
            private: false,
            name: "general".into(),
            topic: "Say hi".into(),
            slowmode: 0,
            nsfw: false,
            rtc_region: None,
            voice_regions: vec![].into(),
            voice_regions_unavailable: false,
        };
        let overwrites = Overwrites::new(
            vec![ChannelOverwrite {
                id: SERVER.into(),
                member: false,
                allow: 0,
                deny: 0,
            }],
            SERVER.into(),
        );
        runtime.state.client.app.state.channel_settings = Some(ChannelSettingsScreen {
            room: "discord:1400000000000000100:1".into(),
            server: SERVER.into(),
            kind: ChannelKind::Text,
            section,
            overview: Some((settings.clone(), settings)),
            region_override: false,
            region_picker: false,
            permissions: overwrites,
            saving: false,
            error: None,
            nudge: 0,
        });
        runtime.state.mobile.detail = true;
        settle(&mut runtime);
        let mut wrong = past_the_sides(&runtime);
        wrong.extend(reach(&mut runtime, "mobile/back").err());
        report.extend(
            wrong
                .into_iter()
                .map(|wrong| format!("{section:?}: {wrong}")),
        );
    }
    assert!(report.is_empty(), "\n{}", report.join("\n"));
}

/// A search of the open conversation, made one that can be searched.
fn searched(runtime: &mut Runtime<Window>) {
    conversation(runtime);
    let room = room(runtime);
    let state = &mut runtime.state.client.app.state;
    if let Some(open) = state.rooms.iter_mut().find(|open| open.id == room) {
        Arc::make_mut(open).capabilities.insert(Capability::Search);
    }
    state.search = Some(Search {
        place: state.search_place().expect("a place to search"),
        query: "has: link hello".into(),
        sort: SearchSort::Newest,
        words: "hello".into(),
        total: 0,
        page: 0,
        results: Vec::new(),
        loading: false,
        indexing: false,
        indexing_older: false,
        show_hidden: false,
        error: None,
    });
    runtime.state.search_input.replace_text("has: link hello");
}

#[test]
fn panels_over_the_conversation_fit_and_close() {
    check(&[
        Case {
            name: "Pins",
            card: "pins",
            open: |runtime| {
                conversation(runtime);
                let room = room(runtime);
                runtime.state.client.app.state.pins = Some(Pins {
                    room,
                    messages: Some(Ok(Vec::new())),
                });
            },
            controls: &[],
            close: Close::Key("mobile/back"),
        },
        Case {
            name: "Search results",
            card: "search",
            open: |runtime| {
                searched(runtime);
            },
            controls: &["search/filters-open"],
            close: Close::Key("mobile/back"),
        },
        Case {
            name: "Search filters",
            card: "search/filters",
            open: |runtime| {
                searched(runtime);
                settle(runtime);
                press(runtime, "search/filters-open");
            },
            controls: &[
                "search/filters/from",
                "search/filters/pinned",
                "search/filters/clear",
                "search/filters/apply",
            ],
            close: Close::Key("search/filters/close"),
        },
        Case {
            name: "Profile",
            card: "profile",
            open: |runtime| {
                signed_in(runtime);
                conversation(runtime);
                runtime.state.client.app.state.profile = Some(Arc::new(ProfileView {
                    profile: Profile {
                        id: "2".into(),
                        name: "Bea".into(),
                        handle: "bea".into(),
                        ..Default::default()
                    },
                    large: false,
                    ..Default::default()
                }));
            },
            controls: &["profile/enlarge"],
            close: Close::Key("mobile/back"),
        },
        Case {
            name: "Inbox",
            card: "inbox/panel",
            open: |runtime| {
                conversation(runtime);
                runtime.state.inbox_ui.open = true;
            },
            controls: &[],
            close: Close::Key("mobile/back"),
        },
    ]);
}

#[test]
fn pickers_fit_and_close() {
    check(&[
        Case {
            name: "Emoji picker",
            card: "picker/modal",
            open: |runtime| {
                conversation(runtime);
                press(runtime, "composer/emoji-toggle");
            },
            controls: &["picker/emoji/search"],
            close: Close::Key("picker/close"),
        },
        Case {
            name: "Apps",
            card: "composer/apps-panel",
            open: |runtime| {
                conversation(runtime);
                runtime.state.composer_tools.apps_open = true;
            },
            controls: &["composer/apps-search"],
            close: Close::Outside,
        },
    ]);
}

#[test]
fn screens_in_the_conversations_place_fit() {
    let mut report = Vec::new();
    for screen in ["friends", "discover", "browse"] {
        let mut runtime = phone();
        signed_in(&mut runtime);
        let server = runtime.state.client.state().servers[0].id.clone();
        let state = &mut runtime.state.client.app.state;
        match screen {
            "friends" => {
                state.navigation = Navigation::DirectMessages;
                state.dm_screen = Some(DmScreen::Friends);
                state.selected = None;
            }
            "discover" => {
                state.navigation = Navigation::DirectMessages;
                state.dm_screen = Some(DmScreen::Discover);
                state.selected = None;
            }
            _ => {
                state.browse = Some(BrowseChannels {
                    server,
                    rows: Vec::new(),
                });
            }
        }
        runtime.state.mobile.pane = icebreak_rune_kit::window_mobile::Pane::Conversation;
        settle(&mut runtime);
        report.extend(
            past_the_sides(&runtime)
                .into_iter()
                .map(|wrong| format!("{screen}: {wrong}")),
        );
    }
    assert!(report.is_empty(), "\n{}", report.join("\n"));
}

#[test]
fn a_thread_beside_the_conversation_fits() {
    let mut runtime = phone();
    conversation(&mut runtime);
    let room = room(&runtime);
    runtime.state.client.app.state.aside = Some(Aside {
        room,
        ready: true,
        ..Default::default()
    });
    settle(&mut runtime);
    let wrong = past_the_sides(&runtime);
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    assert!(runtime.find("aside/panel").is_some());
}
