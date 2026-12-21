//! Reading `AppState`: what the window and the areas ask of it.
use icebreak_model::capability::Capability;

use super::*;
use icebreak_model::chat::{Friend, MAX_FILES, Refusal};
use icebreak_model::directory::NoDirectory;
use icebreak_protocol::chat::AccountView;

impl AppState {
    /// What the word being typed may mean: for `@`, people, best first, then
    /// roles and groups; for `#`, channels.
    pub fn mention_suggestions(&self) -> Vec<Candidate> {
        let Some((sigil, query)) = &self.mention_query else {
            return vec![];
        };
        let (groups, people): (Vec<Candidate>, Vec<Candidate>) = self
            .mention_candidates()
            .into_iter()
            .filter(|candidate| candidate.sigil() == *sigil)
            .partition(|candidate| candidate.group);
        if *sigil == '#' {
            return mention::matching(&groups, query, MENTION_SUGGESTIONS)
                .into_iter()
                .cloned()
                .collect();
        }
        let people = mention::matching(&people, query, MENTION_SUGGESTIONS);
        let groups = mention::matching(&groups, query, MENTION_GROUPS);
        people.into_iter().chain(groups).cloned().collect()
    }

    /// Text, or files to go with it.
    pub fn can_send(&self) -> bool {
        self.can_write()
            && self.sending.is_none()
            && (!self.draft().trim().is_empty() || !self.staged().is_empty())
    }

    pub fn can_attach(&self) -> bool {
        self.can_write()
            && self.selected_room().is_some_and(|room| room.can_attach)
            && !self.preview
            && self.staged().len() < MAX_FILES
    }

    /// Why files dropped on the window can't go with the next message, if
    /// they can't.
    pub fn drop_refusal(&self, paths: &[PathBuf]) -> Option<Refusal> {
        let limit = self.selected_room().map_or(0, |room| room.upload_limit);
        Refusal::of(paths, self.staged().len(), limit)
    }

    /// Where files dropped on the window go, as Discord's client names it:
    /// `#general`, `@Sam` for a DM, `"Plans"` for a thread, and a group DM
    /// or voice channel by its name alone.
    pub fn upload_destination(&self) -> String {
        self.selected_room()
            .map(|room| self.destination(room))
            .unwrap_or_default()
    }

    /// A conversation's name as Discord's client names it where a message
    /// goes: `#general`, `@Sam` for a DM, `"Plans"` for a thread, and a
    /// group DM or voice channel by its name alone.
    pub fn destination(&self, room: &ChatRoom) -> String {
        if room.parent.is_some() {
            format!("\"{}\"", room.name)
        } else if room.direct && room.members <= 2 && room.person.is_some() {
            format!("@{}", room.name)
        } else if room.direct || room.voice {
            room.name.clone()
        } else {
            format!("#{}", room.name)
        }
    }

    /// Whether the next message's files can be marked as spoilers.
    pub fn can_mark_spoilers(&self) -> bool {
        self.selected_room()
            .is_some_and(|room| room.capabilities.contains(Capability::Spoilers))
    }

    /// Whether a message of room `from` can be forwarded into this
    /// conversation from this device: one of the same network that it may
    /// write in, other than a forum, whose posts start with their own title.
    pub fn can_forward_to(&self, from: &str, room: &ChatRoom) -> bool {
        !self.busy
            && room.network == Network::of(from)
            && room.capabilities.contains(Capability::Forward)
            && !room.forum
            && self.writable(room)
    }

    /// How this Discord account stands with a Discord user.
    pub fn relation(&self, user: &str) -> Relation {
        if self.discord().user.as_deref() == Some(user) {
            Relation::Me
        } else if self
            .discord()
            .friend_ids
            .iter()
            .any(|friend| friend == user)
        {
            Relation::Friend
        } else {
            match self
                .discord()
                .friend_requests
                .iter()
                .find(|request| request.id == user)
            {
                Some(request) if request.incoming => Relation::Incoming,
                Some(_) => Relation::Outgoing,
                None if self.is_discord_bot(user) => Relation::Bot,
                None => Relation::Stranger,
            }
        }
    }

    /// Whether a Discord user is a bot or an app, as far as it's known.
    pub fn is_discord_bot(&self, user: &str) -> bool {
        self.view(Network::Discord)
            .is_some_and(|view| view.directory.is_bot(user))
    }

    /// What the account on `network` looks like now, once it said.
    pub fn view(&self, network: Network) -> Option<&Arc<AccountView>> {
        self.account_on(network).view.as_ref()
    }

