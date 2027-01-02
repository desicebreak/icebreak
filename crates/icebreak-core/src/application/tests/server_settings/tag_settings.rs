//! Server Tag and Boost Perks' custom invite link.

use super::*;
use icebreak_app_state::TagInput;
use icebreak_protocol::chat::{TagChange, TagProfile};

fn features(list: &[&str]) -> GuildSettings {
    GuildSettings {
        features: list.iter().map(|&feature| feature.into()).collect(),
        ..Default::default()
    }
}

#[test]
fn a_tag_is_saved_from_the_bar_once_the_server_may_have_one() {
    let mut app = managing();
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
        SettingsSection::Tag,
    )));
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section: SettingsSection::Tag,
        result: Ok(ServerSettingsPage::Tag {
            tag: TagProfile::default(),
            settings: features(&[]),
        }),
    }));
    let write = |app: &mut Application, input| {
        app.dispatch(Action::Settings(SettingsAction::Tag(input)));
    };
    write(&mut app, TagInput::Name("CREW".into()));
    assert!(!app.state.server_settings.as_ref().unwrap().changed());

    // The boosts come while the page is open.
    app.apply(Event::Server(ServerEvent::ServerSettingsChanged {
        server: "discord:10".into(),
        settings: Box::new(features(&["GUILD_TAGS"])),
    }));
    write(&mut app, TagInput::Name("C".into()));
    let settings = app.state.server_settings.as_ref().unwrap();
    assert!(settings.changed() && !settings.ready() && !settings.immediate());
    write(&mut app, TagInput::Name("CREW".into()));
    write(&mut app, TagInput::Badge(4));
    write(&mut app, TagInput::Colors(0x91a7ff, 0x4457c4));
    let ServerSettingsChange::Tag(sent) =
        saved(app.dispatch(Action::Settings(SettingsAction::SaveServerSettings)))
    else {
        panic!("a tag");
    };
    assert_eq!(
        sent,
        TagChange {
            tag: Some(Some("CREW".into())),
            badge: 4,
            primary: 0x91a7ff,
            secondary: 0x4457c4,
        }
    );
}

#[test]
fn a_custom_link_is_saved_with_the_rest_of_boost_perks() {
    let mut app = guild_page(
        SettingsSection::BoostPerks,
        GuildSettings {
            premium_tier: 2,
            vanity: Some("old".into()),
            ..Default::default()
        },
    );
    grant_mods(
        &mut app,
        permission::MANAGE_GUILD | permission::CREATE_INSTANT_INVITE,
    );
    let write = |app: &mut Application, text: &str| {
        app.dispatch(Action::Settings(SettingsAction::WriteVanity(text.into())));
    };
    // Below its level the link may only be cleared.
    write(&mut app, "new");
    assert!(!app.state.server_settings.as_ref().unwrap().changed());
    app.apply(Event::Server(ServerEvent::ServerSettingsChanged {
        server: "discord:10".into(),
        settings: Box::new(GuildSettings {
            premium_tier: 3,
            vanity: Some("old".into()),
            ..Default::default()
        }),
    }));
    write(&mut app, "no spaces!");
    assert!(!app.state.server_settings.as_ref().unwrap().ready());
    write(&mut app, "https://discord.gg/new-crew");
    app.dispatch(Action::Settings(SettingsAction::ToggleServerSetting(
        SettingsToggle::ProgressBar,
    )));
    let ServerSettingsChange::Vanity { code, rest } =
        saved(app.dispatch(Action::Settings(SettingsAction::SaveServerSettings)))
    else {
        panic!("a custom link");
    };
    assert_eq!(code.as_deref(), Some("new-crew"));
    assert!(matches!(
        rest.as_deref(),
        Some(ServerSettingsChange::Guild {
            progress_bar: Some(true),
            ..
        })
    ));
}
