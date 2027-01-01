//! Moving between servers, DMs and rooms, and starting DMs.

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::rooms::MenuChoice;
use icebreak_model::chat::Muting;

mod in_view;
mod opening;
mod people;
mod view;

pub use in_view::RoomsInViewActions;
pub use opening::RoomsOpeningActions;
pub use people::RoomsPeopleActions;
pub use view::RoomsViewActions;
#[doc(hidden)]
pub trait RoomsActions {
    fn navigate(&mut self, navigation: Navigation) -> Vec<Effect>;
    /// Goes to wherever a conversation is listed and shows it; with `chat`,
    /// a voice channel's chat rather than its call.
    fn open(&mut self, id: String, chat: bool) -> Vec<Effect>;
    /// Opens the quick switcher with nothing searched for, unless a dialog
    /// has the keyboard, or closes it.
    fn toggle_switcher(&mut self) -> Vec<Effect>;
    /// Goes where the quick switcher found: to a server's channel shown
    /// last, or to a conversation.
    fn switch_to(&mut self, id: String) -> Vec<Effect>;
    /// Goes to the call this account is in, as the channel line of Discord's
    /// voice panel does, unless it's what shows already: a voice channel's
    /// chat counts, as it's beside the same call in Discord.
    fn go_to_call(&mut self) -> Vec<Effect>;
    /// Switches the selected voice channel between its chat and its call.
    fn show_voice_chat(&mut self, chat: bool) -> Vec<Effect>;
    /// Opens a Discord thread that isn't listed, as a message's link to it
    /// or a notification from it does, in place of the open room or
    /// `beside` it: Discord tells a user account only of the threads it's
    /// in, so Icebreak asks for it, and opens it once it lists.
    fn open_thread(&mut self, id: String, beside: bool) -> Vec<Effect>;
    /// The thread [`Self::open_thread`] asked for couldn't be had.
    fn thread_opened(&mut self, room: String, result: Result<(), String>);
    /// A click on a conversation in the list. Clicking a voice channel joins
    /// it, or asks before leaving another call, and leaves what's on screen
    /// as it is, as Discord's client does: the call shows in the voice dock
    /// until the channel is clicked again, or the dock's channel name. A
    /// voice channel whose chat mentions you opens on its chat as it joins,
    /// as Discord's does, and one that can't be joined shows. Restoring a
    /// selection, for example on navigation, never joins.
    fn select_room(&mut self, id: String) -> Vec<Effect>;
}
impl RoomsActions for Application {
    fn navigate(&mut self, navigation: Navigation) -> Vec<Effect> {
        if self.state.navigation == navigation {
            return vec![];
        }
        if let Navigation::Server(id) = &navigation
            && !self.state.servers.iter().any(|server| &server.id == id)
        {
            return vec![];
        }
        // Discord's DM home comes back as it was left: on the conversation
        // open there, or else on the friends list.
        let left_open = self.last_selected.get(&navigation);
        let friends = navigation == Navigation::DirectMessages
            && self.state.discord().user.is_some()
            && !self
                .state
                .rooms
                .iter()
                .any(|room| Some(&room.id) == left_open);
        if friends && !self.state.nav_walking {
            let previous = self.state.place();
            self.state
                .record_visit(previous, &HistoryPlace::Dm(DmScreen::Friends));
        }
        self.state.navigation = navigation;
        // A room restored records the screen it replaces in the history, so
        // they go once it has.
        let mut effects = if friends {
            self.deselect()
        } else {
            self.restore_selection()
        };
        // The screen on show stays until the conversation takes its place.
        if self.state.opening.is_none() {
            self.state.dm_screen = friends.then_some(DmScreen::Friends);
            self.state.add_friend = None;
            self.state.browse = None;
        }
        self.state.onboarding = None;
        if let Navigation::Server(id) = self.state.navigation.clone() {
            effects.extend(self.maybe_open_onboarding(&id));
        }
        effects
    }

    fn open(&mut self, id: String, chat: bool) -> Vec<Effect> {
        let Some(room) = self.state.rooms.iter().find(|room| room.id == id) else {
            return self.open_thread(id, false);
        };
        let navigation = if room.direct {
            Some(Navigation::DirectMessages)
        } else {
            self.state
                .servers
                .iter()
                .find(|server| server.channels.contains(&id))
                .map(|server| Navigation::Server(server.id.clone()))
        };
        // As Discord's client goes straight to a link's channel, the
        // conversation last open there doesn't show on the way, so a forum
        // there isn't read. Choosing it notes the history.
        if let Some(navigation) = navigation {
            self.state.navigation = navigation;
        }
        self.select_showing(id, chat)
    }