    /// The account on `network`'s answers about people and places; one
    /// that knows nothing before it said.
    pub fn directory(&self, network: Network) -> &dyn Directory {
        match self.view(network) {
            Some(view) => &*view.directory,
            None => &NoDirectory,
        }
    }

    /// The answers of the account a room or server id is of.
    pub fn directory_of(&self, place: &str) -> &dyn Directory {
        self.directory(Network::of(place))
    }

    /// Whether this Discord account blocked a Discord user.
    pub fn is_blocked(&self, user: &str) -> bool {
        self.discord()
            .blocked
            .iter()
            .any(|blocked| blocked.id == user)
    }

    /// The selected conversation, when it's a DM or group DM whose network
    /// lets it do what `can` asks, and not a message request.
    pub fn dm_that(
        &self,
        can: impl Fn(icebreak_model::capability::RoomCapabilities) -> bool,
    ) -> Option<&ChatRoom> {
        self.selected_room()
            .filter(|room| room.direct && !room.request && can(room.capabilities))
    }

    /// Where a search from the selected conversation looks: a DM itself,
    /// and a server channel's whole server, as Discord's does.
    pub fn search_place(&self) -> Option<String> {
        let room = self.conversation_that(|can| can.contains(Capability::Search))?;
        Some(
            ids::server_of(&room.id)
                .filter(|_| !room.direct)
                .unwrap_or(&room.id)
                .to_owned(),
        )
    }

    /// The search showing beside the selected conversation.
    /// It runs on every frame, so it compares the places without writing
    /// [`Self::search_place`] out.
    pub fn search_shown(&self) -> Option<&Search> {
        let room = self.conversation_that(|can| can.contains(Capability::Search))?;
        let search = self.search.as_ref()?;
        let here = search.place
            == ids::server_of(&room.id)
                .filter(|_| !room.direct)
                .unwrap_or(&room.id);
        here.then_some(search)
    }

    /// The selected conversation, when it shows messages this account may
    /// read, its network lets it do what `can` asks, and it isn't a message
    /// request.
    pub fn conversation_that(
        &self,
        can: impl Fn(icebreak_model::capability::RoomCapabilities) -> bool,
    ) -> Option<&ChatRoom> {
        self.selected_room().filter(|room| {
            self.shows_text() && !room.locked && !room.request && can(room.capabilities)
        })
    }

    /// The selected room shows messages: it isn't a voice room, or it's a
    /// voice channel showing its chat.
    pub fn shows_text(&self) -> bool {
        self.selected_room()
            .is_some_and(|room| !room.voice || self.voice_chat)
    }

    /// Who is in the selected DM besides this account, as far as Icebreak knows:
    /// the other person, or a group's members once they're listed.
    pub fn dm_people(&self) -> HashSet<&str> {
        let room = self.selected_room();
        room.and_then(|room| room.person.as_deref())
            .into_iter()
            .chain(
                self.members
                    .iter()
                    .flatten()
                    .flat_map(|members| members.iter())
                    .map(|member| member.id.as_str()),
            )
            .collect()
    }

    /// How many more people the friends picker may choose: a group holds
    /// [`GROUP_LIMIT`].
    pub fn group_room(&self) -> usize {
        let members = self.selected_room().map_or(0, |room| room.members.max(2));
        GROUP_LIMIT.saturating_sub(members as usize)
    }

    /// The friends the picker offers: those not in the DM already, whose
    /// names start with its query, or a word of them.
    pub fn addable_friends(&self) -> Vec<&Friend> {
        let Some(picker) = &self.add_people else {
            return vec![];
        };
        let query = picker.query.trim().to_lowercase();
        let present = self.dm_people();
        self.discord()
            .friends
            .iter()
            .filter(|friend| !present.contains(friend.id.as_str()))
            .filter(|friend| {
                let name = friend.name.to_lowercase();
                name.starts_with(&query)
                    || name.split_whitespace().any(|word| word.starts_with(&query))
            })
            .collect()
    }

    pub fn can_join_voice(&self, id: &str) -> bool {
        !matches!(self.voice.phase, Phase::Joining | Phase::Leaving)
            && self.rooms.iter().any(|room| {
                room.id == id
                    // A Discord DM or group DM has a call; a request waits for an answer.
                    && (room.voice
                        || (room.direct && room.capabilities.contains(Capability::DmCalls) && !room.request))
                    && !room.locked
                    && !room.join_locked
                    && if room.network == Network::Discord {
                        self.discord().online && !self.busy
                    } else {
                        self.preview
                            || (self.primary().trusted && self.online && room.encrypted && !self.busy)
                    }
            })
    }
}
