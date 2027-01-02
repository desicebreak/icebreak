//! Reading `AppState`: what the window and the areas ask of it.

use super::*;

impl AppState {
    /// The most places the back arrow remembers.
    pub const HISTORY: usize = 50;

    /// What the main area shows: a screen of the DM list or Browse Channels
    /// in place of a conversation, or the conversation selected.
    pub fn place(&self) -> Option<HistoryPlace> {
        if let Some(opening) = &self.opening {
            Some(HistoryPlace::Room(opening.room.clone()))
        } else if let Some(screen) = self.dm_screen {
            Some(HistoryPlace::Dm(screen))
        } else if let Some(browse) = &self.browse {
            Some(HistoryPlace::Browse(browse.server.clone()))
        } else {
            self.selected.clone().map(HistoryPlace::Room)
        }
    }

    /// The conversation chosen last, which the lists mark at once: the one on
    /// its way, or the one on screen.
    pub fn chosen(&self) -> Option<&str> {
        self.opening
            .as_ref()
            .map(|opening| opening.room.as_str())
            .or(self.selected.as_deref())
    }

    /// Whether a place can be shown again: its conversation is still there,
    /// and its server still offers Browse Channels.
    pub fn place_exists(&self, place: &HistoryPlace) -> bool {
        match place {
            HistoryPlace::Room(id) => self.rooms.iter().any(|room| &room.id == id),
            HistoryPlace::Dm(_) => true,
            HistoryPlace::Browse(server) => self.offers_browse(server),
        }
    }

    /// Notes that the place on screen, `previous`, gives way to `next`,
    /// which forgets what going back would have gone forward to.
    pub fn record_visit(&mut self, previous: Option<HistoryPlace>, next: &HistoryPlace) {
        let Some(previous) = previous.filter(|previous| previous != next) else {
            return;
        };
        if self.nav_back.last() != Some(&previous) {
            self.nav_back.push(previous);
            if self.nav_back.len() > Self::HISTORY {
                self.nav_back.remove(0);
            }
        }
        self.nav_forward.clear();
    }

    /// Whether the title bar's back arrow has somewhere to go.
    pub fn can_go_back(&self) -> bool {
        self.can_go(&self.nav_back)
    }

    /// Whether the title bar's forward arrow has somewhere to go.
    pub fn can_go_forward(&self) -> bool {
        self.can_go(&self.nav_forward)
    }

    pub fn can_go(&self, places: &[HistoryPlace]) -> bool {
        let current = self.place();
        places
            .iter()
            .any(|place| Some(place) != current.as_ref() && self.place_exists(place))
    }

    pub fn is_channel_favorite(&self, room: &str) -> bool {
        ids::split_room(room).is_some_and(|(_, id)| {
            self.discord()
                .favorites
                .iter()
                .any(|entry| entry.reference && entry.id == id)
        })
    }

    pub fn in_scope(&self, room: &ChatRoom) -> bool {
        match &self.navigation {
            Navigation::DirectMessages => room.direct,
            Navigation::Favorites => {
                !room.locked && !room.request && self.is_channel_favorite(&room.id)
            }
            Navigation::Server(id) => {
                !room.direct
                    && self
                        .servers
                        .iter()
                        .any(|server| &server.id == id && server.channels.contains(&room.id))
            }
        }
    }

    /// Whether a muted channel stays out of the list, in a server set to
    /// hide them: the open one stays, and so does one that mentions this
    /// account, whose count the server shows on the rail.
    pub fn hidden_muted(&self, room: &ChatRoom) -> bool {
        room.muted && room.mentions == 0 && self.chosen() != Some(room.id.as_str())
    }

    /// The rooms [`Self::in_scope`], in order, but for the muted channels a
    /// server hides, and the channels it leaves off a list of those this
    /// account follows, with their threads. It finds the server once, so it
    /// suits going through every room, as [`Self::in_scope`] for each
    /// doesn't with many servers.
    pub fn scoped_rooms(&self) -> impl Iterator<Item = &ChatRoom> {
        self.rooms_in(&self.navigation)
    }