    fn toggle_switcher(&mut self) -> Vec<Effect> {
        if self.state.switcher.take().is_some() || self.state.dialog_open() {
            return vec![];
        }
        self.state.switcher = Some(String::new());
        // It ranks places by how much they're used, which Discord's
        // settings count.
        if self.state.discord().linked {
            return self.ask_places_used();
        }
        vec![]
    }

    fn switch_to(&mut self, id: String) -> Vec<Effect> {
        self.state.switcher = None;
        if self.state.servers.iter().any(|server| server.id == id) {
            self.navigate(Navigation::Server(id))
        } else {
            self.open(id, false)
        }
    }

    fn go_to_call(&mut self) -> Vec<Effect> {
        let state = &self.state;
        let Some(id) = state.voice.room.clone().filter(|_| state.voice.active()) else {
            return vec![];
        };
        let showing = state
            .selected_room()
            .is_some_and(|room| room.id == id && state.in_scope(room))
            && state.dm_screen.is_none()
            && state.browse.is_none();
        if showing {
            return vec![];
        }
        self.open(id, false)
    }

    fn show_voice_chat(&mut self, chat: bool) -> Vec<Effect> {
        match self.state.selected.clone() {
            Some(id) if self.state.voice_chat != chat => self.show_room(id, chat),
            _ => vec![],
        }
    }

    fn open_thread(&mut self, id: String, beside: bool) -> Vec<Effect> {
        let in_server = ids::in_server(&id)
            && ids::server_of(&id)
                .is_some_and(|server| self.state.servers.iter().any(|known| known.id == server));
        if !in_server || self.state.preview || !self.state.discord().online {
            return vec![];
        }
        if beside {
            self.pending_aside = Some(id.clone());
        } else {
            self.pending_open = Some(id.clone());
        }
        vec![Effect::Backend(Command::Room(RoomCommand::OpenThread {
            room: id,
            beside,
        }))]
    }

    fn thread_opened(&mut self, room: String, result: Result<(), String>) {
        if let Err(error) = result {
            let opening = self.pending_open.take_if(|pending| *pending == room);
            self.pending_jump.take_if(|(target, _)| *target == room);
            let beside = self.pending_aside.take_if(|pending| *pending == room);
            if opening.is_some() || beside.is_some() {
                self.state.show_error(error);
            }
        }
    }

    fn select_room(&mut self, id: String) -> Vec<Effect> {
        let voice = &self.state.voice;
        let in_call = voice.active() && voice.room.as_ref() == Some(&id);
        let joins = self
            .state
            .rooms
            .iter()
            .find(|room| room.id == id && room.voice && self.state.in_scope(room))
            .filter(|_| !in_call && self.state.can_join_voice(&id))
            .map(|room| room.mentions > 0 && room.voice_chat());
        let Some(chat) = joins else {
            return self.select(id);
        };
        let mut effects = if chat {
            self.select_showing(id.clone(), true)
        } else {
            vec![]
        };
        effects.extend(self.dispatch(Action::RequestJoinVoice(id)));
        effects
    }
}
trait RoomsHelpers {
    /// Shows a place, going to the server or the direct messages it belongs to.
    fn show_place(&mut self, place: HistoryPlace) -> Vec<Effect>;
    /// Selects a room; with `chat`, a voice channel shows its chat rather
    /// than its call.
    fn select_showing(&mut self, id: String, chat: bool) -> Vec<Effect>;
    /// The same at once, whether or not its messages are here.
    fn show_now(&mut self, id: String, chat: bool) -> Vec<Effect>;
    /// Where the "New" divider of a room about to show goes, from before
    /// showing it reads it.
    fn marker_of(&self, room: &ChatRoom) -> Option<String>;
    fn show_room(&mut self, id: String, chat: bool) -> Vec<Effect>;
    fn close_room(&mut self) -> Vec<Effect>;
    /// Matrix says who types only in the open room, and closing it ends
    /// that without a word, so its DMs' typing goes as it closes. Discord
    /// says who types in every channel, and when they stop, so its DMs'
    /// rows keep theirs.
    fn forget_matrix_typing(&mut self);
}

