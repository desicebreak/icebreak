//! The linked Discord account: friends and requests, usernames, the custom status, person dialogs, recent mentions and the panel profile.

use crate::application::prelude::*;
use icebreak_app_account::dm_profile;
use icebreak_app_account::prelude::*;
use icebreak_app_state::prelude::*;
use icebreak_model::chat::CustomStatus;
use icebreak_protocol::chat::RelationshipChange;

#[doc(hidden)]
pub trait DiscordFriends {
    fn add_friend(&mut self, username: String) -> Vec<Effect>;
    fn change_username(&mut self, username: String, password: String) -> Vec<Effect>;
    fn username_changed(&mut self, result: Result<String, String>);
    fn set_custom_status(
        &mut self,
        emoji: Option<String>,
        text: String,
        clear_after: ClearAfter,
    ) -> Vec<Effect>;
    fn answer_request(&self, room: String, accept: bool) -> Vec<Effect>;
    /// Keeps the profile beside a one-to-one DM to the open DM's other
    /// person, fetching the rest of a Discord profile once per person.
    fn show_panel_profile(&mut self) -> Vec<Effect>;
    /// Sends the custom status to Discord from its dialog.
    fn save_status(&mut self, status: Option<CustomStatus>) -> Vec<Effect>;
    fn change_relationship(
        &self,
        user: String,
        change: RelationshipChange,
        location: &'static str,
    ) -> Vec<Effect>;
    /// Opens a dialog about a Discord user, from their DM's menu, their
    /// menu as a server member or their profile's, which `location` names,
    /// fetching the note it shows. A server's own dialogs open through
    /// `ask_member`.
    fn ask_person(&mut self, user: String, ask: PersonAsk, location: &'static str) -> Vec<Effect>;
    /// Takes `user` out of the open group DM this account owns, with no
    /// dialog first: Discord's client removes them as soon as Remove From
    /// Group is chosen. A failure shows as a notice.
    fn remove_from_group(&self, user: String) -> Vec<Effect>;
    /// Carries out what the person dialog asks for: saving the note or
    /// nickname written, unfriending or blocking, or a member's change with
    /// its reason.
    fn answer_person(&mut self, text: String) -> Vec<Effect>;
    /// Asks for this account's recent mentions under the Mentions inbox's
    /// filter. A filter that may list what the kept ones lack (a kind turned
    /// back on, another server or all of them) lets them go until the answer
    /// comes, as Discord's client clears its list; a narrower one keeps
    /// them, the view hiding what it leaves out.
    fn load_recent_mentions(&mut self, query: icebreak_model::chat::MentionsQuery) -> Vec<Effect>;
    /// The account's recent mentions came for `query`, each with its room:
    /// the newest first, as Discord lists them, up to [`RECENT_MENTIONS`].
    /// They take the place of those kept, as Discord's client's first page
    /// does; an answer to a query since changed is dropped.
    fn recent_mentions_came(
        &mut self,
        query: icebreak_model::chat::MentionsQuery,
        result: Result<Vec<(String, ChatMessage)>, String>,
    );
}

impl DiscordFriends for Application {
    fn add_friend(&mut self, username: String) -> Vec<Effect> {
        let username = username.trim().trim_start_matches('@').to_lowercase();
        let Some(dialog) = self
            .state
            .add_friend
            .as_mut()
            .filter(|dialog| !dialog.sending)
        else {
            return vec![];
        };
        if username.is_empty() {
            return vec![];
        }
        dialog.sending = true;
        dialog.outcome = None;
        vec![Effect::Backend(Command::People(PeopleCommand::AddFriend {
            username,
        }))]
    }

    fn change_username(&mut self, username: String, password: String) -> Vec<Effect> {
        if self.state.username_saving {
            return vec![];
        }
        let username = username.trim().trim_start_matches('@').to_lowercase();
        if let Err(reason) = validate_discord_username(&username) {
            self.state.username_error = Some(reason.into());
            return vec![];
        }
        if password.is_empty() {
            self.state.username_error = Some("Enter your current password.".into());
            return vec![];
        }
        if self.state.discord().username.as_deref() == Some(username.as_str()) {
            self.state.username_error = Some("That's already your username.".into());
            return vec![];
        }
        self.state.username_saving = true;
        self.state.username_error = None;
        vec![Effect::Backend(Command::Account(
            AccountCommand::ChangeUsername { username, password },
        ))]
    }

    fn username_changed(&mut self, result: Result<String, String>) {
        self.state.username_saving = false;
        match result {
            Ok(username) => {
                self.state.username_error = None;
                // Only the username: with Matrix, the account's name and
                // avatar shown are Matrix's, not this Discord account's.
                self.describe_active_account(&username, "", "");
                self.state.discord_mut().username = Some(username);
            }
            Err(error) => {
                self.state.username_error = Some(error);
            }
        }
    }

