//! Profile cards, the profile beside a DM, and role cards.

use crate::*;
use icebreak_app_state::state::profiles::{ACTIVITY_LINKS, ActivityLinks, Kept, Links};
use icebreak_model::chat::RecentActivity;
use icebreak_model::chat::{ProfileWidget, Wishlist};

mod helpers;

pub use helpers::*;
#[doc(hidden)]
pub trait ProfilesActions {
    /// Shows someone in the open conversation, or else a Discord friend.
    fn show_profile(&mut self, user: String, large: bool) -> Vec<Effect>;
    fn show_dm_profile(&mut self, id: String) -> Vec<Effect>;
    fn show_friend_profile(&mut self, user: String, large: bool) -> Vec<Effect>;
    fn show_role(&mut self, role: String) -> Vec<Effect>;
    /// Opens a profile card with what Icebreak knows, and fetches the rest of a
    /// Discord profile.
    fn open_profile(&mut self, room: String, profile: Profile, large: bool) -> Vec<Effect>;
    /// Fills in a profile on screen with the rest Discord sent, or says it
    /// didn't, unless it shows the one kept from before.
    fn show_fetched_profile(
        &mut self,
        user: String,
        result: Result<Profile, String>,
    ) -> Vec<Effect>;
    /// Fills in a profile on screen with the one kept from before, until
    /// Discord's comes.
    fn show_kept_profile(&mut self, user: String, profile: Profile) -> Vec<Effect>;
    /// Asks for the account's own profile, which its card draws from: the
    /// main one, outside any server.
    fn load_own_profile(&self) -> Vec<Effect>;
    /// Gives the profiles on screen of `user` their presence in the server
    /// they're from, which comes apart from the profile.
    fn show_profile_presence(
        &mut self,
        user: &str,
        presence: icebreak_model::chat::Presence,
        activity: Option<String>,
        activities: icebreak_model::chat::Activities,
    );
    /// A tab of the full profile opened: it asks Discord once for what it
    /// shows, and only for the full profile, never for a card.
    fn open_profile_tab(&mut self, tab: ProfileTab) -> Vec<Effect>;
    /// A wishlist came, for the full profile if it's the one it asked for.
    fn profile_wishlist_loaded(&mut self, id: &str, wishlist: &Wishlist);
    fn profile_recent_came(&mut self, user: &str, recent: Vec<RecentActivity>);
    fn profile_board_named(&mut self, user: &str, widgets: Vec<ProfileWidget>);
    /// Gives the profiles on screen of `user` the levels of their badges, which
    /// come after the rest.
    fn show_badge_levels(&mut self, user: &str, badges: Vec<icebreak_model::chat::ProfileBadge>);
    /// Puts the frame the shop described on the profiles of `user` on screen.
    fn show_profile_frame(
        &mut self,
        user: &str,
        frame: &Arc<[icebreak_model::chat::ProfileFrameLayer]>,
    );
    /// Saves this account's note on a Discord user, which the profiles on
    /// screen show at once; Discord keeps no empty notes.
    fn save_note(&mut self, user: String, note: String) -> Vec<Effect>;
    /// A Rich Presence button clicked. Its address is found as Discord's
    /// client finds it: in the presence's own metadata, else in what Discord
    /// gave for the person's activity, else asked of Discord, only on a
    /// click. Found, it asks before it opens; without one for the button,
    /// nothing happens, as in Discord's.
    fn open_activity_button(&mut self, press: ActivityButtonPress) -> Vec<Effect>;
    /// Discord's answer for an activity's buttons: kept, and the button
    /// clicked opens, once asked. One for an activity no longer kept, as
    /// the person's changed since, does nothing. A failure is asked again
    /// on the next click.
    fn activity_links_came(
        &mut self,
        user: &str,
        session: &str,
        application: &str,
        result: Result<Vec<Option<String>>, String>,
    ) -> Vec<Effect>;
    /// Another account, or none: what Discord gave the last one goes.
    fn forget_activity_links(&mut self);
}

