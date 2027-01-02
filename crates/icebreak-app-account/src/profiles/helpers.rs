//! What a profile asks of the plugins and the other profiles kept, and how it is filled in.

use super::*;
pub(super) trait ProfilesHelpers {
    /// Opens a Discord profile named only by its user id, as behind a
    /// `/users/{id}` link. The id stands in as the name until the fetch
    /// fills the card; the open room when it is Discord's is the context
    /// for a server profile, and a DM makes Discord answer with their
    /// main profile when there is no such room.
    fn show_linked_discord_profile(&mut self, user: String, large: bool) -> Vec<Effect>;
    /// `profile` with what plugins say about how that person looks.
    ///
    /// §17.2's `identity.decorate`: one answer per (person, server), kept by
    /// the plugin system, and applied here because the card is the surface
    /// that shows a person today. A card opened before the answer comes is
    /// drawn as Icebreak knows them and drawn again when it does.
    #[cfg(feature = "plugins")]
    fn plugin_dressed(
        &mut self,
        room: &str,
        profile: icebreak_model::chat::Profile,
    ) -> icebreak_model::chat::Profile;
    /// The same without the plugin system: nothing decorates a card.
    #[cfg(not(feature = "plugins"))]
    fn plugin_dressed(
        &self,
        _room: &str,
        profile: icebreak_model::chat::Profile,
    ) -> icebreak_model::chat::Profile;
    /// Keeps a profile that's the account's own for its card: the main one.
    /// A server's says when they joined it, and its banner, bio and theme
    /// win over the main profile's, so a card opened in a server is left out.
    fn keep_own_profile(&mut self, user: &str, profile: &Profile);
    /// What the full profile's open tabs still want from Discord. A wishlist
    /// that failed is asked for again when the tab or the profile comes back.
    fn ask_open_tabs(&mut self) -> Vec<Effect>;
    /// The profiles on screen of `user` waiting for Discord's.
    fn loading_profiles(&mut self, user: &str) -> impl Iterator<Item = &mut ProfileView>;
}

impl ProfilesHelpers for Application {
    fn show_linked_discord_profile(&mut self, user: String, large: bool) -> Vec<Effect> {
        if !self.state.discord().online
            || user.is_empty()
            || !user.bytes().all(|byte| byte.is_ascii_digit())
        {
            return vec![];
        }
        let room = self
            .state
            .selected_room()
            .filter(|room| {
                room.network
                    .info()
                    .accounts
                    .contains(AccountCapability::Profiles)
            })
            .map(|room| room.id.clone())
            .or_else(|| {
                self.state
                    .rooms
                    .iter()
                    .find(|room| {
                        room.network
                            .info()
                            .accounts
                            .contains(AccountCapability::Profiles)
                            && room.direct
                    })
                    .map(|room| room.id.clone())
            })
            .or_else(|| {
                self.state
                    .rooms
                    .iter()
                    .find(|room| {
                        room.network
                            .info()
                            .accounts
                            .contains(AccountCapability::Profiles)
                    })
                    .map(|room| room.id.clone())
            });
        let Some(room) = room else {
            return vec![];
        };
        self.open_profile(
            room,
            Profile {
                id: user.clone(),
                name: user,
                ..Default::default()
            },
            large,
        )
    }

    #[cfg(feature = "plugins")]
    fn plugin_dressed(
        &mut self,
        room: &str,
        mut profile: icebreak_model::chat::Profile,
    ) -> icebreak_model::chat::Profile {
        self.tap_plugins_identify(room, &mut profile);
        profile
    }

    #[cfg(not(feature = "plugins"))]
    fn plugin_dressed(
        &self,
        _room: &str,
        profile: icebreak_model::chat::Profile,
    ) -> icebreak_model::chat::Profile {
        profile
    }

    fn keep_own_profile(&mut self, user: &str, profile: &Profile) {
        if self.state.discord().user.as_deref() == Some(user) && profile.joined.is_none() {
            self.state.discord_mut().profile = Some(Arc::new(profile.clone()));
        }
    }

    fn ask_open_tabs(&mut self) -> Vec<Effect> {
        if self.state.preview {
            return vec![];
        }
        // A DM's panel shows some of each tab, so it has them open at once.
        let full = self.state.profile.as_mut().filter(|view| view.large);
        let panel = self.state.panel_profile.as_mut();
        [full, panel]
            .into_iter()
            .flatten()
            .filter(|view| wants_more(view))
            .flat_map(|view| ask_for_tabs(Arc::make_mut(view)))
            .collect()
    }

    fn loading_profiles(&mut self, user: &str) -> impl Iterator<Item = &mut ProfileView> {
        [&mut self.state.profile, &mut self.state.panel_profile]
            .into_iter()
            .filter_map(Option::as_mut)
            .filter(move |view| view.profile.id == user && view.loading)
            .map(Arc::make_mut)
    }
}