    /// [`Self::scoped_rooms`] for `navigation` rather than the open one: a
    /// server tree lists the channels of servers it isn't in.
    pub fn rooms_in<'a>(
        &'a self,
        navigation: &Navigation,
    ) -> impl Iterator<Item = &'a ChatRoom> + use<'a> {
        let favorites = (*navigation == Navigation::Favorites).then(|| {
            self.discord()
                .favorites
                .iter()
                .filter(|entry| entry.reference)
                .map(|entry| entry.id.as_str())
                .collect::<HashSet<_>>()
        });
        let server = match navigation {
            Navigation::DirectMessages | Navigation::Favorites => None,
            Navigation::Server(id) => self.servers.iter().find(|server| &server.id == id),
        };
        let channels: Option<HashSet<&str>> = match navigation {
            Navigation::DirectMessages | Navigation::Favorites => None,
            Navigation::Server(_) => Some(
                server
                    .map(|server| server.channels.iter().map(String::as_str).collect())
                    .unwrap_or_default(),
            ),
        };
        let hide_muted = server.is_some_and(|server| server.hide_muted);
        // A channel left off the list still shows while it, or a thread of
        // it, is open or mentions this account, as in Discord's client.
        let shown: HashSet<&str> = if server.is_some() {
            self.rooms
                .iter()
                .filter(|room| {
                    room.unlisted && (room.mentions > 0 || self.selected.as_ref() == Some(&room.id))
                })
                .map(|room| room.parent.as_deref().unwrap_or(&room.id))
                .collect()
        } else {
            HashSet::new()
        };
        self.rooms.iter().map(Arc::as_ref).filter(move |room| {
            if let Some(favorites) = &favorites {
                !room.locked
                    && !room.request
                    && ids::split_room(&room.id).is_some_and(|(_, id)| favorites.contains(id))
            } else {
                match &channels {
                    None => room.direct,
                    Some(channels) => {
                        !room.direct
                            && channels.contains(room.id.as_str())
                            && !(hide_muted && self.hidden_muted(room))
                            && !(room.unlisted
                                && !shown.contains(room.parent.as_deref().unwrap_or(&room.id)))
                    }
                }
            }
        })
    }

    /// The voice channels of the server `navigation` opens that its list
    /// leaves out, with Show All Channels off, for this account doesn't
    /// follow them, in the list's order: Discord's client lists those it
    /// may see in a section of their own after the categories.
    pub fn unfollowed_voice<'a>(
        &'a self,
        navigation: &Navigation,
    ) -> impl Iterator<Item = &'a ChatRoom> + use<'a> {
        let channels: HashSet<&str> = match navigation {
            Navigation::Server(id) => self
                .servers
                .iter()
                .find(|server| &server.id == id)
                .map(|server| server.channels.iter().map(String::as_str).collect())
                .unwrap_or_default(),
            Navigation::DirectMessages | Navigation::Favorites => HashSet::new(),
        };
        self.rooms.iter().map(Arc::as_ref).filter(move |room| {
            !channels.is_empty()
                && room.voice
                && room.unlisted
                && !room.locked
                && room.parent.is_none()
                && channels.contains(room.id.as_str())
        })
    }

    /// Who else is typing in the open conversation, as the strip over the
    /// composer says it, Discord's way: "Sam is typing...", "Sam and Riley
    /// are typing...", "A, B and C are typing...", then "Several people are
    /// typing...". Its pieces in order, each with whether it's a name (drawn
    /// strong); empty when nobody is.
    pub fn typing_line(&self) -> Vec<(&str, bool)> {
        match self.typing_names() {
            [] => Vec::new(),
            [one] => vec![(one.as_str(), true), (" is typing...", false)],
            [one, two] => vec![
                (one.as_str(), true),
                (" and ", false),
                (two.as_str(), true),
                (ARE_TYPING, false),
            ],
            [one, two, three] => vec![
                (one.as_str(), true),
                (", ", false),
                (two.as_str(), true),
                (" and ", false),
                (three.as_str(), true),
                (ARE_TYPING, false),
            ],
            _ => vec![("Several people", true), (ARE_TYPING, false)],
        }
    }

    /// What the strip says in place of [`Self::typing_line`] when its one to
    /// three names don't fit, as Discord's does: "Multiple people are
    /// typing...". None when there's no such line to shorten.
    pub fn typing_line_short(&self) -> Option<[(&'static str, bool); 2]> {
        (1..=3)
            .contains(&self.typing_names().len())
            .then_some([("Multiple people", true), (ARE_TYPING, false)])
    }

    pub fn typing_names(&self) -> &[String] {
        self.selected
            .as_ref()
            .and_then(|room| self.typing.get(room))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// How long until this account may send in `room` again, its
    /// slowmode's wait after its last message, at `now` (Unix
    /// milliseconds); 0 when it may.
    pub fn slowmode_wait(&self, room: &str, now: u64) -> u64 {
        let slowed = self
            .rooms
            .iter()
            .any(|listed| listed.id == room && listed.slowed && listed.slowmode > 0);
        match self.slowmode_until.get(room) {
            Some(until) if slowed => until.saturating_sub(now),
            _ => 0,
        }
    }

    /// Someone in the selected room, as far as Icebreak knows them: listed, found by a
    /// search, holding a role on show, writing lately, or only mentioned.
    pub fn person(&self, user: &str) -> Option<ChatMember> {
        let known = self
            .members
            .iter()
            .flatten()
            .flat_map(|members| members.iter())
            .chain(&self.found_members)
            .chain(
                self.role
                    .iter()
                    .flat_map(|role| role.members.iter().flatten()),
            )
            .find(|member| member.id == user);
        if let Some(member) = known {
            return Some(member.clone());
        }
        let sender = |message: &&Arc<ChatMessage>| {
            message.sender == user || ids::sender_of(&message.sender) == Some(user)
        };
        if let Some(message) = self.messages.iter().rev().find(sender) {
            return Some(ChatMember {
                bot: false,
                id: user.to_owned(),
                name: message.author.clone(),
                username: None,
                role: Role::Member,
                avatar: message.avatar.clone(),
                decoration: None,
                nameplate: None,
                style: None,
                group: None,
                presence: None,
                color: message.color,
                activity: None,
                activities: Default::default(),
                roles: Default::default(),
                timed_out_until: None,
                tag: None,
                group_icon: None,
                role_icon: None,
                boosting_since: None,
                color_end: None,
            });
        }
        // Someone in a Discord voice channel, as it lists them, the open
        // one's first; their profile fills in the rest.
        if let Some(person) = self
            .selected_room()
            .into_iter()
            .chain(self.rooms.iter().map(Arc::as_ref))
            .flat_map(|room| &room.people)
            .find(|person| person.id == user)
        {
            return Some(ChatMember {
                bot: false,
                id: user.to_owned(),
                name: person.name.clone(),
                username: None,
                role: Role::Member,
                avatar: person.avatar.clone(),
                decoration: None,
                nameplate: None,
                style: None,
                group: None,
                presence: None,
                color: None,
                activity: None,
                activities: Default::default(),
                roles: Default::default(),
                timed_out_until: None,
                tag: None,
                group_icon: None,
                role_icon: None,
                boosting_since: None,
                color_end: None,
            });
        }
        let target = Target::User(user.to_owned());
        let mentioned = self
            .messages
            .iter()
            .flat_map(|message| &message.mentions)
            .find(|mention| mention.target == target)
            .map(|mention| mention.text.trim_start_matches('@').to_owned());
        // Someone a server's settings list, with the roles that say who
        // outranks them.
        let listed = self
            .server_settings
            .as_ref()
            .and_then(|settings| settings.listed(user));
        // Matrix links name no one; their id does.
        let name = listed
            .map(|listed| listed.person.name.clone())
            .or(mentioned)
            .or_else(|| user.starts_with('@').then(|| user.to_owned()))?;
        Some(ChatMember {
            bot: false,
            id: user.to_owned(),
            name,
            username: None,
            role: Role::Member,
            avatar: listed.map(|listed| listed.person.avatar.clone()),
            decoration: None,
            nameplate: None,
            style: None,
            group: None,
            presence: None,
            color: None,
            activity: None,
            activities: Default::default(),
            roles: listed.map_or_else(Default::default, |listed| listed.roles.as_slice().into()),
            timed_out_until: None,
            tag: None,
            group_icon: None,
            role_icon: None,
            boosting_since: None,
            color_end: None,
        })
    }

    /// Who and what a message in the selected room may mention: its members, those
    /// found by name and those who wrote lately, this account among them as
    /// in Discord's client, then its roles and groups.
    pub fn mention_candidates(&self) -> Vec<Candidate> {
        let Some(room) = self.selected.as_deref() else {
            return vec![];
        };
        self.mention_candidates_in(room)
    }

    /// The split pane has its own authors. The main pane's member list,
    /// search results and roles may belong to a different server.
    pub fn mention_candidates_in(&self, room: &str) -> Vec<Candidate> {
        let Some((selected, people)) = self.mention_people_in(room) else {
            return Vec::new();
        };
        let chat_markdown = Network::of(room).info().markup == Markup::ChatMarkdown;
        let mut candidates: Vec<Candidate> = people
            .map(|person| person.into_candidate(chat_markdown))
            .collect();
        if selected {
            candidates.extend(self.mention_groups.iter().map(group_candidate));
        }
        candidates
    }

    pub(super) fn mention_suggestions_for(&self, sigil: char, query: &str) -> Vec<Candidate> {
        let Some(room) = self.selected.as_deref() else {
            return vec![];
        };
        if sigil == '#' {
            return mention::match_by(
                self.mention_groups.iter().filter(|group| group.channel),
                query,
                MENTION_SUGGESTIONS,
                |group| (group.name.as_str(), None),
            )
            .into_iter()
            .map(group_candidate)
            .collect();
        }
        if sigil != '@' {
            return vec![];
        }
        let chat_markdown = Network::of(room).info().markup == Markup::ChatMarkdown;
        let people = self
            .mention_people_in(room)
            .map(|(_, people)| {
                mention::match_by(people, query, MENTION_SUGGESTIONS, |person| {
                    (person.name, person.username)
                })
            })
            .unwrap_or_default();
        let groups = mention::match_by(
            self.mention_groups.iter().filter(|group| !group.channel),
            query,
            MENTION_GROUPS,
            |group| (group.name.as_str(), None),
        );
        people
            .into_iter()
            .map(|person| person.into_candidate(chat_markdown))
            .chain(groups.into_iter().map(group_candidate))
            .collect()
    }

    fn mention_people_in<'a>(
        &'a self,
        room: &str,
    ) -> Option<(bool, impl Iterator<Item = RawPerson<'a>> + use<'a>)> {
        let selected = self.selected.as_deref() == Some(room);
        let messages = if selected {
            &self.messages
        } else {
            let aside = self.aside.as_ref().filter(|aside| aside.room == room)?;
            &aside.messages
        };
        let chat_markdown = Network::of(room).info().markup == Markup::ChatMarkdown;
        let listed = self
            .members
            .iter()
            .flatten()
            .flat_map(|members| members.iter());
        let people = listed.chain(&self.found_members).map(|member| RawPerson {
            id: member.id.as_str(),
            name: member.name.as_str(),
            username: member.username.as_deref(),
            avatar: member.avatar.as_deref(),
            color: member.color,
        });
        let people = selected.then_some(people).into_iter().flatten();
        let authors = messages.iter().map(|message| RawPerson {
            id: message.sender.as_str(),
            name: message.author.as_str(),
            username: None,
            avatar: message.avatar.as_deref(),
            color: message.color,
        });
        let mut seen = HashSet::new();
        let iter = people.chain(authors).filter_map(move |mut person| {
            person.id = ids::sender_of(person.id).unwrap_or(person.id);
            if person.id.is_empty() || person.name.is_empty() || !seen.insert(person.id) {
                return None;
            }
            if !chat_markdown {
                person.username = Some(person.id);
            }
            Some(person)
        });
        Some((selected, iter))
    }
}

struct RawPerson<'a> {
    id: &'a str,
    name: &'a str,
    username: Option<&'a str>,
    avatar: Option<&'a str>,
    color: Option<u32>,
}

impl RawPerson<'_> {
    fn into_candidate(self, chat_markdown: bool) -> Candidate {
        Candidate {
            name: self.name.to_owned(),
            // Matrix names people by their user id.
            username: self.username.map(str::to_owned),
            mention: if chat_markdown {
                format!("<@{}>", self.id)
            } else {
                let name = self.name.replace(['[', ']'], "");
                format!("[{name}](https://matrix.to/#/{})", self.id)
            },
            avatar: self.avatar.map(str::to_owned),
            color: self.color,
            group: false,
            channel: false,
            voice: false,
        }
    }
}

fn group_candidate(group: &MentionGroup) -> Candidate {
    Candidate {
        name: group.name.clone(),
        username: None,
        mention: group.mention.clone(),
        avatar: None,
        color: group.color,
        group: true,
        channel: group.channel,
        voice: group.voice,
    }
}
