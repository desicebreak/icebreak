//! Server Profile's games, which come after the page, and its search; and
//! Engagement's widget.

use super::*;
use icebreak_app_state::{ProfileInput, ProfilePage};
use icebreak_protocol::chat::{ServerGame, ServerWidget};

fn game(id: &str) -> ServerGame {
    ServerGame {
        id: id.into(),
        name: format!("Game {id}"),
        cover: Some(format!("https://cdn/{id}.png")),
    }
}

fn input(app: &mut Application, input: ProfileInput) -> Vec<Effect> {
    app.dispatch(Action::Settings(SettingsAction::ServerProfile(input)))
}

fn page(app: &Application) -> &ProfilePage {
    match &app.state.server_settings.as_ref().unwrap().page {
        Some(SettingsPage::Profile(page)) => page,
        _ => panic!("Server Profile"),
    }
}

fn opened() -> Application {
    let mut app = managing();
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    loaded(&mut app, "Test");
    app
}

#[test]
fn games_come_after_the_page_and_a_search_takes_their_place() {
    let mut app = opened();
    assert!(page(&app).games.top.is_none(), "still asked");
    for server in ["discord:11", "discord:10"] {
        app.apply(Event::Server(ServerEvent::ServerGames {
            server: server.into(),
            top: Ok(vec!["7".into(), "8".into()]),
            games: vec![game("7"), game("8")],
        }));
        assert_eq!(page(&app).games.top.is_some(), server == "discord:10");
    }
    assert_eq!(page(&app).games.covers().count(), 2);

    let effects = input(&mut app, ProfileInput::FindGames("fac".into()));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::FindServerGames { server, query }))]
            if server == "discord:10" && query == "fac"
    ));
    assert!(page(&app).games.offered().is_empty(), "it looks");
    let found = |app: &mut Application, query: &str, ids: &[&str], whole| {
        app.apply(Event::Server(ServerEvent::ServerGamesFound {
            server: "discord:10".into(),
            query: query.into(),
            result: Ok(ids.iter().map(|id| game(id)).collect()),
            whole,
        }));
    };
    found(&mut app, "fa", &["1"], true);
    assert!(page(&app).games.offered().is_empty(), "typed over since");
    found(&mut app, "fac", &[], false);
    assert!(page(&app).games.found.is_none(), "none yet isn't none");
    found(&mut app, "fac", &["9"], false);
    found(&mut app, "fac", &["9", "4"], true);
    assert_eq!(page(&app).games.offered(), ["9", "4"]);
    // Typing on keeps them until the longer name's come.
    input(&mut app, ProfileInput::FindGames("fact".into()));
    found(&mut app, "fact", &[], false);
    assert_eq!(page(&app).games.offered(), ["9", "4"]);
    found(&mut app, "fact", &[], true);
    assert!(page(&app).games.offered().is_empty());
    assert!(page(&app).games.found.is_some(), "no games match");

    // A game found stays named once the search is cleared.
    input(&mut app, ProfileInput::Game("9".into()));
    assert!(input(&mut app, ProfileInput::FindGames(String::new())).is_empty());
    assert_eq!(page(&app).games.offered(), ["7", "8"]);
    assert!(page(&app).games.game("9").is_some());

    let ServerSettingsChange::Profile { games, banner, .. } =
        saved(app.dispatch(Action::Settings(SettingsAction::SaveServerSettings)))
    else {
        panic!("Server Profile's change");
    };
    assert_eq!((games, banner), (Some(vec!["9".into()]), None));
    // Nothing changes while Discord takes it, and the games stay after.
    input(&mut app, ProfileInput::Banner(0xff1c90));
    assert_eq!(page(&app).banner, None);
    let mut now = profile("Test");
    now.games = vec!["9".into()];
    app.apply(Event::Server(ServerEvent::ServerSettingsSaved {
        server: "discord:10".into(),
        result: Ok(ServerSettingsPage::Profile(now)),
    }));
    assert_eq!(page(&app).games.offered(), ["7", "8"]);
    assert!(page(&app).change().is_none());
}

#[test]
fn engagement_saves_the_widget_and_follows_a_change_elsewhere() {
    let widget = |enabled, channel: Option<&str>| ServerWidget {
        enabled,
        channel: channel.map(str::to_owned),
    };
    let mut app = guild_page(
        SettingsSection::Engagement,
        GuildSettings {
            widget: Some(widget(false, None)),
            ..Default::default()
        },
    );
    app.dispatch(Action::Settings(SettingsAction::ToggleServerSetting(
        SettingsToggle::Widget,
    )));
    app.dispatch(Action::Settings(SettingsAction::ChooseServerSetting(
        SettingsChoice::WidgetChannel(Some("11".into())),
    )));
    let ServerSettingsChange::Guild {
        widget: saved,
        features,
        ..
    } = saved(app.dispatch(Action::Settings(SettingsAction::SaveServerSettings)))
    else {
        panic!("a guild change");
    };
    assert_eq!((saved, features), (Some(widget(true, Some("11"))), None));
}