/// Whether a tab that's open in `view` has yet to ask for what it shows.
/// Matrix IDs start with `@`; only Discord has these.
fn wants_more(view: &ProfileView) -> bool {
    let profile = &view.profile;
    !profile.id.starts_with('@')
        && ((view.activity_open && !profile.recent_asked && !view.loading)
            || (view.board_open && !profile.board_asked && names_games(&profile.widgets))
            || (view.wishlist_open
                && matches!(profile.wishlist, Wishlist::Unasked | Wishlist::Failed)
                && asks_wishlist(view)))
}

/// A panel leaves a private wishlist, and one that failed, to the tab.
fn asks_wishlist(view: &ProfileView) -> bool {
    view.large
        || (view.profile.wishlist == Wishlist::Unasked
            && view
                .profile
                .wishlist_place
                .as_ref()
                .is_some_and(|place| !place.private))
}

/// What the open tabs of `view` ask Discord for, each once.
fn ask_for_tabs(view: &mut ProfileView) -> Vec<Effect> {
    let wishlist = view.wishlist_open && asks_wishlist(view);
    let profile = &mut view.profile;
    let mut asked = Vec::new();
    if view.activity_open && !profile.recent_asked && !view.loading {
        profile.recent_asked = true;
        asked.push(PeopleCommand::ProfileRecent {
            user: profile.id.clone(),
        });
    }
    if view.board_open && !profile.board_asked && names_games(&profile.widgets) {
        profile.board_asked = true;
        asked.push(PeopleCommand::ProfileBoard {
            user: profile.id.clone(),
            widgets: profile.widgets.clone(),
        });
    }
    if wishlist && matches!(profile.wishlist, Wishlist::Unasked | Wishlist::Failed) {
        match &profile.wishlist_place {
            Some(place) => {
                let id = place.id.clone();
                profile.wishlist = Wishlist::Loading;
                asked.push(PeopleCommand::Wishlist { id });
            }
            // The profile on its way may yet say where it is.
            None if view.loading => {}
            None => profile.wishlist = Wishlist::Loaded(Vec::new()),
        }
    }
    asked
        .into_iter()
        .map(|command| Effect::Backend(Command::People(command)))
        .collect()
}

/// Whether a board has games or applications to name.
pub fn names_games(widgets: &[ProfileWidget]) -> bool {
    widgets
        .iter()
        .any(|widget| !widget.games.is_empty() || widget.application.is_some())
}

/// Puts `profile` on screen in `view`. Presence and activities come from the
/// member list; the profile doesn't carry them.
pub(super) fn fill_profile(view: &mut ProfileView, profile: &Profile) {
    let note = std::mem::take(&mut view.profile.note);
    // What a tab already asked for stays, as long as it's the same list.
    let same_place = view.profile.wishlist_place == profile.wishlist_place;
    let same_board = same_board(&view.profile, profile);
    let mut filled = Profile {
        note: if profile.note.is_empty() {
            note
        } else {
            profile.note.clone()
        },
        presence: profile.presence.or(view.profile.presence),
        activity: profile.activity.clone().or(view.profile.activity.take()),
        activities: std::mem::take(&mut view.profile.activities),
        ..profile.clone()
    };
    filled.recent = std::mem::take(&mut view.profile.recent);
    filled.recent_asked = view.profile.recent_asked;
    filled.recent_came = view.profile.recent_came;
    if same_place {
        filled.wishlist = std::mem::take(&mut view.profile.wishlist);
    }
    if same_board {
        keep_board(&mut filled, &mut view.profile);
    }
    view.profile = filled;
}

/// Whether `new` has the board `old` already asked Discord to name.
pub fn same_board(old: &Profile, new: &Profile) -> bool {
    let game_ids = |widgets: &[ProfileWidget]| -> Vec<String> {
        widgets
            .iter()
            .flat_map(|widget| &widget.games)
            .map(|game| game.id.clone())
            .chain(
                widgets
                    .iter()
                    .filter_map(|widget| widget.application.clone()),
            )
            .collect()
    };
    old.board_asked
        && old.widgets.len() == new.widgets.len()
        && game_ids(&old.widgets) == game_ids(&new.widgets)
}

/// Moves the board `old` asked to name, and its names, to `new`.
pub fn keep_board(new: &mut Profile, old: &mut Profile) {
    new.widgets = std::mem::take(&mut old.widgets);
    new.board_asked = old.board_asked;
    new.board_named = old.board_named;
}

/// What a one-to-one DM knows of its other person's profile.
pub fn dm_profile(room: &ChatRoom, person: String) -> Profile {
    Profile {
        name: room.name.clone(),
        // A username comes with a fetched profile.
        handle: if room
            .network
            .info()
            .accounts
            .contains(AccountCapability::Profiles)
        {
            String::new()
        } else {
            person.clone()
        },
        avatar: room.avatar.clone(),
        decoration: room.decoration.clone(),
        style: room.style.clone(),
        presence: room.presence,
        activity: room.activity.clone(),
        activities: room.activities.clone(),
        id: person,
        ..Default::default()
    }
}
