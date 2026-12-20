//! When the member list's Activity panel asks for its feed, and for who of it
//! this channel may show. Discord's client fetches the feed whenever it's due;
//! this asks only while a server's channel shows, and otherwise as it does:
//! not out of focus, disconnected or long idle, nor with the cards hidden and
//! a feed held.

use crate::prelude::*;
use crate::*;
#[cfg(feature = "discord")]
use icebreak_app_state::state::activity_panel::FEED_IDLE_MS;
use icebreak_app_state::state::activity_panel::FeedAsks;
use std::sync::Arc;

#[doc(hidden)]
pub trait ActivityPanelActions {
    /// Asks for what the panel lacks, if it may ask now.
    #[cfg(feature = "discord")]
    fn ask_activity(&mut self) -> Vec<Effect>;
    #[cfg(not(feature = "discord"))]
    #[cfg_attr(
        not(feature = "discord"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "builds with Discord change it"
        )
    )]
    fn ask_activity(&mut self) -> Vec<Effect>;
    fn show_activity_feed(
        &mut self,
        entries: Arc<[icebreak_app_state::chat::FeedEntry]>,
    ) -> Vec<Effect>;
    fn activity_feed_due(&mut self) -> Vec<Effect>;
    fn show_activity_people(
        &mut self,
        room: String,
        people: Arc<[icebreak_app_state::chat::FeedPerson]>,
    );
    fn window_focused(&mut self, focused: bool) -> Vec<Effect>;
    /// Input stopped, or came again after stopping.
    fn feed_quiet_since(&mut self, since: Option<u64>) -> Vec<Effect>;
    fn set_activity_cards_hidden(&mut self, hidden: bool) -> Vec<Effect>;
    /// Lets the feed go with the account it was of.
    fn forget_activity_feed(&mut self);
}

impl ActivityPanelActions for Application {
    #[cfg(feature = "discord")]
    fn ask_activity(&mut self) -> Vec<Effect> {
        let Some(room) = self
            .state
            .selected_room()
            .filter(|room| !room.direct && !room.forum && discord::parse_room(&room.id).is_some())
        else {
            return vec![];
        };
        if self.state.preview || !self.state.discord_online {
            return vec![];
        }
        let asks = &mut self.feed_asks;
        let mut effects = vec![];
        if asks.people_asked.as_deref() != Some(&room.id) && !self.state.activity_feed.is_empty() {
            let mut users: Vec<Arc<str>> = self
                .state
                .activity_feed
                .iter()
                .map(|entry| entry.author.clone())
                .collect();
            users.sort_unstable();
            users.dedup();
            asks.people_asked = Some(room.id.clone());
            effects.push(Effect::Backend(Command::Discord(
                DiscordCommand::ActivityPeople {
                    room: room.id.clone(),
                    users,
                },
            )));
        }
        let idle = asks.quiet_since.is_some_and(|since| {
            icebreak_app_state::clock::now_ms().saturating_sub(since) > FEED_IDLE_MS
        });
        let hidden_and_held = self.state.activity_cards_hidden && asks.held;
        if asks.due && !asks.fetching && asks.focused && !idle && !hidden_and_held {
            asks.due = false;
            asks.fetching = true;
            effects.push(Effect::Backend(Command::Discord(
                DiscordCommand::ActivityFeed,
            )));
        }
        effects
    }

    #[cfg(not(feature = "discord"))]
    #[cfg_attr(
        not(feature = "discord"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "builds with Discord change it"
        )
    )]
    fn ask_activity(&mut self) -> Vec<Effect> {
        vec![]
    }

    fn show_activity_feed(
        &mut self,
        entries: Arc<[icebreak_app_state::chat::FeedEntry]>,
    ) -> Vec<Effect> {
        // One asked for before signing out isn't this account's.
        if !self.feed_asks.fetching {
            return vec![];
        }
        self.feed_asks.fetching = false;
        self.feed_asks.held = true;
        self.feed_asks.people_asked = None;
        self.state.activity_feed = entries;
        self.ask_activity()
    }

    fn activity_feed_due(&mut self) -> Vec<Effect> {
        self.feed_asks.due = true;
        self.ask_activity()
    }

    fn show_activity_people(
        &mut self,
        room: String,
        people: Arc<[icebreak_app_state::chat::FeedPerson]>,
    ) {
        if self.state.selected.as_deref() == Some(&room) {
            self.state.activity_people = Some((room, people));
        }
    }

    fn window_focused(&mut self, focused: bool) -> Vec<Effect> {
        self.feed_asks.focused = focused;
        if !focused {
            return vec![];
        }
        let mut effects = self.ask_activity();
        effects.extend(self.mark_aside_read());
        effects
    }

    fn feed_quiet_since(&mut self, since: Option<u64>) -> Vec<Effect> {
        self.feed_asks.quiet_since = since;
        if since.is_none() {
            self.ask_activity()
        } else {
            vec![]
        }
    }

    fn set_activity_cards_hidden(&mut self, hidden: bool) -> Vec<Effect> {
        self.state.activity_cards_hidden = hidden;
        if hidden { vec![] } else { self.ask_activity() }
    }

    fn forget_activity_feed(&mut self) {
        self.feed_asks = FeedAsks {
            focused: self.feed_asks.focused,
            ..FeedAsks::default()
        };
        self.state.activity_feed = Arc::default();
        self.state.activity_people = None;
    }
}
