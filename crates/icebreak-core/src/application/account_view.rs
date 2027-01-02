//! An account's view, shown: each [`AccountView`] a network publishes goes
//! into the state, its lists into the merged room and server lists, and a
//! call that started ringing notifies. What only a Discord account's view
//! asks for after is `discord_account::view`'s.

use crate::application::prelude::*;
use icebreak_app_conversation::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::prelude::*;
use icebreak_protocol::chat::{AccountView, Alert};

#[doc(hidden)]
pub trait AccountViews {
    /// Shows what an account's view says, where it changed.
    fn show_view(&mut self, view: Arc<AccountView>) -> Vec<Effect>;
    /// An account on `network` signed in: the app leaves the sign-in screen.
    fn signed_in(&mut self, network: Network, user: String, trusted: bool, storage: &'static str);
}

/// A DM call that started ringing this account: the room, the caller (id
/// and name) when known, and whether it is a group's call.
#[cfg(feature = "plugins")]
type RingingCall = (String, Option<(String, String)>, bool);

impl AccountViews for Application {
    fn show_view(&mut self, view: Arc<AccountView>) -> Vec<Effect> {
        let before = self.state.keep_view(view.clone());
        let before = before.as_deref();
        let rooms_changed = before.is_none_or(|before| !Arc::ptr_eq(&before.rooms, &view.rooms));
        let servers_changed =
            before.is_none_or(|before| !Arc::ptr_eq(&before.servers, &view.servers));
        let favorites_changed = view.network == Network::Discord
            && before.is_none_or(|before| !Arc::ptr_eq(&before.favorites, &view.favorites));
        if let Some(signed_in) = &view.signed_in
            && before
                .and_then(|before| before.signed_in.as_ref())
                .is_none_or(|before| before.user != signed_in.user)
        {
            self.signed_in(
                view.network,
                signed_in.user.clone(),
                signed_in.trusted,
                signed_in.storage,
            );
        }
        let list_changes_before = self.state.list_changes;
        if view.network == Network::Discord {
            self.show_discord_account(before, &view);
        }
        let mut effects = self.ring_calls(before, &view);
        if rooms_changed
            || servers_changed
            || (favorites_changed && self.state.navigation == Navigation::Favorites)
        {
            effects.extend(self.show_lists());
        }
        if self.state.list_changes != list_changes_before {
            self.state.list_changes = list_changes_before.wrapping_add(1);
        }
        if view.network == Network::Discord {
            effects.extend(self.follow_discord_view_since(before, &view));
        }
        effects
    }

    fn signed_in(&mut self, network: Network, user: String, trusted: bool, storage: &'static str) {
        #[cfg(feature = "plugins")]
        let told = user.clone();
        let account = self.state.account_on_mut(network);
        account.signed_in = Some(user);
        account.trusted = trusted;
        account.storage = Some(storage);
        #[cfg(feature = "plugins")]
        self.plugins_account_ready(&told, trusted);
        self.state.busy = false;
        self.state.notice = None;
    }
}

trait Ringing {
    /// Notifies of each call that started ringing this account since
    /// `before`, unless it's set to Do Not Disturb or a plugin keeps the
    /// room's calls quiet; plugins hear of it either way.
    fn ring_calls(&mut self, before: Option<&AccountView>, view: &AccountView) -> Vec<Effect>;
}

impl Ringing for Application {
    fn ring_calls(&mut self, before: Option<&AccountView>, view: &AccountView) -> Vec<Effect> {
        let mut effects = vec![];
        if before.is_some_and(|before| Arc::ptr_eq(&before.rooms, &view.rooms)) {
            return effects;
        }
        let rung: Vec<&str> = before
            .into_iter()
            .flat_map(|before| before.rooms.iter())
            .filter(|room| room.incoming)
            .map(|room| room.id.as_str())
            .collect();
        let silent = self.state.do_not_disturb();
        #[cfg(feature = "plugins")]
        let mut started: Vec<RingingCall> = Vec::new();
        for room in view.rooms.iter() {
            if !room.incoming
                || rung.contains(&room.id.as_str())
                || self.state.voice.room.as_ref() == Some(&room.id)
            {
                continue;
            }
            #[cfg(feature = "plugins")]
            started.push((
                room.id.clone(),
                room.people
                    .first()
                    .map(|caller| (caller.id.clone(), caller.name.clone())),
                room.person.is_none(),
            ));
            #[cfg(feature = "plugins")]
            let quiet = self.state.plugin_quiet_calls.contains(&room.id);
            #[cfg(not(feature = "plugins"))]
            let quiet = false;
            if silent || quiet {
                continue;
            }
            let caller = room.people.first();
            effects.push(Effect::Notify(Alert {
                plugin: None,
                room: room.id.clone(),
                title: room.name.clone(),
                body: match caller {
                    Some(caller) if room.person.is_none() => {
                        format!("{} is calling", caller.name)
                    }
                    _ => "Incoming call".into(),
                },
                picture: room
                    .avatar
                    .as_ref()
                    .and_then(|avatar| self.state.pictures.get(avatar).cloned()),
                call: true,
                from: None,
                mention: false,
                quiet: false,
                volume: None,
            }));
        }
        #[cfg(feature = "plugins")]
        for (room, caller, group) in started {
            self.plugins_call_incoming(room, caller, group);
        }
        effects
    }
}
