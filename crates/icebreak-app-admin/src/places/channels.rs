//! Invites, and making and changing channels and threads.

use super::*;
use icebreak_model::chat::ThreadEdit;

#[doc(hidden)]
pub trait PlacesChannelActions {
    fn open_invite(&mut self, place: String) -> Vec<Effect>;

    /// Asks Discord for a new link for the invite dialog, unless one is on
    /// its way or the choices are none Discord's dialog offers.
    fn make_invite(&mut self, max_age: u32, max_uses: u32) -> Vec<Effect>;

    fn invite_made(&mut self, room: String, result: Result<String, String>);

    /// Sends someone an invite to a server their menu's submenu lists.
    fn invite_to_server(&self, user: String, server: String) -> Vec<Effect>;

    /// Says why an invite didn't go. One that went shows in the DM, which
    /// lists it, as Discord's client shows it.
    fn invite_sent(&mut self, user: &str, result: Result<(), String>);

    /// Sends the open invite dialog's link to a friend, once.
    fn invite_friend(&mut self, user: String) -> Vec<Effect>;

    /// Opens the dialog that makes a channel of `kind` from a Discord
    /// server's menu, or from a channel's, one like it in its category.
    fn new_channel(&mut self, place: String, kind: ChannelKind) -> Vec<Effect>;

    /// Opens a Discord channel's or category's dialog from its menu: to
    /// copy it, or to make sure before deleting it.
    fn ask_channel(&mut self, ask: ChannelAsk) -> Vec<Effect>;

    /// Carries out the channel dialog with what it was given: of `kind`, text
    /// or voice, for a channel it makes.
    fn save_channel(&mut self, kind: ChannelKind, settings: ChannelSettings) -> Vec<Effect>;

    fn save_thread_edit(&mut self, name: String, picked: Vec<String>) -> Vec<Effect>;

    /// Closes the channel dialog once Discord did what it asked, opening a
    /// text channel it made, as Discord's client does; or says why not.
    fn channel_saved(&mut self, result: Result<Option<String>, String>) -> Vec<Effect>;
}
impl PlacesChannelActions for Application {
    fn open_invite(&mut self, place: String) -> Vec<Effect> {
        if !self.menu_choices(&place).contains(&MenuChoice::Invite) {
            return vec![];
        }
        let Some(room) = self.invite_channel(&place) else {
            return vec![];
        };
        let listed = self.state.rooms.iter().find(|known| known.id == room);
        let server = self
            .state
            .servers
            .iter()
            .find(|server| server.channels.contains(&room));
        self.state.invite = Some(InviteDialog {
            server: server.map(|server| server.name.clone()).unwrap_or_default(),
            channel: listed.map(|room| room.name.clone()).unwrap_or_default(),
            voice: listed.is_some_and(|room| room.voice),
            room,
            max_age: FIRST_INVITE.0,
            max_uses: FIRST_INVITE.1,
            link: None,
            making: false,
            invited: Vec::new(),
            error: None,
        });
        self.make_invite(FIRST_INVITE.0, FIRST_INVITE.1)
    }

    fn make_invite(&mut self, max_age: u32, max_uses: u32) -> Vec<Effect> {
        let offered = INVITE_AGES.contains(&max_age) && INVITE_USES.contains(&max_uses);
        let Some(invite) = self
            .state
            .invite
            .as_mut()
            .filter(|invite| !invite.making && offered)
        else {
            return vec![];
        };
        invite.max_age = max_age;
        invite.max_uses = max_uses;
        invite.making = true;
        invite.error = None;
        vec![Effect::Backend(Command::Server(
            ServerCommand::CreateInvite {
                room: invite.room.clone(),
                max_age,
                max_uses,
            },
        ))]
    }

    fn invite_made(&mut self, room: String, result: Result<String, String>) {
        let Some(invite) = self
            .state
            .invite
            .as_mut()
            .filter(|invite| invite.room == room && invite.making)
        else {
            return;
        };
        invite.making = false;
        match result {
            Ok(code) => invite.link = Some(format!("https://discord.gg/{code}")),
            Err(error) => invite.error = Some(error),
        }
    }

    fn invite_to_server(&self, user: String, server: String) -> Vec<Effect> {
        if self
            .invite_servers(&user)
            .iter()
            .any(|listed| listed.id == server)
            && let Some(room) = self.state.directory_of(&server).invite_channel(&server)
        {
            return vec![Effect::Backend(Command::Server(
                ServerCommand::SendInvite {
                    user,
                    room,
                    link: None,
                },
            ))];
        }
        let _ = (user, server);
        vec![]
    }

    fn invite_sent(&mut self, user: &str, result: Result<(), String>) {
        // From the open dialog, which says how it went.
        if let Some(invite) = self.state.invite.as_mut()
            && let Some(at) = invite
                .invited
                .iter()
                .position(|(known, sent)| known == user && !sent)
        {
            match result {
                Ok(()) => invite.invited[at].1 = true,
                Err(error) => {
                    invite.invited.remove(at);
                    invite.error = Some(error);
                }
            }
            return;
        }
        if let Err(error) = result {
            self.state.show_error(error);
        }
    }