impl RoomsHelpers for Application {
    fn show_place(&mut self, place: HistoryPlace) -> Vec<Effect> {
        match place {
            HistoryPlace::Room(id) => self.open(id, false),
            HistoryPlace::Dm(screen) => {
                let mut effects = self.navigate(Navigation::DirectMessages);
                effects.extend(self.open_dm_screen(screen));
                effects
            }
            HistoryPlace::Browse(server) => {
                let mut effects = self.navigate(Navigation::Server(server));
                effects.extend(self.open_browse());
                effects
            }
        }
    }

    fn select_showing(&mut self, id: String, chat: bool) -> Vec<Effect> {
        match self.begin_opening(&id, chat) {
            Some(effects) => effects,
            None => self.show_now(id, chat),
        }
    }

    fn marker_of(&self, room: &ChatRoom) -> Option<String> {
        (room.unread > 0 || room.mentions > 0)
            .then(|| room.last_read.clone())
            .flatten()
    }

    fn show_now(&mut self, id: String, chat: bool) -> Vec<Effect> {
        // A thread beside the channel goes when another room shows. A room a
        // plugin shows beside stays, unless it's the one that shows.
        let changes = self.state.selected.as_ref() != Some(&id)
            && self
                .state
                .rooms
                .iter()
                .any(|room| room.id == id && self.state.in_scope(room));
        let stays = self
            .state
            .aside
            .as_ref()
            .is_some_and(|aside| aside.split && aside.room != id);
        let mut effects = if changes && !stays {
            self.close_aside()
        } else {
            vec![]
        };
        if changes {
            // As in Discord's client, a failed control's line goes with
            // the channel.
            self.state.interaction_failed = None;
        }
        effects.extend(self.show_room(id, chat));
        effects.extend(self.ask_activity());
        effects
    }

    fn show_room(&mut self, id: String, chat: bool) -> Vec<Effect> {
        let Some(room) = self
            .state
            .rooms
            .iter()
            .find(|room| room.id == id && self.state.in_scope(room))
        else {
            return vec![];
        };
        // A voice channel shows its call, or with `chat` its messages.
        let chat = chat && room.voice_chat();
        let voice_room = room.voice && !chat;
        let locked = room.locked;
        let forum = room.forum;
        let read_marker = self.marker_of(room);
        // Messages after the last one read are new.
        let seen = room.last_read.clone();
        self.state.opening = None;
        self.held_unread.take_if(|held| *held != id);
        // Where the history goes back to, before the room replaces a screen.
        if !self.state.nav_walking {
            let previous = self.state.place();
            self.state
                .record_visit(previous, &HistoryPlace::Room(id.clone()));
        }
        self.remember_view();
        self.last_selected
            .insert(self.state.navigation.clone(), id.clone());
        self.state.dm_screen = None;
        self.state.add_friend = None;
        self.state.browse = None;
        self.dismiss_onboarding();
        // Showing another room forgets a stream to watch in another call.
        self.state.pending_watch.take_if(|(room, _)| *room != id);
        // Discord's client counts each conversation opened.
        if self.state.selected.as_ref() != Some(&id) {
            self.state
                .places_used
                .visit(&id, icebreak_text::clock::now_ms());
        }
        self.state.selected = Some(id.clone());
        self.state.voice_chat = chat;
        self.state.confirm_delete = None;
        self.state.confirm_end_poll = None;
        self.state.poll_draft = None;
        self.state.forwarding = None;
        self.state.viewer = None;
        self.images_ahead.clear();
        self.state.video = None;
        self.state.voice_message = None;
        self.state.profile = None;
        self.state.room_ready = self.state.preview || voice_room;
        self.state.loading_history = false;
        // The preview's samples are all there is.
        self.state.history_start = self.state.preview;
        self.state.history_failed = false;
        self.state.detached = false;
        self.state.loading_later = false;
        self.state.later_failed = false;
        self.state.jump = None;
        self.seeking = None;
        self.focusing = false;
        self.state.first_unread = None;
        self.state.caught_up = false;
        self.read_marker = read_marker.map(|marker| (marker, false));
        self.divider_waits = false;
        self.state.seen = seen;
        self.placing_seen = true;
        self.state.notice = None;
        self.state.messages = Arc::new(vec![]);
        self.visible_messages.clear();
        // The member list is another room's now: what a plugin badged its
        // people with goes with it.
        #[cfg(feature = "plugins")]
        {
            self.visible_members.clear();
            self.badges_rooms = None;
        }
        self.state.members = None;
        self.state.member_rows = None;
        // A voice channel's call leaves its chat's messages for later.
        if !self.state.preview
            && !voice_room
            && let Some(index) = self.shown.iter().position(|shown| shown.room == id)
        {
            let shown = self.shown.remove(index);
            self.state.members = shown.members;
            self.state.member_rows = shown.member_rows;
        }
        self.state.selection_version = self.state.selection_version.wrapping_add(1);
        // Typing is followed only in the open conversation, so what's known of others is stale.
        self.state.typing.clear();
        self.forget_matrix_typing();
        self.state.mention_query = None;
        self.state.mention_groups.clear();
        self.state.found_members.clear();
        self.state.role = None;
        self.state.pins = None;
        // A server's search stays open in its channels.
        if self.state.search.is_some() && self.state.search_shown().is_none() {
            self.state.search = None;
        }
        self.state.add_people = None;
        self.state.group_edit = None;
        let mut effects = self.close_threads();
        effects.extend(self.drop_voice_recording());
        self.state.topic = None;
        self.searched.clear();
        // The list of threads goes, as the popout does in Discord's client,
        // and so does a new thread's form.
        effects.extend(self.close_forum());
        self.state.new_thread = None;
        if self.state.preview {
            if !voice_room {
                self.state.messages = Arc::new(self.samples.get(&id).cloned().unwrap_or_default());
                self.state.members = Some(Ok(Arc::new(preview_members(&id))));
            }
        } else if voice_room {
            effects.push(Effect::Backend(Command::Room(RoomCommand::CloseRoom)));
        } else if forum && !locked {
            // Its posts show in place of messages, which it has none of.
            self.state.room_ready = true;
            effects.push(Effect::Backend(Command::Room(RoomCommand::CloseRoom)));
            effects.extend(self.show_forum(id));
            effects.extend(self.mark_discord_read());
        } else if locked {
            // Discord would refuse its messages, and refusals count against
            // the account, so Icebreak doesn't ask.
            self.state.room_ready = true;
            self.state
                .show_error("Your roles on this Discord server don't let you read this channel.");
            effects.push(Effect::Backend(Command::Room(RoomCommand::CloseRoom)));
        } else {
            effects.push(Effect::Backend(Command::Room(RoomCommand::Open(id))));
            // An unread Discord channel that shows nothing yet opens at its
            // last read message: the messages around it load beside the
            // newest, rather than once those showed they don't reach it.
            // The backend answers from what it kept when that reaches it.
            if self.state.messages.is_empty()
                && let Some((marker, false)) = self.read_marker.clone()
                && ids::item_order(&marker).is_some()
            {
                self.read_marker = Some((marker.clone(), true));
                effects.extend(self.focus(marker));
            }
        }
        effects
    }