    fn set_custom_status(
        &mut self,
        emoji: Option<String>,
        text: String,
        clear_after: ClearAfter,
    ) -> Vec<Effect> {
        let text = text.trim().to_owned();
        let emoji = emoji.filter(|emoji| !emoji.is_empty());
        if text.is_empty() && emoji.is_none() {
            return self.dispatch(Action::Settings(SettingsAction::ClearCustomStatus));
        }
        let (emoji, emoji_id) = match emoji {
            Some(name) if name.contains(':') => match self.status_emoji(&name) {
                Ok(found) => (
                    Some(found.text.trim_matches(':').to_owned()),
                    Some(found.id),
                ),
                Err(error) => {
                    if let Some(editor) = &mut self.state.status_editor {
                        editor.error = Some(error.into());
                    }
                    return vec![];
                }
            },
            emoji => (emoji, None),
        };
        let status = CustomStatus {
            text,
            emoji,
            emoji_id,
            expires_at_ms: clear_after.at(chrono::Local::now()),
        };
        self.save_status(Some(status))
    }

    fn answer_request(&self, room: String, accept: bool) -> Vec<Effect> {
        let asks = |known: &ChatRoom| known.id == room && known.request;
        if !self.state.discord().online || !self.state.rooms.iter().any(|known| asks(known)) {
            return vec![];
        }
        vec![Effect::Backend(Command::People(
            PeopleCommand::AnswerRequest { room, accept },
        ))]
    }

    fn show_panel_profile(&mut self) -> Vec<Effect> {
        let room = self.state.one_to_one().filter(|_| self.state.profile_panel);
        let Some((room, person)) = room.and_then(|room| Some((room, room.person.clone()?))) else {
            self.state.panel_profile = None;
            return vec![];
        };
        if self
            .state
            .panel_profile
            .as_ref()
            .is_some_and(|view| view.profile.id == person)
        {
            return vec![];
        }
        let fetch = room.network == Network::Discord && !self.state.preview;
        let (room, profile) = (room.id.clone(), dm_profile(room, person.clone()));
        self.state.panel_profile = Some(Arc::new(ProfileView {
            profile,
            large: false,
            loading: fetch,
            kept: false,
            note: None,
            // It shows the first of each, asked for once the profile is in.
            board_open: fetch,
            activity_open: fetch,
            wishlist_open: fetch,
        }));
        if fetch {
            vec![Effect::Backend(Command::People(PeopleCommand::Profile {
                room,
                user: person,
                effect: self.state.cosmetics.effects,
                // The DM's panel draws no frame, so nothing of one is fetched.
                frame: false,
                badges: self.state.cosmetics.badges,
            }))]
        } else {
            vec![]
        }
    }

    fn save_status(&mut self, status: Option<CustomStatus>) -> Vec<Effect> {
        let Some(editor) = self
            .state
            .status_editor
            .as_mut()
            .filter(|editor| !editor.saving)
        else {
            return vec![];
        };
        editor.saving = true;
        editor.error = None;
        vec![Effect::Backend(Command::Account(
            AccountCommand::SetCustomStatus(status),
        ))]
    }

    fn change_relationship(
        &self,
        user: String,
        change: RelationshipChange,
        location: &'static str,
    ) -> Vec<Effect> {
        if self.state.discord().user.is_none() || self.state.preview {
            return vec![];
        }
        vec![Effect::Backend(Command::People(
            PeopleCommand::Relationship {
                user,
                change,
                location,
            },
        ))]
    }

    fn ask_person(&mut self, user: String, ask: PersonAsk, location: &'static str) -> Vec<Effect> {
        if self.state.discord().user.is_none()
            || self.state.preview
            || self.state.relation(&user) == Relation::Me
            || user.starts_with('@')
        {
            return vec![];
        }
        if ask == PersonAsk::Call && self.state.skip_call_prompt {
            return self.call_person(user);
        }
        let friend = self
            .state
            .discord()
            .friends
            .iter()
            .find(|friend| friend.id == user);
        // As their DM names them, or the open channel, or their profile.
        let name = self
            .state
            .dm_with(&user)
            .map(|room| room.name.clone())
            .or_else(|| self.state.person(&user).map(|person| person.name))
            .or_else(|| friend.map(|friend| friend.name.clone()))
            .or_else(|| {
                self.state
                    .profile
                    .as_ref()
                    .filter(|view| view.profile.id == user)
                    .map(|view| view.profile.name.clone())
            });
        let Some(name) = name else {
            return vec![];
        };
        let mut server = None;
        let text = match ask {
            PersonAsk::Note => None,
            PersonAsk::Nickname => match friend {
                Some(friend) => Some(friend.nickname.clone().unwrap_or_default()),
                None => return vec![],
            },
            PersonAsk::Call | PersonAsk::Unfriend | PersonAsk::Block => Some(String::new()),
            PersonAsk::TransferGroupOwnership => {
                if !self.can_manage_group_member(&user) {
                    return vec![];
                }
                let Some(room) = self.state.selected.clone() else {
                    return vec![];
                };
                server = Some(room);
                Some(String::new())
            }
            PersonAsk::ServerNickname | PersonAsk::Timeout | PersonAsk::Kick | PersonAsk::Ban => {
                return vec![];
            }
        };
        self.state.person_dialog = Some(PersonDialog {
            user: user.clone(),
            name,
            ask,
            location,
            text,
            saving: false,
            error: None,
            server,
            choice: 0,
        });
        if ask == PersonAsk::Note {
            vec![Effect::Backend(Command::People(PeopleCommand::Note {
                user,
            }))]
        } else {
            vec![]
        }
    }

