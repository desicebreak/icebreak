//! Server Profile: the server's name, icon, banner, traits, description,
//! games and who may see it, as Discord's client shows them on that page
//! and saves them with `PATCH /guilds/{id}/profile`. The games offered come
//! after the page: what the members play, or a search's.

use super::*;
use icebreak_app_state::state::server_settings::profile::{ProfileInput, ProfilePage};
use icebreak_protocol::chat::ServerGame;

#[doc(hidden)]
pub trait ServerSettingsProfileActions {
    /// Something done on Server Profile.
    fn profile_input(&mut self, input: ProfileInput) -> Vec<Effect>;
    /// What the members play, and what those games are called.
    fn server_games(
        &mut self,
        server: &str,
        top: Result<Vec<String>, String>,
        games: Vec<ServerGame>,
    );
    /// The games a search found so far, unless another was typed since; while
    /// it has none yet, the last one's stay.
    fn server_games_found(
        &mut self,
        server: &str,
        query: &str,
        result: Result<Vec<ServerGame>, String>,
        whole: bool,
    );
}

/// The open Server Profile, if it's this server's.
fn profile<'a>(app: &'a mut Application, server: &str) -> Option<&'a mut ProfilePage> {
    let settings = app.state.server_settings.as_mut()?;
    match settings.page.as_mut()? {
        Page::Profile(page) if settings.server == server => Some(page),
        _ => None,
    }
}

impl ServerSettingsProfileActions for Application {
    fn profile_input(&mut self, input: ProfileInput) -> Vec<Effect> {
        // A search changes nothing, so it goes on while Discord saves.
        if let ProfileInput::FindGames(query) = input {
            let server = self.state.server_settings.as_ref().map(|s| &s.server);
            let Some(server) = server.cloned() else {
                return vec![];
            };
            let Some(page) = profile(self, &server) else {
                return vec![];
            };
            page.games.query.clone_from(&query);
            // The last query's games stay until this one's come.
            page.games.found.take_if(|found| found.is_err());
            if !page.games.searching() {
                page.games.found = None;
                return vec![];
            }
            return vec![Effect::Backend(Command::Server(
                ServerCommand::FindServerGames { server, query },
            ))];
        }
        let Some(Page::Profile(page)) = self.editable_page() else {
            return vec![];
        };
        match input {
            ProfileInput::Banner(color) => page.banner = Some(color),
            ProfileInput::TraitEmoji(at, emoji) => {
                if let Some(known) = page.traits.get_mut(at) {
                    known.emoji = emoji;
                }
            }
            ProfileInput::Game(id) => page.toggle_game(id),
            ProfileInput::TogglePrivate => page.private = !page.private,
            ProfileInput::FindGames(_) => {}
        }
        vec![]
    }

    fn server_games(
        &mut self,
        server: &str,
        top: Result<Vec<String>, String>,
        games: Vec<ServerGame>,
    ) {
        if let Some(page) = profile(self, server) {
            page.games.top = Some(top);
            page.games.learn(games);
        }
    }

    fn server_games_found(
        &mut self,
        server: &str,
        query: &str,
        result: Result<Vec<ServerGame>, String>,
        whole: bool,
    ) {
        if !whole && result.as_ref().is_ok_and(Vec::is_empty) {
            return;
        }
        if let Some(page) = profile(self, server).filter(|page| page.games.query == query) {
            page.games.found = Some(result.map(|games| {
                let ids = games.iter().map(|game| game.id.clone()).collect();
                page.games.learn(games);
                ids
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use icebreak_app_state::state::server_settings::profile::{GAMES_LIMIT, NAME_LIMIT};
    use icebreak_protocol::chat::{ServerProfile, ServerSettingsChange, ServerTrait};

    fn page() -> ProfilePage {
        ProfilePage::new(ServerProfile {
            name: "Crew".into(),
            icon: Some("https://cdn/icon.png".into()),
            visibility: 3,
            ..Default::default()
        })
    }

    #[test]
    fn a_page_changes_only_what_the_draft_does() {
        let mut page = page();
        assert!(page.change().is_none());
        page.write(SettingsText::Name, " Crew ".into());
        assert!(page.change().is_none(), "spaces at the ends don't count");
        page.write(SettingsText::Description, "Hi".into());
        page.icon = PictureEdit::Reset;
        let Some(ServerSettingsChange::Profile {
            name,
            description,
            icon,
            banner,
            traits,
            games,
            visibility,
        }) = page.change()
        else {
            panic!("a change");
        };
        assert_eq!((name, description.as_deref()), (None, Some("Hi")));
        assert!(matches!(icon, Some(None)));
        assert_eq!(
            (banner, traits, games, visibility),
            (None, None, None, None)
        );
        page.undo();
        assert!(page.change().is_none());
        assert_eq!(page.description, "");
    }

    #[test]
    fn a_name_discord_refuses_holds_the_save_back() {
        let mut page = page();
        page.write(SettingsText::Name, "C".into());
        assert!(page.problem().is_some());
        page.write(SettingsText::Name, "C".repeat(NAME_LIMIT + 1));
        assert!(page.problem().is_some());
        page.write(SettingsText::Name, "Co".into());
        assert!(page.problem().is_none());
    }

    #[test]
    fn a_change_elsewhere_follows_unless_the_draft_changed_it() {
        let mut page = page();
        page.follow("Crew 2".into(), None);
        assert_eq!(page.name, "Crew 2");
        assert!(page.change().is_none());
        page.write(SettingsText::Name, "Mine".into());
        page.follow("Crew 3".into(), None);
        assert_eq!(page.name, "Mine");
        assert_eq!(page.original.name, "Crew 3");
    }

    #[test]
    fn traits_save_without_the_empty_places_and_need_words() {
        let mut page = page();
        page.write(SettingsText::Trait(3), " Late nights ".into());
        page.traits[1].emoji = Some("🐛".into());
        assert!(page.problem().is_some(), "an emoji alone");
        page.write(SettingsText::Trait(1), "Bugs".into());
        assert!(page.problem().is_none());
        let Some(ServerSettingsChange::Profile {
            traits: Some(traits),
            ..
        }) = page.change()
        else {
            panic!("the traits");
        };
        let bugs = ServerTrait {
            emoji: Some("🐛".into()),
            label: "Bugs".into(),
        };
        assert_eq!(traits[0], bugs);
        assert_eq!((traits[1].label.as_str(), traits.len()), ("Late nights", 2));
        page.write(SettingsText::Trait(9), "Nowhere".into());
    }

    #[test]
    fn games_stop_at_discords_limit_and_private_goes_back_to_public() {
        let mut page = page();
        for id in 0..GAMES_LIMIT + 3 {
            page.toggle_game(id.to_string());
        }
        assert_eq!(page.chosen.len(), GAMES_LIMIT);
        page.toggle_game("0".into());
        assert_eq!(page.chosen.len(), GAMES_LIMIT - 1);
        page.undo();
        assert!(!page.private, "taking applications is public");
        let visibility = |page: &ProfilePage| match page.change() {
            Some(ServerSettingsChange::Profile { visibility, .. }) => visibility,
            _ => None,
        };
        page.private = true;
        assert_eq!(visibility(&page), Some(2));
        page.original.visibility = 2;
        assert_eq!(visibility(&page), None);
        page.private = false;
        assert_eq!(visibility(&page), Some(1));
    }
}
