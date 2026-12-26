//! The `Event`s for accounts, notes, status, sounds and member lookups: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for accounts, notes, status, sounds and member lookups. It sends this only the [`Event`]s of this group.
pub(super) trait EventsAccount {
    fn events_account(&mut self, event: Event) -> Vec<Effect>;
}

impl EventsAccount for Application {
    fn events_account(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::People(PeopleEvent::FriendAdded(outcome)) => {
                if let Some(dialog) = &mut self.state.add_friend {
                    dialog.sending = false;
                    dialog.outcome = Some(outcome);
                }
            }
            Event::Account(_, AccountEvent::Unlinked) => return self.forget_discord(),
            Event::Account(_, AccountEvent::Switched) => return self.switched_discord(),
            Event::Account(_, AccountEvent::Accounts { accounts, active }) => {
                // An account no longer linked takes its drafts with it; the
                // active one's come back.
                self.discord_composers
                    .retain(|id, _| accounts.iter().any(|account| account.id == *id));
                if let Some(kept) = self.discord_composers.remove(&active) {
                    self.state.drafts.extend(kept.drafts);
                    self.state.compose.extend(kept.replies);
                    self.state.staged.extend(kept.files);
                }
                self.state.discord_mut().saved = accounts;
                self.state.discord_mut().active = active;
                // The list is what was stored, which may not have the connected
                // account's name yet.
                let own = self.state.view(Network::Discord).and_then(|view| {
                    let account = view.account.as_ref()?;
                    Some((
                        account.username.clone(),
                        account.name.clone(),
                        account.avatar.clone(),
                    ))
                });
                if let Some((username, name, avatar)) = own {
                    self.describe_active_account(&username, &name, &avatar);
                }
                if self.state.discord().saved.is_empty() {
                    self.state.manage_accounts = None;
                }
            }
            Event::Account(_, AccountEvent::SessionKept) => {
                self.state.discord_mut().session_kept = true;
            }
            Event::People(PeopleEvent::Note { user, result }) => {
                if let Ok(note) = &result {
                    for view in [&mut self.state.profile, &mut self.state.panel_profile]
                        .into_iter()
                        .flatten()
                        .filter(|view| view.profile.id == user && view.profile.note != *note)
                        .map(Arc::make_mut)
                    {
                        view.profile.note.clone_from(note);
                    }
                }
                if let Some(dialog) = self
                    .state
                    .person_dialog
                    .as_mut()
                    .filter(|dialog| dialog.user == user && dialog.ask == PersonAsk::Note)
                {
                    match result {
                        Ok(note) => dialog.text = Some(note),
                        Err(error) => {
                            dialog.text = Some(String::new());
                            dialog.error = Some(format!("Couldn't load your note: {error}"));
                        }
                    }
                }
            }
            Event::People(PeopleEvent::PersonSaved(result)) => {
                if let Some(dialog) = &mut self.state.person_dialog {
                    match result {
                        // Members shows the change.
                        Ok(()) => {
                            self.state.person_dialog = None;
                            return self.members_again();
                        }
                        Err(error) => {
                            dialog.saving = false;
                            dialog.error = Some(error);
                        }
                    }
                } else if let Err(error) = result {
                    // Remove From Group asks nothing first, so has no dialog
                    // to show its failure in.
                    self.state.show_error(error);
                }
            }
            Event::Account(_, AccountEvent::CustomStatusSet(Ok(()))) => {
                self.state.status_editor = None;
            }
            Event::Account(_, AccountEvent::CustomStatusSet(Err(error))) => {
                if let Some(editor) = &mut self.state.status_editor {
                    editor.saving = false;
                    editor.error = Some(error);
                }
            }
            Event::Room(RoomEvent::ChannelFavorited(result)) => {
                if let Err(error) = result {
                    self.state
                        .show_error(format!("Couldn't save your Favorites: {error}"));
                }
            }
            Event::Server(ServerEvent::ServerFiled(result)) => {
                if let Err(error) = result {
                    self.state
                        .show_error(format!("Couldn't save your server folders: {error}"));
                }
            }
            Event::Account(_, AccountEvent::StatusSet(result)) => {
                if let Err(error) = result {
                    self.state
                        .show_error(format!("Couldn't change your status: {error}"));
                }
            }
            Event::Expressions(ExpressionEvent::SoundboardVolumeSet(Err(error))) => {
                self.state
                    .show_error(format!("Couldn't change the soundboard volume: {error}"));
            }
            Event::Expressions(ExpressionEvent::JoinSoundSet(Err(error))) => {
                self.state
                    .show_error(format!("Couldn't change your entrance sound: {error}"));
            }
            Event::Expressions(ExpressionEvent::SoundboardVolumeSet(Ok(())))
            | Event::Expressions(ExpressionEvent::JoinSoundSet(Ok(()))) => {}
            Event::Expressions(ExpressionEvent::SoundCatalog(result)) => match result {
                Ok(groups) => {
                    // The sounds' custom emoji, for the chooser.
                    let pictures = groups
                        .iter()
                        .flat_map(|group| &group.sounds)
                        .filter_map(|sound| sound.picture.clone())
                        .collect();
                    self.state.sound_catalog = Some(groups);
                    return self.load_pictures(pictures);
                }
                Err(error) => {
                    self.state
                        .show_error(format!("Couldn't list the soundboard's sounds: {error}"));
                }
            },
            Event::Account(_, AccountEvent::ShowGameSet(result)) => {
                if let Err(error) = result {
                    self.state.discord_mut().show_game = !self.state.discord().show_game;
                    self.state.show_error(format!(
                        "Couldn't change sharing the game you play: {error}"
                    ));
                }
            }
            Event::People(PeopleEvent::RoleMembers {
                room,
                role,
                name,
                color,
                members,
            }) => {
                if self.state.selected.as_ref() == Some(&room)
                    && let Some(view) = self.state.role.as_mut().filter(|view| view.id == role)
                {
                    view.name = name;
                    view.color = color;
                    view.members = Some(members);
                }
            }
            Event::Room(RoomEvent::MentionGroups { room, groups }) => {
                if self.state.selected.as_ref() == Some(&room) {
                    self.state.mention_groups = groups;
                }
            }
            Event::People(PeopleEvent::MemberMatches {
                room,
                query,
                members,
            }) => {
                self.select_member_matches(&room, &query, &members);
                if self.state.selected.as_ref() == Some(&room) {
                    for member in members {
                        if !self
                            .state
                            .found_members
                            .iter()
                            .any(|known| known.id == member.id)
                        {
                            self.state.found_members.push(member);
                        }
                    }
                }
            }
            _ => unreachable!("the `match` in `mod.rs` sends only this group's events here"),
        }
        vec![]
    }
}
