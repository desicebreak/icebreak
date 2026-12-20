//! The `Action`s for server settings, sign-in checks, person dialogs and Discord accounts: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for server settings, sign-in checks, person dialogs and Discord accounts. It takes this group's [`SettingsAction`]s.
pub(super) trait ActionsSettings {
    fn actions_settings(&mut self, action: SettingsAction) -> Vec<Effect>;
}

impl ActionsSettings for Application {
    fn actions_settings(&mut self, action: SettingsAction) -> Vec<Effect> {
        match action {
            SettingsAction::OpenServerSettings(place) => self.open_server_settings(place),
            SettingsAction::ServerSettingsSection(section) => self.server_settings_section(section),
            SettingsAction::WriteServerSetting { field, text } => {
                self.write_server_setting(field, text);
                vec![]
            }
            SettingsAction::ToggleServerSetting(toggle) => {
                self.toggle_server_setting(toggle);
                vec![]
            }
            SettingsAction::ChooseServerSetting(choice) => self.choose_server_setting(choice),
            SettingsAction::PickServerPicture { kind, path } => {
                self.pick_server_picture(kind, path)
            }
            SettingsAction::RemoveServerPicture(kind) => {
                self.remove_server_picture(kind);
                vec![]
            }
            SettingsAction::UndoServerSettings => {
                self.undo_server_settings();
                vec![]
            }
            SettingsAction::SaveServerSettings => self.save_server_settings(),
            SettingsAction::Roles(input) => self.role_input(input),
            SettingsAction::Emoji(input) => self.emoji_input(input),
            SettingsAction::Stickers(input) => self.sticker_input(input),
            SettingsAction::Soundboard(input) => self.soundboard_input(input),
            SettingsAction::ServerExtra(input) => self.server_extra_input(input),
            SettingsAction::Members(input) => self.member_input(input),
            SettingsAction::Ownership(input) => self.ownership_input(input),
            SettingsAction::Invites(input) => self.invite_input(input),
            SettingsAction::Bans(input) => self.ban_input(input),
            SettingsAction::AuditLog(input) => self.audit_log_input(input),
            SettingsAction::CloseServerSettings => {
                self.close_server_settings();
                vec![]
            }
            SettingsAction::ChooseMfa(method) => self.choose_mfa(method),
            SettingsAction::WriteMfa(code) => {
                self.write_mfa(code);
                vec![]
            }
            SettingsAction::ResendMfa => self.resend_mfa(),
            SettingsAction::ConfirmMfa => self.confirm_mfa(),
            SettingsAction::CancelMfa => self.cancel_mfa(),
            SettingsAction::ChangeRelationship {
                user,
                change,
                location,
            } => self.change_relationship(user, change, location),
            SettingsAction::AskPerson {
                user,
                ask,
                location,
            } => self.ask_person(user, ask, location),
            SettingsAction::AnswerPerson(text) => self.answer_person(text),
            SettingsAction::RemoveFromGroup(user) => self.remove_from_group(user),
            SettingsAction::ClosePersonDialog => {
                self.state.person_dialog = None;
                vec![]
            }
            SettingsAction::MentionPerson(user) => self.mention_person(user),
            SettingsAction::CallPerson(user) => self.call_person(user),
            SettingsAction::SaveNote { user, note } => self.save_note(user, note),
            SettingsAction::AskMember { place, user, ask } => self.ask_member(place, user, ask),
            SettingsAction::ChoosePersonOption(choice) => {
                if let Some(dialog) = &mut self.state.person_dialog {
                    dialog.choice = choice;
                }
                vec![]
            }
            SettingsAction::ChangeMember {
                place,
                user,
                change,
            } => self.change_member(place, user, change),
            SettingsAction::LinkDiscord => {
                if !self.can_link_discord() {
                    return vec![];
                }
                self.state.discord_mut().link = Some(DiscordLink::Starting);
                self.state.discord_mut().session_kept = false;
                vec![Effect::LinkDiscord]
            }
            SettingsAction::LinkDiscordToken(token) => {
                if !self.can_link_discord() {
                    return vec![];
                }
                if token.trim().is_empty() {
                    return vec![];
                }
                self.state.discord_mut().link = Some(DiscordLink::Checking);
                self.state.discord_mut().session_kept = false;
                vec![Effect::LinkDiscordToken(token)]
            }
            SettingsAction::OpenDiscordCaptcha => match &self.state.discord().link {
                Some(DiscordLink::Captcha(page)) => vec![Effect::OpenPage(page.clone())],
                _ => vec![],
            },
            SettingsAction::KeepDiscordLoginInFile(token) => {
                if self.state.discord().link != Some(DiscordLink::NoKeyring) {
                    return vec![];
                }
                let link = match token.filter(|token| !token.trim().is_empty()) {
                    Some(token) => {
                        self.state.discord_mut().link = Some(DiscordLink::Checking);
                        Effect::LinkDiscordToken(token)
                    }
                    None => {
                        self.state.discord_mut().link = Some(DiscordLink::Starting);
                        Effect::LinkDiscord
                    }
                };
                vec![Effect::KeepDiscordLoginInFile, link]
            }
            SettingsAction::OpenKeyringGuide => {
                vec![Effect::OpenPage(KEYRING_GUIDE.into())]
            }
            SettingsAction::CancelDiscordLink => match self.state.discord_mut().link.take() {
                Some(_) => vec![Effect::StopDiscordLink],
                None => vec![],
            },
            SettingsAction::UnlinkDiscord => {
                if self.state.discord().linked && self.state.primary().signed_in.is_some() {
                    // Only the active account, as logging out in Discord does.
                    vec![Effect::Backend(Command::Account(
                        if self.state.discord().active.is_empty() {
                            AccountCommand::Unlink
                        } else {
                            AccountCommand::RemoveAccount(self.state.discord().active.clone())
                        },
                    ))]
                } else {
                    vec![]
                }
            }
            SettingsAction::OpenManageAccounts => {
                if !self.state.discord().saved.is_empty() {
                    self.state.manage_accounts = Some(ManageAccounts::default());
                }
                vec![]
            }
            SettingsAction::CloseManageAccounts => {
                self.state.manage_accounts = None;
                match self.state.discord_mut().link.take() {
                    Some(_) => vec![Effect::StopDiscordLink],
                    None => vec![],
                }
            }
            SettingsAction::OpenAccountMenu(id) => {
                if let Some(dialog) = &mut self.state.manage_accounts {
                    let open = dialog.menu.as_deref() == Some(id.as_str());
                    dialog.menu = (!id.is_empty() && !open).then_some(id);
                }
                vec![]
            }
            SettingsAction::SwitchDiscordAccount(id) => {
                if let Some(dialog) = &mut self.state.manage_accounts {
                    dialog.menu = None;
                }
                if id == self.state.discord().active || !self.linked_account(&id) {
                    return vec![];
                }
                vec![Effect::Backend(Command::Account(
                    AccountCommand::SwitchAccount(id),
                ))]
            }
            SettingsAction::LogOutDiscordAccount(id) => {
                if let Some(dialog) = &mut self.state.manage_accounts {
                    dialog.menu = None;
                }
                if !self.linked_account(&id) {
                    return vec![];
                }
                vec![Effect::Backend(Command::Account(
                    AccountCommand::RemoveAccount(id),
                ))]
            }
            SettingsAction::OpenAddFriend => {
                if self.state.discord().user.is_some() {
                    self.state.add_friend = Some(AddFriend::default());
                }
                vec![]
            }
            SettingsAction::AddFriend(username) => self.add_friend(username),
            SettingsAction::CloseAddFriend => {
                self.state.add_friend = None;
                vec![]
            }
            SettingsAction::OpenStatusEditor => {
                if self.state.discord().user.is_some() {
                    self.state.status_editor = Some(StatusEditor::default());
                }
                vec![]
            }
            SettingsAction::SetCustomStatus {
                emoji,
                text,
                clear_after,
            } => self.set_custom_status(emoji, text, clear_after),
            SettingsAction::ClearCustomStatus => self.save_status(None),
            SettingsAction::CloseStatusEditor => {
                self.state.status_editor = None;
                vec![]
            }
        }
    }
}