    fn invite_friend(&mut self, user: String) -> Vec<Effect> {
        let friend = self
            .state
            .discord()
            .friends
            .iter()
            .any(|friend| friend.id == user);
        let Some(invite) = self.state.invite.as_mut().filter(|invite| {
            friend && !invite.making && invite.invited.iter().all(|(known, _)| *known != user)
        }) else {
            return vec![];
        };
        let Some(link) = invite.link.clone() else {
            return vec![];
        };
        invite.error = None;
        invite.invited.push((user.clone(), false));
        vec![Effect::Backend(Command::Server(
            ServerCommand::SendInvite {
                user,
                room: invite.room.clone(),
                link: Some(link),
            },
        ))]
    }

    fn new_channel(&mut self, place: String, kind: ChannelKind) -> Vec<Effect> {
        let choice = if kind == ChannelKind::Category {
            MenuChoice::CreateCategory
        } else {
            MenuChoice::CreateChannel
        };
        // A category's "+" makes a channel in it, as Discord's does; its
        // menu doesn't offer it.
        let in_category = kind != ChannelKind::Category && self.state.is_category(&place);
        let allowed = if in_category {
            self.may_create_channel(&place)
        } else {
            self.menu_choices(&place).contains(&choice)
        };
        if !allowed {
            return vec![];
        }
        // In the category it's in, or the category itself.
        let parent = self
            .category_of(&place)
            .or_else(|| in_category.then(|| place.clone()));
        let name = parent
            .as_deref()
            .and_then(|category| {
                self.categories(&self.server_of(category)?)
                    .into_iter()
                    .find(|known| known.id == category)
            })
            .map(|category| category.name)
            .unwrap_or_default();
        let kind = match self.state.rooms.iter().find(|room| room.id == place) {
            Some(room) if room.voice => ChannelKind::Voice,
            Some(_) => ChannelKind::Text,
            None => kind,
        };
        let private = parent
            .as_deref()
            .is_some_and(|parent| self.keeps_out(parent, VIEW_CHANNEL));
        self.open_channel_dialog(
            &place,
            ChannelAsk::Create { parent },
            name,
            kind,
            Some(ChannelSettings {
                private,
                ..Default::default()
            }),
        );
        vec![]
    }

    fn ask_channel(&mut self, ask: ChannelAsk) -> Vec<Effect> {
        let (room, choice) = match &ask {
            ChannelAsk::Duplicate(room) => (room.clone(), MenuChoice::DuplicateChannel),
            ChannelAsk::EditThread(room) => (room.clone(), MenuChoice::EditThread),
            ChannelAsk::EditThreadTags(room) => (room.clone(), MenuChoice::EditThreadTags),
            ChannelAsk::ArchiveThread { room, archived } => (
                room.clone(),
                if *archived {
                    MenuChoice::CloseThread
                } else {
                    MenuChoice::ReopenThread
                },
            ),
            ChannelAsk::Delete(room) => (room.clone(), MenuChoice::DeleteChannel),
            ChannelAsk::Create { .. } => return vec![],
        };
        if !self.menu_choices(&room).contains(&choice) {
            return vec![];
        }
        let kind = self.channel_kind(&room);
        let name = self.channel_title(&room);
        let name = match ids::split_room(&room) {
            Some((_, id)) if self.is_thread(&room) => self
                .state
                .directory_of(&room)
                .channel_name(&room, id)
                .map_or(name, |(name, _)| name),
            _ => name,
        };
        let settings = ChannelSettings {
            name: if matches!(ask, ChannelAsk::Delete(_)) {
                String::new()
            } else {
                name.clone()
            },
            ..Default::default()
        };
        self.open_channel_dialog(&room, ask, name, kind, Some(settings));
        vec![]
    }