    fn close_room(&mut self) -> Vec<Effect> {
        self.held_unread = None;
        self.state.opening = None;
        let mut effects = self.close_threads();
        effects.extend(self.close_forum());
        effects.extend(self.drop_voice_recording());
        self.remember_view();
        self.state.selected = None;
        self.state.confirm_delete = None;
        self.state.confirm_end_poll = None;
        self.state.poll_draft = None;
        self.state.forwarding = None;
        self.state.viewer = None;
        self.images_ahead.clear();
        self.state.video = None;
        self.state.voice_message = None;
        self.state.room_ready = false;
        self.state.loading_history = false;
        self.state.history_start = false;
        self.state.history_failed = false;
        self.state.detached = false;
        self.state.loading_later = false;
        self.state.later_failed = false;
        self.seeking = None;
        self.focusing = false;
        self.state.first_unread = None;
        self.read_marker = None;
        self.divider_waits = false;
        self.state.seen = None;
        self.placing_seen = false;
        self.state.notice = None;
        self.state.messages = Arc::new(vec![]);
        self.visible_messages.clear();
        #[cfg(feature = "plugins")]
        {
            self.visible_members.clear();
            self.badges_rooms = None;
        }
        self.state.members = None;
        self.state.member_rows = None;
        self.state.topic = None;
        self.state.selection_version = self.state.selection_version.wrapping_add(1);
        self.forget_matrix_typing();
        if !self.state.preview {
            effects.push(Effect::Backend(Command::Room(RoomCommand::CloseRoom)));
        }
        effects
    }

    fn forget_matrix_typing(&mut self) {
        self.state
            .typing_dms
            .retain(|room| Network::of(room) == Network::Discord);
    }
}