impl ProfilesActions for Application {
    fn show_profile(&mut self, user: String, large: bool) -> Vec<Effect> {
        // A message names its sender with the network's prefix, which no
        // member, friend or request goes by.
        let user = match icebreak_model::ids::sender_of(&user) {
            Some(bare) => bare.to_owned(),
            None => user,
        };
        let (Some(room), Some(member)) = (self.state.selected_room(), self.state.person(&user))
        else {
            let effects = self.show_friend_profile(user.clone(), large);
            if self
                .state
                .profile
                .as_ref()
                .is_some_and(|view| view.profile.id == user)
            {
                return effects;
            }
            return self.show_linked_discord_profile(user, large);
        };
        let member = &member;
        let fetched = room
            .network
            .info()
            .accounts
            .contains(AccountCapability::Profiles);
        let role = match member.role {
            Role::Admin => Some("Admin"),
            Role::Moderator => Some("Moderator"),
            Role::Member => None,
        };
        let profile = Profile {
            id: member.id.clone(),
            name: member.name.clone(),
            // A username comes with a fetched profile.
            handle: if fetched {
                String::new()
            } else {
                member.id.clone()
            },
            avatar: member.avatar.clone(),
            decoration: member.decoration.clone(),
            style: member.style.clone(),
            presence: member.presence,
            activity: member.activity.clone(),
            activities: member.activities.clone(),
            // Roles come with a fetched profile too.
            roles: role
                .filter(|_| !fetched)
                .map(|name| ProfileRole {
                    id: name.to_owned(),
                    name: name.into(),
                    color: None,
                })
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let room = room.id.clone();
        self.open_profile(room, profile, large)
    }

    fn show_dm_profile(&mut self, id: String) -> Vec<Effect> {
        let Some((room, person)) = self
            .state
            .rooms
            .iter()
            .filter(|room| room.id == id)
            .find_map(|room| Some((room, room.person.clone()?)))
        else {
            return vec![];
        };
        let profile = dm_profile(room, person);
        let effects = self.open_profile(id, profile, true);
        // The panel beside the DM has most of it already.
        if let Some(panel) = self
            .state
            .panel_profile
            .as_ref()
            .filter(|panel| !panel.loading && panel.note.is_none())
            && let Some(view) = self.state.profile.as_mut()
            && view.profile.id == panel.profile.id
        {
            let view = Arc::make_mut(view);
            view.profile = panel.profile.clone();
            view.kept = view.loading;
        }
        effects
    }

    fn show_friend_profile(&mut self, user: String, large: bool) -> Vec<Effect> {
        let listed = self
            .state
            .profile
            .iter()
            .chain(&self.state.panel_profile)
            .flat_map(|view| &view.profile.friends)
            .find(|friend| friend.id == user);
        let friend = self
            .state
            .discord()
            .friends
            .iter()
            .find(|friend| friend.id == user);
        let Some(name) = friend
            .map(|friend| &friend.name)
            .or(listed.map(|listed| &listed.name))
        else {
            return vec![];
        };
        let profile = Profile {
            id: user.clone(),
            name: name.clone(),
            avatar: friend
                .and_then(|friend| friend.avatar.clone())
                .or_else(|| listed.and_then(|listed| listed.avatar.clone())),
            presence: friend.and_then(|friend| friend.presence),
            activity: friend.and_then(|friend| friend.activity.clone()),
            activities: friend
                .map(|friend| friend.activities.clone())
                .unwrap_or_default(),
            ..Default::default()
        };
        // Their DM's profile is their own; elsewhere, the open
        // server's, as Discord shows someone clicked there.
        let Some(room) = self.state.profile_room(&user).map(str::to_owned) else {
            return vec![];
        };
        self.open_profile(room, profile, large)
    }

    fn show_role(&mut self, role: String) -> Vec<Effect> {
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        // Named as the message shows it, until the backend answers.
        let name = self
            .state
            .messages
            .iter()
            .flat_map(|message| &message.mentions)
            .find(|mention| mention.target == Target::Role(role.clone()))
            .map(|mention| mention.text.trim_start_matches('@').to_owned())
            .unwrap_or_default();
        self.state.role = Some(RoleView {
            id: role.clone(),
            name,
            color: None,
            members: None,
        });
        if self.state.preview
            || !Network::of(&room)
                .info()
                .servers
                .contains(ServerCapability::Roles)
        {
            return vec![];
        }
        vec![Effect::Backend(Command::People(
            PeopleCommand::RoleMembers { room, role },
        ))]
    }

    fn open_profile(&mut self, room: String, profile: Profile, large: bool) -> Vec<Effect> {
        let fetch = Network::of(&room)
            .info()
            .accounts
            .contains(AccountCapability::Profiles)
            && !self.state.preview;
        let user = profile.id.clone();
        let profile = self.plugin_dressed(&room, profile);
        self.state.profile = Some(Arc::new(ProfileView {
            profile,
            large,
            loading: fetch,
            kept: false,
            note: None,
            ..Default::default()
        }));
        if fetch {
            vec![Effect::Backend(Command::People(PeopleCommand::Profile {
                room,
                user,
                effect: self.state.cosmetics.effects,
                frame: self.state.cosmetics.frames,
                badges: self.state.cosmetics.badges,
            }))]
        } else {
            vec![]
        }
    }

    fn show_fetched_profile(
        &mut self,
        user: String,
        result: Result<Profile, String>,
    ) -> Vec<Effect> {
        if let Ok(profile) = &result {
            self.keep_own_profile(&user, profile);
        }
        for view in self.loading_profiles(&user) {
            view.loading = false;
            match &result {
                Ok(profile) => fill_profile(view, profile),
                Err(_) if view.kept => {}
                Err(_) => {
                    view.note = Some("Discord didn't share the rest of this profile.".into());
                }
            }
            view.kept = false;
        }
        self.ask_open_tabs()
    }

    fn show_kept_profile(&mut self, user: String, profile: Profile) -> Vec<Effect> {
        self.keep_own_profile(&user, &profile);
        for view in self.loading_profiles(&user) {
            fill_profile(view, &profile);
            view.kept = true;
        }
        self.ask_open_tabs()
    }

    fn load_own_profile(&self) -> Vec<Effect> {
        let Some(user) = self
            .state
            .discord()
            .user
            .clone()
            .filter(|_| !self.state.preview)
        else {
            return vec![];
        };
        let room = ids::room_in(Network::Discord, ids::DM, "0");
        vec![Effect::Backend(Command::People(PeopleCommand::Profile {
            room,
            user,
            effect: false,
            frame: false,
            badges: self.state.cosmetics.badges,
        }))]
    }

    fn show_profile_presence(
        &mut self,
        user: &str,
        presence: icebreak_model::chat::Presence,
        activity: Option<String>,
        activities: icebreak_model::chat::Activities,
    ) {
        for view in [&mut self.state.profile, &mut self.state.panel_profile]
            .into_iter()
            .filter_map(Option::as_mut)
            .filter(|view| view.profile.id == user)
            .map(Arc::make_mut)
        {
            view.profile.presence = Some(presence);
            view.profile.activity.clone_from(&activity);
            view.profile.activities = activities.clone();
        }
    }

    fn open_profile_tab(&mut self, tab: ProfileTab) -> Vec<Effect> {
        let Some(view) = self
            .state
            .profile
            .as_mut()
            .filter(|view| view.large)
            .map(Arc::make_mut)
        else {
            return vec![];
        };
        match tab {
            ProfileTab::Board => view.board_open = true,
            ProfileTab::Activity => view.activity_open = true,
            ProfileTab::Wishlist => view.wishlist_open = true,
        }
        self.ask_open_tabs()
    }

    fn profile_wishlist_loaded(&mut self, id: &str, wishlist: &Wishlist) {
        for view in [&mut self.state.profile, &mut self.state.panel_profile]
            .into_iter()
            .flatten()
            .filter(|view| {
                let place = view.profile.wishlist_place.as_ref();
                place.is_some_and(|place| place.id == id)
                    && view.profile.wishlist == Wishlist::Loading
            })
        {
            Arc::make_mut(view).profile.wishlist = wishlist.clone();
        }
    }

    fn profile_recent_came(&mut self, user: &str, recent: Vec<RecentActivity>) {
        for view in [&mut self.state.profile, &mut self.state.panel_profile]
            .into_iter()
            .flatten()
            .filter(|view| view.profile.id == user)
            .map(Arc::make_mut)
        {
            view.profile.recent.clone_from(&recent);
            view.profile.recent_came = true;
        }
    }

    fn profile_board_named(&mut self, user: &str, widgets: Vec<ProfileWidget>) {
        self.state.profile_editor_changed();
        let editor = self
            .state
            .profile_editor
            .as_mut()
            .and_then(|editor| editor.profile.as_mut())
            .map(|profile| &mut profile.fallback);
        let views = [&mut self.state.profile, &mut self.state.panel_profile]
            .into_iter()
            .flatten()
            .filter(|view| view.profile.id == user && view.profile.board_asked)
            .map(|view| &mut Arc::make_mut(view).profile);
        for profile in views
            .chain(editor)
            .filter(|profile| profile.id == user && profile.board_asked)
        {
            profile.widgets.clone_from(&widgets);
            profile.board_named = true;
        }
    }

    fn show_badge_levels(&mut self, user: &str, badges: Vec<icebreak_model::chat::ProfileBadge>) {
        for view in [&mut self.state.profile, &mut self.state.panel_profile]
            .into_iter()
            .filter_map(Option::as_mut)
            .filter(|view| view.profile.id == user && !view.loading)
            .map(Arc::make_mut)
        {
            view.profile.badges.clone_from(&badges);
        }
    }

    fn show_profile_frame(
        &mut self,
        user: &str,
        frame: &Arc<[icebreak_model::chat::ProfileFrameLayer]>,
    ) {
        for view in [&mut self.state.profile, &mut self.state.panel_profile]
            .into_iter()
            .filter_map(Option::as_mut)
            .filter(|view| view.profile.id == user && !view.loading)
            .map(Arc::make_mut)
        {
            view.profile.frame = frame.clone();
        }
    }

    fn save_note(&mut self, user: String, note: String) -> Vec<Effect> {
        if self.state.discord().user.is_none() || user.starts_with('@') {
            return vec![];
        }
        let note = note.trim().to_owned();
        for view in [&mut self.state.profile, &mut self.state.panel_profile]
            .into_iter()
            .flatten()
            .filter(|view| view.profile.id == user && view.profile.note != note)
            .map(Arc::make_mut)
        {
            view.profile.note.clone_from(&note);
        }
        vec![Effect::Backend(Command::People(PeopleCommand::SetNote {
            user,
            note,
        }))]
    }
    fn open_activity_button(&mut self, press: ActivityButtonPress) -> Vec<Effect> {
        if press.metadata {
            return press.url.map(Effect::AskToOpen).into_iter().collect();
        }
        // Discord's client can't ask without the activity's session either.
        let Some(session) = press.session else {
            return vec![];
        };
        let application = press.application.unwrap_or_else(|| "0".to_owned());
        let links = &mut self.activity_links.0;
        if let Some(at) = links.iter().position(|kept| kept.user == press.user) {
            let kept = &links[at];
            if kept.session == session && kept.application == application {
                return match &kept.links {
                    Links::Came(urls) => urls
                        .get(press.index)
                        .cloned()
                        .flatten()
                        .map(Effect::AskToOpen)
                        .into_iter()
                        .collect(),
                    // Its answer is on its way, and opens the first click's.
                    Links::Asked(_) => vec![],
                };
            }
            // Another activity's, which Discord's client would have
            // forgotten as the presence changed.
            links.remove(at);
        }
        if links.len() == ACTIVITY_LINKS {
            links.pop_front();
        }
        links.push_back(Kept {
            user: press.user.clone(),
            session: session.clone(),
            application: application.clone(),
            links: Links::Asked(press.index),
        });
        vec![Effect::Backend(Command::People(
            PeopleCommand::ActivityLinks {
                user: press.user,
                session,
                application,
            },
        ))]
    }

    fn activity_links_came(
        &mut self,
        user: &str,
        session: &str,
        application: &str,
        result: Result<Vec<Option<String>>, String>,
    ) -> Vec<Effect> {
        let links = &mut self.activity_links.0;
        let Some(at) = links.iter().position(|kept| {
            kept.user == user && kept.session == session && kept.application == application
        }) else {
            return vec![];
        };
        let Links::Asked(index) = links[at].links else {
            return vec![];
        };
        match result {
            Ok(urls) => {
                let url = urls.get(index).cloned().flatten();
                links[at].links = Links::Came(urls);
                url.map(Effect::AskToOpen).into_iter().collect()
            }
            Err(error) => {
                links.remove(at);
                self.state
                    .show_error(format!("Couldn't open the button's link: {error}"));
                vec![]
            }
        }
    }

    fn forget_activity_links(&mut self) {
        self.activity_links = ActivityLinks::default();
    }
}