    fn save_channel(&mut self, kind: ChannelKind, settings: ChannelSettings) -> Vec<Effect> {
        let Some(dialog) = self
            .state
            .channel_dialog
            .as_ref()
            .filter(|dialog| !dialog.saving)
        else {
            return vec![];
        };
        match &dialog.ask {
            ChannelAsk::EditThread(_) | ChannelAsk::ArchiveThread { .. } => {
                return self.save_thread_edit(settings.name, vec![]);
            }
            ChannelAsk::Delete(room)
                if self.is_thread(room)
                    && !self.menu_choices(room).contains(&MenuChoice::DeleteChannel) =>
            {
                return self.thread_edit_error("You can no longer delete this thread.");
            }
            ChannelAsk::EditThreadTags(_) => return vec![],
            _ => {}
        }
        let Some(dialog) = self
            .state
            .channel_dialog
            .as_mut()
            .filter(|dialog| !dialog.saving && dialog.settings.is_some())
        else {
            return vec![];
        };
        let kind = match dialog.ask {
            // Making a channel chooses its kind; a category stays one, and
            // a channel stays what it was.
            ChannelAsk::Create { .. } if dialog.kind != ChannelKind::Category => {
                let known =
                    kind != ChannelKind::Category && (dialog.community || !kind.needs_community());
                if known { kind } else { ChannelKind::Text }
            }
            _ => dialog.kind,
        };
        let mut settings = settings;
        settings.name.truncate(settings.name.trim_end().len());
        let leading = settings.name.len() - settings.name.trim_start().len();
        settings.name.drain(..leading);
        // Discord's text channel names are lower case, with dashes for spaces.
        if kind.is_text() {
            settings.name = settings
                .name
                .to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("-");
        }
        let deleting = matches!(dialog.ask, ChannelAsk::Delete(_));
        let problem = if deleting {
            None
        } else if settings.name.is_empty() {
            Some("Give it a name.".to_owned())
        } else if settings.name.chars().count() > CHANNEL_NAME_LIMIT {
            Some(format!(
                "Names can be up to {CHANNEL_NAME_LIMIT} characters."
            ))
        } else if settings.topic.chars().count() > CHANNEL_TOPIC_LIMIT {
            Some(format!(
                "Topics can be up to {CHANNEL_TOPIC_LIMIT} characters."
            ))
        } else if !SLOWMODES.contains(&settings.slowmode) {
            Some("Pick one of the slowmodes.".to_owned())
        } else {
            None
        };
        if let Some(problem) = problem {
            dialog.error = Some(problem);
            return vec![];
        }
        dialog.saving = true;
        dialog.error = None;
        dialog.kind = kind;
        let (ask, server) = (dialog.ask.clone(), dialog.server.clone());
        let command = match ask {
            ChannelAsk::Create { parent } => ServerCommand::CreateChannel {
                overwrites: self.new_overwrites(parent.as_deref(), &server, kind, settings.private),
                server,
                kind,
                parent,
                copy_of: None,
                settings: Box::new(settings),
            },
            ChannelAsk::Duplicate(room) => ServerCommand::CreateChannel {
                overwrites: vec![],
                server,
                kind,
                parent: None,
                copy_of: Some(room),
                settings: Box::new(settings),
            },
            ChannelAsk::Delete(room) => ServerCommand::DeleteChannel { room },
            ChannelAsk::EditThread(_)
            | ChannelAsk::EditThreadTags(_)
            | ChannelAsk::ArchiveThread { .. } => return vec![],
        };
        vec![Effect::Backend(Command::from(command))]
    }

    fn save_thread_edit(&mut self, name: String, picked: Vec<String>) -> Vec<Effect> {
        let Some(dialog) = self
            .state
            .channel_dialog
            .as_ref()
            .filter(|dialog| !dialog.saving)
        else {
            return vec![];
        };
        let (room, choice, edit) = match &dialog.ask {
            ChannelAsk::EditThread(room) => {
                let name = name.trim();
                if name.is_empty() || name.chars().count() > CHANNEL_NAME_LIMIT {
                    return self.thread_edit_error("Enter a title between 1 and 100 characters.");
                }
                (
                    room,
                    MenuChoice::EditThread,
                    ThreadEdit::Name(name.to_owned()),
                )
            }
            ChannelAsk::EditThreadTags(room) => {
                let Some((forum, current)) = self.thread_tags(room) else {
                    return self.thread_edit_error("The forum's tags are no longer available.");
                };
                let manages = self.may(room, Permission::ManageThreads);
                let tags: Vec<_> = forum
                    .tags
                    .into_iter()
                    .filter_map(|tag| {
                        let selected = if tag.moderated && !manages {
                            current.contains(&tag.id)
                        } else {
                            picked.contains(&tag.id)
                        };
                        selected.then_some(tag.id)
                    })
                    .collect();
                if tags.len() > POST_TAGS || forum.require_tag && tags.is_empty() {
                    return self.thread_edit_error(
                        "Choose up to five tags and keep at least one if the forum requires it.",
                    );
                }
                (room, MenuChoice::EditThreadTags, ThreadEdit::Tags(tags))
            }
            ChannelAsk::ArchiveThread { room, archived } => (
                room,
                if *archived {
                    MenuChoice::CloseThread
                } else {
                    MenuChoice::ReopenThread
                },
                ThreadEdit::Archived(*archived),
            ),
            _ => return vec![],
        };
        if !self.menu_choices(room).contains(&choice) {
            return self.thread_edit_error("You can no longer make this change to the thread.");
        }
        let room = room.clone();
        if let Some(dialog) = self.state.channel_dialog.as_mut() {
            dialog.saving = true;
            dialog.error = None;
        }
        vec![Effect::Backend(Command::Room(RoomCommand::EditThread {
            room,
            edit,
        }))]
    }

    fn channel_saved(&mut self, result: Result<Option<String>, String>) -> Vec<Effect> {
        let Some(dialog) = self
            .state
            .channel_dialog
            .as_mut()
            .filter(|dialog| dialog.saving)
        else {
            return vec![];
        };
        match result {
            Ok(made) => {
                if dialog.kind.is_text() {
                    self.pending_open = made;
                }
                let effects = match self.state.forum.as_mut() {
                    Some(forum) => forum.post_saved(&dialog.ask),
                    None => vec![],
                };
                self.state.channel_dialog = None;
                effects
            }
            Err(error) => {
                dialog.saving = false;
                dialog.error = Some(error);
                vec![]
            }
        }
    }
}