    fn remove_from_group(&self, user: String) -> Vec<Effect> {
        if !self.can_manage_group_member(&user) {
            return vec![];
        }
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        vec![Effect::Backend(Command::People(
            PeopleCommand::RemoveFromGroup { room, user },
        ))]
    }

    fn answer_person(&mut self, text: String) -> Vec<Effect> {
        let Some(dialog) = self
            .state
            .person_dialog
            .as_mut()
            .filter(|dialog| !dialog.saving && dialog.text.is_some())
        else {
            return vec![];
        };
        let user = dialog.user.clone();
        let location = dialog.location;
        let text = text.trim().to_owned();
        let command = match dialog.ask {
            PersonAsk::Call => {
                self.state.person_dialog = None;
                return self.call_person(user);
            }
            PersonAsk::Note => PeopleCommand::SetNote { user, note: text },
            PersonAsk::Nickname => PeopleCommand::SetNickname {
                user,
                nickname: text,
            },
            PersonAsk::Unfriend | PersonAsk::Block => {
                let change = if dialog.ask == PersonAsk::Block {
                    RelationshipChange::Block
                } else {
                    RelationshipChange::Unfriend
                };
                self.state.person_dialog = None;
                // Discord's client names a confirmation by the menu it came from.
                return self.change_relationship(user, change, location);
            }
            PersonAsk::TransferGroupOwnership => {
                let Some(room) = dialog.server.clone() else {
                    return vec![];
                };
                PeopleCommand::TransferGroupOwnership { room, user }
            }
            PersonAsk::ServerNickname | PersonAsk::Timeout | PersonAsk::Kick | PersonAsk::Ban => {
                let Some(server) = dialog.server.clone() else {
                    return vec![];
                };
                let change =
                    icebreak_app_state::state::members::change(dialog.ask, dialog.choice, text);
                PeopleCommand::Member {
                    server,
                    user,
                    change,
                }
            }
        };
        dialog.saving = true;
        dialog.error = None;
        vec![Effect::Backend(Command::from(command))]
    }

    fn load_recent_mentions(&mut self, query: icebreak_model::chat::MentionsQuery) -> Vec<Effect> {
        if self
            .state
            .recent_mentions_query
            .as_ref()
            .is_some_and(|before| query.widens(before))
        {
            self.state.recent_mentions = Arc::default();
        }
        self.state.recent_mentions_query = Some(query.clone());
        if self.state.preview {
            return vec![];
        }
        tracing::info!(?query, "asking for recent mentions");
        vec![Effect::Backend(Command::Room(RoomCommand::RecentMentions(
            query,
        )))]
    }

    fn recent_mentions_came(
        &mut self,
        query: icebreak_model::chat::MentionsQuery,
        result: Result<Vec<(String, ChatMessage)>, String>,
    ) {
        match result {
            // One that came after the account was unlinked isn't kept.
            Ok(_) if self.state.discord().user.is_none() => {}
            Ok(_) if self.state.recent_mentions_query.as_ref() != Some(&query) => {
                tracing::info!(?query, "dropped recent mentions for an old filter");
            }
            Ok(mentions) => {
                let mut kept: Vec<_> = mentions
                    .into_iter()
                    .map(|(room, message)| (room, Arc::new(message)))
                    .collect();
                kept.sort_by_key(|(_, message)| std::cmp::Reverse(message.timestamp));
                kept.truncate(RECENT_MENTIONS);
                tracing::info!(kept = kept.len(), "listed recent mentions");
                self.state.recent_mentions = Arc::new(kept);
            }
            Err(error) => {
                tracing::warn!(%error, "could not list recent mentions");
            }
        }
    }
}

/// Checks a Discord username as Discord's client does before asking whether
/// it's free, in its order and words: letters, numbers, underscores and
/// periods only, no two periods together, 2 to 32 characters.
fn validate_discord_username(username: &str) -> Result<(), &'static str> {
    if !username
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
    {
        return Err("Please only use numbers, letters, underscores _ , or periods.");
    }
    if username.contains("..") {
        return Err("Username cannot contain repeating dots.");
    }
    if username.len() < 2 || username.len() > 32 {
        return Err("This must be 2\u{2013}32 characters.");
    }
    Ok(())
}
