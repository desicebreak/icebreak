//! Access, AutoMod and Community.

use super::*;
use icebreak_app_state::{AccessInput, AutoModInput, CommunityInput, RuleText};
use icebreak_protocol::chat::{
    AutoModRule, AutoModTrigger, CommunityChange, JoinWay, ServerAccess, ServerCommunity,
    ServerSettingsExtraAction, ServerSettingsExtraOutcome,
};

/// The settings open at `section`, with `page` from Discord.
fn open(mut app: Application, section: SettingsSection, page: ServerSettingsPage) -> Application {
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
        section,
    )));
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section,
        result: Ok(page),
    }));
    app
}

fn administrating() -> Application {
    let mut app = discord_server();
    // Discord's Administrator.
    grant_mods(&mut app, 1 << 3);
    app
}

fn automod(app: &mut Application, input: AutoModInput) -> Vec<Effect> {
    app.dispatch(Action::Settings(SettingsAction::AutoMod(input)))
}

fn page(app: &Application) -> &icebreak_app_state::AutoModPage {
    match &app.state.server_settings.as_ref().unwrap().page {
        Some(SettingsPage::AutoMod(page)) => page,
        _ => panic!("expected AutoMod"),
    }
}

fn rule(id: &str) -> AutoModRule {
    AutoModRule {
        id: id.into(),
        name: "No spoilers".into(),
        enabled: true,
        words: vec!["finale*".into()],
        block: true,
        ..AutoModRule::default()
    }
}

#[test]
fn automod_makes_a_rule_through_the_bar_and_keeps_it_open() {
    let mut app = open(
        managing(),
        SettingsSection::AutoMod,
        ServerSettingsPage::AutoMod(vec![rule("5")]),
    );
    automod(&mut app, AutoModInput::New(AutoModTrigger::Words));
    let settings = app.state.server_settings.as_ref().unwrap();
    assert!(settings.changed() && !settings.ready(), "no words yet");
    automod(
        &mut app,
        AutoModInput::Write(RuleText::Words, "bad, worse".into()),
    );
    // Without Time out members, it can't time anyone out.
    automod(&mut app, AutoModInput::Timeout(Some(60)));
    // Another rule waits for Save or Reset.
    automod(&mut app, AutoModInput::Open("5".into()));
    assert_eq!(app.state.server_settings.as_ref().unwrap().nudge, 1);

    let ServerSettingsChange::AutoMod(sent) =
        saved(app.dispatch(Action::Settings(SettingsAction::SaveServerSettings)))
    else {
        panic!("AutoMod's change");
    };
    assert_eq!(sent.words, ["bad", "worse"]);
    assert!(sent.id.is_empty() && sent.timeout.is_none() && sent.block);
    app.apply(Event::Server(ServerEvent::ServerSettingsSaved {
        server: "discord:10".into(),
        result: Ok(ServerSettingsPage::AutoModRule(Box::new(AutoModRule {
            id: "6".into(),
            ..*sent
        }))),
    }));
    assert_eq!(page(&app).rules.len(), 2);
    assert_eq!(page(&app).open.as_ref().unwrap().rule.id, "6");
    assert!(!app.state.server_settings.as_ref().unwrap().changed());
}

#[test]
fn automod_switches_rules_at_once_and_asks_before_deleting() {
    let mut app = open(
        managing(),
        SettingsSection::AutoMod,
        ServerSettingsPage::AutoMod(vec![rule("5")]),
    );
    let effects = automod(&mut app, AutoModInput::Enable("5".into(), false));
    assert!(matches!(
        extra_action(&effects),
        Some(ServerSettingsExtraAction::EnableAutoMod { id, on: false }) if id == "5"
    ));
    assert!(
        automod(&mut app, AutoModInput::Delete("5".into())).is_empty()
            && page(&app).confirm.is_none(),
        "one thing at a time"
    );
    let done = |result| {
        Event::Server(ServerEvent::ServerSettingsExtraDone {
            server: "discord:10".into(),
            result,
        })
    };
    app.apply(done(Ok(ServerSettingsExtraOutcome::AutoModChanged(
        Box::new(AutoModRule {
            enabled: false,
            ..rule("5")
        }),
    ))));
    assert!(!page(&app).rules[0].enabled);

    automod(&mut app, AutoModInput::Delete("5".into()));
    automod(&mut app, AutoModInput::Cancel);
    assert!(automod(&mut app, AutoModInput::ConfirmDelete).is_empty());
    automod(&mut app, AutoModInput::Delete("5".into()));
    let effects = automod(&mut app, AutoModInput::ConfirmDelete);
    assert!(matches!(
        extra_action(&effects),
        Some(ServerSettingsExtraAction::DeleteAutoMod { id }) if id == "5"
    ));
    app.apply(done(Ok(ServerSettingsExtraOutcome::AutoModDeleted(
        "5".into(),
    ))));
    assert!(page(&app).rules.is_empty());
}

#[test]
fn access_saves_what_changed_and_discovery_stays_locked() {
    let access = |app: &mut Application, input| {
        app.dispatch(Action::Settings(SettingsAction::Access(input)))
    };
    let mut app = open(
        managing(),
        SettingsSection::Access,
        ServerSettingsPage::Access(ServerAccess::default()),
    );
    access(&mut app, AccessInput::Join(JoinWay::Discoverable));
    assert!(!app.state.server_settings.as_ref().unwrap().changed());
    access(&mut app, AccessInput::Join(JoinWay::Apply));
    access(&mut app, AccessInput::Rules(true));
    assert!(!app.state.server_settings.as_ref().unwrap().ready());
    access(&mut app, AccessInput::AddRule("Be kind".into()));
    let ServerSettingsChange::Access(change) =
        saved(app.dispatch(Action::Settings(SettingsAction::SaveServerSettings)))
    else {
        panic!("Access's change");
    };
    assert_eq!(change.join, Some((JoinWay::Invite, JoinWay::Apply)));
    assert_eq!(change.rules, Some((true, vec!["Be kind".into()])));
    assert_eq!(change.age_restricted, None);
}

#[test]
fn community_takes_administrator_and_asks_before_it_goes() {
    let community = |app: &mut Application, input| {
        app.dispatch(Action::Settings(SettingsAction::Community(input)))
    };
    let off = || ServerSettingsPage::Community(ServerCommunity::default());
    let ready = |app: &mut Application| {
        community(app, CommunityInput::Agree(true));
        community(app, CommunityInput::Enable)
    };
    let mut app = open(managing(), SettingsSection::Community, off());
    assert!(ready(&mut app).is_empty(), "Manage Server isn't enough");

    let mut app = open(administrating(), SettingsSection::Community, off());
    assert!(matches!(
        saved(ready(&mut app)),
        ServerSettingsChange::Community(CommunityChange::Enable {
            rules_channel: None,
            ..
        })
    ));
    app.apply(Event::Server(ServerEvent::ServerSettingsSaved {
        server: "discord:10".into(),
        result: Ok(ServerSettingsPage::Community(ServerCommunity {
            on: true,
            ..ServerCommunity::default()
        })),
    }));
    assert!(community(&mut app, CommunityInput::Disable).is_empty());
    assert!(matches!(
        saved(community(&mut app, CommunityInput::ConfirmDisable)),
        ServerSettingsChange::Community(CommunityChange::Disable)
    ));
}
