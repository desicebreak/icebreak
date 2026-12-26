//! Headless tests for Server & Channel Management, Invites, Browse Channels,
//! Server Discovery, and Onboarding.

use std::sync::Arc;

use icebreak_app_state::{
    Action, BrowseChannels, BrowsedChannel, BrowsedKind, InviteDialog, LeaveDialog, Navigation,
    OnboardingScreen, OverlayAction,
};
use icebreak_model::chat::{DiscoverableServer, InvitePreview};
use icebreak_protocol::chat::{
    OnboardingOption, OnboardingPrompt, VerificationAnswer, VerificationField, VerificationForm,
    VerificationKind,
};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn type_into(runtime: &mut Runtime<Window>, text: &str) {
    for ch in text.chars() {
        runtime.key(KeyEvent {
            key: Key::Text(ch.to_string()),
            mods: Mods::default(),
        });
    }
    runtime.frame(1.0 / 60.0);
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

#[test]
fn join_and_create_server_modals_switch_and_close_on_escape() {
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        state.primary_mut().signed_in = Some("@alice:example.org".into());
        state.preview = false;
        state.discord_mut().online = true;
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    press(&mut runtime, "rail/add-server");
    assert!(runtime.find("server/join-modal").is_some());

    // Populate an invite preview and verify it renders.
    {
        let join = runtime
            .state
            .client
            .app
            .state
            .join
            .as_mut()
            .expect("join dialog open");
        join.preview = Some(InvitePreview {
            code: "icebreak".into(),
            server: "discord:77".into(),
            name: "Icebreak Community".into(),
            icon: None,
            room: "discord:77:1".into(),
            channel: "welcome".into(),
            channel_type: 0,
            voice: false,
            members: Some(420),
            online: Some(69),
        });
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("server/join-preview").is_some());

    // Switch from Join Server to Create Server modal.
    press(&mut runtime, "server/switch-create");
    assert!(runtime.state.client.state().join.is_none());
    assert!(runtime.find("server/create-modal").is_some());

    press(&mut runtime, "server/create-name");
    type_into(&mut runtime, "My New Guild");
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .create_server
            .as_ref()
            .map(|d| d.name.as_str()),
        Some("My New Guild")
    );

    // Unfocus input then dismiss modal on Escape.
    escape(&mut runtime);
    if runtime.state.client.state().create_server.is_some() {
        escape(&mut runtime);
    }
    assert!(runtime.state.client.state().create_server.is_none());
}

#[test]
fn server_menu_invite_and_leave_dialogs_work() {
    let mut runtime = preview();
    let server_id = {
        let state = &mut runtime.state.client.app.state;
        // Its menu has boosts to show while Discord is there.
        state.discord_mut().online = true;
        let server =
            std::sync::Arc::make_mut(state.servers.first_mut().expect("preview has a server"));
        server.discord = true;
        server.id.clone()
    };
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::Server(server_id),
        )));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    press(&mut runtime, "server/menu-toggle");
    let menu = runtime
        .state
        .areas
        .menus
        .menu
        .as_ref()
        .expect("the menu is open");
    assert_eq!(menu.under, Some("server/menu-toggle"));
    assert!(runtime.find("menu/list").is_some());
    escape(&mut runtime);
    assert!(runtime.find("menu/list").is_none());

    // Invite modal renders and closes on Escape.
    runtime.state.client.app.state.invite = Some(InviteDialog {
        server: "Preview Server".into(),
        room: "discord:1:2".into(),
        channel: "general".into(),
        voice: false,
        max_age: 604_800,
        max_uses: 0,
        link: Some("https://discord.gg/abc123".into()),
        making: false,
        invited: Vec::new(),
        error: None,
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("invite/modal").is_some());
    escape(&mut runtime);
    assert!(runtime.state.client.state().invite.is_none());

    // Leave modal toggles silent option for groups and closes on cancel.
    runtime.state.client.app.state.leave = Some(LeaveDialog {
        place: "discord:dm:5".into(),
        name: "Squad".into(),
        group: true,
        silent: false,
        leaving: false,
        error: None,
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("leave/modal").is_some());
    press(&mut runtime, "leave/silent");
    assert!(
        runtime
            .state
            .client
            .state()
            .leave
            .as_ref()
            .is_some_and(|d| d.silent)
    );
    press(&mut runtime, "leave/cancel");
    assert!(runtime.state.client.state().leave.is_none());
}

#[test]
fn discover_and_browse_channels_screens_render_and_interact() {
    let mut runtime = preview();
    press(&mut runtime, "rail/discover");
    assert!(runtime.find("discover/screen").is_some());

    {
        let disc = runtime
            .state
            .client
            .app
            .state
            .discover
            .as_mut()
            .expect("discover state open");
        disc.guilds.push(DiscoverableServer {
            id: "guild-42".into(),
            name: "Rustaceans".into(),
            description: "Systems programming community".into(),
            icon: None,
            splash: None,
            members: 50_000,
            online: 4_200,
            vanity_url: Some("rust".into()),
            verified: true,
            partnered: false,
        });
        disc.total = 1;
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("discover/guild/guild-42").is_some());

    press(&mut runtime, "discover/cat/1");
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .discover
            .as_ref()
            .map(|d| d.category),
        Some(1)
    );

    // Browse Channels screen.
    let server_id = runtime.state.client.state().servers[0].id.clone();
    {
        let state = &mut runtime.state.client.app.state;
        Arc::make_mut(&mut state.servers[0]).community = true;
        state.browse = Some(BrowseChannels {
            server: server_id,
            rows: vec![BrowsedChannel {
                id: "discord:1:10".into(),
                name: "announcements".into(),
                topic: "Important updates".into(),
                kind: BrowsedKind::Announcement,
                followed: true,
                by_category: false,
            }],
        });
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("browse/screen").is_some());
    assert!(runtime.find("browse/row/discord:1:10").is_some());
}

#[test]
fn onboarding_flow_selects_option_advances_agrees_to_rules_and_dismisses() {
    let mut runtime = preview();
    runtime.state.client.app.state.onboarding = Some(OnboardingScreen {
        server: "discord:1".into(),
        server_name: "Community Hub".into(),
        prompts: vec![OnboardingPrompt {
            id: "p1".into(),
            title: "Pick your interests".into(),
            single_select: false,
            required: true,
            in_onboarding: true,
            options: vec![OnboardingOption {
                id: "o1".into(),
                title: "Rust".into(),
                description: "Systems language".into(),
                emoji: None,
            }],
        }],
        verification: Some(VerificationForm {
            version: None,
            description: Some("Read the server rules".into()),
            fields: vec![VerificationField {
                kind: VerificationKind::Terms,
                label: "Server Rules".into(),
                required: true,
                values: vec!["Be kind".into()],
                choices: vec![],
                answer: Some(VerificationAnswer::Terms(false)),
            }],
        }),
        ..OnboardingScreen::default()
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("onboarding/screen").is_some());
    press(&mut runtime, "onboarding/opt/p1/o1");
    press(&mut runtime, "onboarding/next");
    assert!(
        runtime
            .state
            .client
            .state()
            .onboarding
            .as_ref()
            .is_some_and(|o| o.on_verification())
    );
    press(&mut runtime, "onboarding/terms/0");
    assert!(
        runtime
            .state
            .client
            .state()
            .onboarding
            .as_ref()
            .is_some_and(|o| o.can_advance())
    );
    press(&mut runtime, "onboarding/dismiss");
    assert!(runtime.state.client.state().onboarding.is_none());
}
