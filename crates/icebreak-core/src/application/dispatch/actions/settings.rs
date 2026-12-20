//! The `Action`s for server settings, sign-in checks, person dialogs and Discord accounts: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for server settings, sign-in checks, person dialogs and Discord accounts. It sends this only the [`Action`]s of this group.
pub(super) trait ActionsSettings {
    fn actions_settings(&mut self, action: Action) -> Vec<Effect>;
}

impl ActionsSettings for Application {
    fn actions_settings(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::OpenServerSettings(place) => self.open_server_settings(place),
            Action::ServerSettingsSection(section) => self.server_settings_section(section),
            Action::WriteServerSetting { field, text } => {
                self.write_server_setting(field, text);
                vec![]
            }
            Action::ToggleServerSetting(toggle) => {
                self.toggle_server_setting(toggle);
                vec![]
            }
            Action::ChooseServerSetting(choice) => self.choose_server_setting(choice),
            Action::PickServerPicture { kind, path } => self.pick_server_picture(kind, path),
            Action::RemoveServerPicture(kind) => {
                self.remove_server_picture(kind);
                vec![]
            }
            Action::UndoServerSettings => {
                self.undo_server_settings();
                vec![]
            }
            Action::SaveServerSettings => self.save_server_settings(),
            Action::Roles(input) => self.role_input(input),
            Action::Emoji(input) => self.emoji_input(input),
            Action::Stickers(input) => self.sticker_input(input),
            Action::Soundboard(input) => self.soundboard_input(input),
            Action::ServerExtra(input) => self.server_extra_input(input),
            Action::Members(input) => self.member_input(input),
            Action::Ownership(input) => self.ownership_input(input),
            Action::Invites(input) => self.invite_input(input),
            Action::Bans(input) => self.ban_input(input),
            Action::AuditLog(input) => self.audit_log_input(input),
            Action::CloseServerSettings => {
                self.close_server_settings();
                vec![]
            }
            Action::ChooseMfa(method) => self.choose_mfa(method),
            Action::WriteMfa(code) => {
                self.write_mfa(code);
                vec![]
            }
            Action::ResendMfa => self.resend_mfa(),
            Action::ConfirmMfa => self.confirm_mfa(),
            Action::CancelMfa => self.cancel_mfa(),
            Action::ChangeRelationship {
                user,
                change,
                location,
            } => self.change_relationship(user, change, location),
            Action::AskPerson {
                user,
                ask,
                location,
            } => self.ask_person(user, ask, location),
            Action::AnswerPerson(text) => self.answer_person(text),
            Action::RemoveFromGroup(user) => self.remove_from_group(user),
            Action::ClosePersonDialog => {
                self.state.person_dialog = None;
                vec![]
            }
            Action::MentionPerson(user) => self.mention_person(user),
            Action::CallPerson(user) => self.call_person(user),
            Action::SaveNote { user, note } => self.save_note(user, note),
            Action::AskMember { place, user, ask } => self.ask_member(place, user, ask),
            Action::ChoosePersonOption(choice) => {
                if let Some(dialog) = &mut self.state.person_dialog {
                    dialog.choice = choice;
                }
                vec![]
            }
            Action::ChangeMember {
                place,
                user,
                change,
            } => self.change_member(place, user, change),
            Action::LinkDiscord => {
                if !self.can_link_discord() {
                    return vec![];
                }
                self.state.discord_link = Some(DiscordLink::Starting);
                self.state.discord_session_kept = false;
                vec![Effect::LinkDiscord]
            }
            Action::LinkDiscordToken(token) => {
                if !self.can_link_discord() {
                    return vec![];
                }
                if token.trim().is_empty() {
                    return vec![];
                }
                self.state.discord_link = Some(DiscordLink::Checking);
                self.state.discord_session_kept = false;
                vec![Effect::LinkDiscordToken(token)]
            }
            Action::OpenDiscordCaptcha => match &self.state.discord_link {
                Some(DiscordLink::Captcha(page)) => vec![Effect::OpenPage(page.clone())],
                _ => vec![],
            },
            Action::KeepDiscordLoginInFile(token) => {
                if self.state.discord_link != Some(DiscordLink::NoKeyring) {
                    return vec![];
                }
                let link = match token.filter(|token| !token.trim().is_empty()) {
                    Some(token) => {
                        self.state.discord_link = Some(DiscordLink::Checking);
                        Effect::LinkDiscordToken(token)
                    }
                    None => {
                        self.state.discord_link = Some(DiscordLink::Starting);
                        Effect::LinkDiscord
                    }
                };
                vec![Effect::KeepDiscordLoginInFile, link]
            }
            Action::OpenKeyringGuide => {
                vec![Effect::OpenPage(KEYRING_GUIDE.into())]
            }
            Action::CancelDiscordLink => match self.state.discord_link.take() {
                Some(_) => vec![Effect::StopDiscordLink],
                None => vec![],
            },
            Action::UnlinkDiscord => {
                if self.state.discord_linked && self.state.account.is_some() {
                    // Only the active account, as logging out in Discord does.
                    vec![Effect::Backend(Command::Discord(
                        if self.state.discord_active.is_empty() {
                            DiscordCommand::Unlink
                        } else {
                            DiscordCommand::RemoveAccount(self.state.discord_active.clone())
                        },
                    ))]
                } else {
                    vec![]
                }
            }
            Action::OpenManageAccounts => {
                if !self.state.discord_accounts.is_empty() {
                    self.state.manage_accounts = Some(ManageAccounts::default());
                }
                vec![]
            }
            Action::CloseManageAccounts => {
                self.state.manage_accounts = None;
                match self.state.discord_link.take() {
                    Some(_) => vec![Effect::StopDiscordLink],
                    None => vec![],
                }
            }
            Action::OpenAccountMenu(id) => {
                if let Some(dialog) = &mut self.state.manage_accounts {
                    let open = dialog.menu.as_deref() == Some(id.as_str());
                    dialog.menu = (!id.is_empty() && !open).then_some(id);
                }
                vec![]
            }
            Action::SwitchDiscordAccount(id) => {
                if let Some(dialog) = &mut self.state.manage_accounts {
                    dialog.menu = None;
                }
                if id == self.state.discord_active || !self.linked_account(&id) {
                    return vec![];
                }
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::SwitchAccount(id),
                ))]
            }
            Action::LogOutDiscordAccount(id) => {
                if let Some(dialog) = &mut self.state.manage_accounts {
                    dialog.menu = None;
                }
                if !self.linked_account(&id) {
                    return vec![];
                }
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::RemoveAccount(id),
                ))]
            }
            Action::OpenAddFriend => {
                if self.state.discord_user.is_some() {
                    self.state.add_friend = Some(AddFriend::default());
                }
                vec![]
            }
            Action::AddFriend(username) => self.add_friend(username),
            Action::CloseAddFriend => {
                self.state.add_friend = None;
                vec![]
            }
            Action::OpenStatusEditor => {
                if self.state.discord_user.is_some() {
                    self.state.status_editor = Some(StatusEditor::default());
                }
                vec![]
            }
            Action::SetCustomStatus {
                emoji,
                text,
                clear_after,
            } => self.set_custom_status(emoji, text, clear_after),
            Action::ClearCustomStatus => self.save_status(None),
            Action::CloseStatusEditor => {
                self.state.status_editor = None;
                vec![]
            }
            _ => unreachable!("the `match` in `mod.rs` sends only this group's actions here"),
        }
    }
}
