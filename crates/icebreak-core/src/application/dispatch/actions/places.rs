//! The `Action`s for search, group chats, channels, invites, servers, links, leaving and the profile editor: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for search, group chats, channels, invites, servers, links, leaving and the profile editor. It sends this only the [`Action`]s of this group.
pub(super) trait ActionsPlaces {
    fn actions_places(&mut self, action: Action) -> Vec<Effect>;
}

impl ActionsPlaces for Application {
    fn actions_places(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::Search(query) => self.search(query),
            Action::SearchPage(page) => self.search_page(page),
            Action::SearchSort(sort) => self.search_sort(sort),
            Action::ShowHiddenResults(shown) => {
                if let Some(search) = &mut self.state.search {
                    search.show_hidden = shown;
                }
                vec![]
            }
            Action::OpenAddPeople => self.open_add_people(),
            Action::AddPeopleQuery(query) => {
                if let Some(picker) = &mut self.state.add_people {
                    picker.query = query;
                }
                vec![]
            }
            Action::ChoosePerson(user) => self.choose_person(user),
            Action::AddPeople => self.add_people(),
            Action::CloseAddPeople => {
                self.state.add_people = None;
                vec![]
            }
            Action::OpenGroupEdit(room) => self.open_group_edit(room),
            Action::GroupEditName(name) => {
                if let Some(edit) = &mut self.state.group_edit
                    && !edit.saving
                {
                    edit.name = name.chars().take(GROUP_NAME_LIMIT).collect();
                    edit.error = None;
                }
                vec![]
            }
            Action::GroupEditIcon(icon) => self.group_edit_icon(icon),
            Action::SaveGroupEdit => self.save_group_edit(),
            Action::CloseGroupEdit => {
                // A save under way isn't lost, so it closes; changes not
                // saved ask first.
                match &mut self.state.group_edit {
                    Some(edit) if !edit.saving && edit.changed() => edit.discarding = true,
                    _ => self.state.group_edit = None,
                }
                vec![]
            }
            Action::DiscardGroupEdit => {
                self.state.group_edit = None;
                vec![]
            }
            Action::KeepEditingGroup => {
                if let Some(edit) = &mut self.state.group_edit {
                    edit.discarding = false;
                }
                vec![]
            }
            Action::MuteDm { room, muting } => self.mute_dm(room, muting),
            Action::ChangeNotifications { place, change } => {
                self.change_notifications(place, change)
            }
            Action::PinChannel { room, pinned } => self.pin_channel(room, pinned),
            Action::FavoriteChannel { room, favorite } => self.favorite_channel(room, favorite),
            Action::MoveChannel { room, landing } => self.move_channel(room, landing),
            Action::AnswerMoveSync(sync) => self.answer_move_sync(sync),
            Action::FollowChannel { room, follow } => self.follow_channel(room, follow),
            Action::ShowAllChannels { server, show } => self.show_all_channels(server, show),
            Action::JoinThread {
                room,
                join,
                location,
            } => self.join_thread(room, join, location),
            Action::OpenInvite(place) => self.open_invite(place),
            Action::MakeInvite { max_age, max_uses } => self.make_invite(max_age, max_uses),
            Action::CloseInvite => {
                self.state.invite = None;
                vec![]
            }
            Action::InviteToServer { user, server } => self.invite_to_server(user, server),
            Action::OpenJoinServer => self.open_join(),
            Action::OpenCreateServer => self.open_create_server(),
            Action::CreateServerName(name) => self.create_server_name(name),
            Action::CreateServerIcon(path) => self.create_server_icon(path),
            Action::CreateServer => self.create_server(),
            Action::CloseCreateServer => {
                self.state.create_server = None;
                vec![]
            }
            Action::FindInvite(typed) => self.find_invite(typed),
            Action::EditInvite(typed) => self.edit_invite(&typed),
            Action::OpenInviteLink(code) => self.open_invite_link(code),
            Action::ResolveInlineInvite(code) => self.resolve_inline_invite(code),
            Action::AcceptInlineInvite(code) => self.accept_inline_invite(code),
            Action::JoinServer => self.join_server(),
            Action::OpenJoinCaptcha => self.open_join_captcha(),
            Action::CloseJoin => {
                self.state.join = None;
                vec![]
            }
            Action::OpenEventLink { guild, event } => self.open_event_link(guild, event),
            Action::ToggleEventInterest => self.toggle_event_interest(),
            Action::CloseEvent => {
                self.state.scheduled_event = None;
                vec![]
            }
            Action::OpenGiftLink(code) => self.open_gift_link(code),
            Action::RedeemGift => self.redeem_gift(),
            Action::OpenGiftInBrowser => self.open_gift_in_browser(),
            Action::CloseGift => {
                self.state.gift = None;
                vec![]
            }
            Action::OpenOAuthLink(query) => self.open_oauth_link(query),
            Action::ChooseOAuthGuild(guild) => self.choose_oauth_guild(guild),
            Action::AuthorizeOAuth => self.authorize_oauth(),
            Action::CloseOAuth => {
                self.state.oauth = None;
                vec![]
            }
            Action::NewChannel { place, kind } => self.new_channel(place, kind),
            Action::AskChannel(ask) => self.ask_channel(ask),
            Action::OpenChannelSettings(room) => self.open_channel_settings(room),
            Action::ChannelSettings(input) => self.channel_input(input),
            Action::SaveChannel { kind, settings } => self.save_channel(kind, settings),
            Action::SaveThreadTags(tags) => self.save_thread_edit(String::new(), tags),
            Action::CloseChannelDialog => {
                if self.state.channel_dialog.as_ref().is_none_or(|dialog| {
                    !dialog.saving
                        || !matches!(
                            dialog.ask,
                            ChannelAsk::EditThread(_)
                                | ChannelAsk::EditThreadTags(_)
                                | ChannelAsk::ArchiveThread { .. }
                        )
                }) {
                    self.state.channel_dialog = None;
                }
                vec![]
            }
            Action::AskLeaveServer(server) => self.ask_leave(server),
            Action::AskLeaveGroup(room) => self.ask_leave_group(room),
            Action::ToggleSilentLeave => {
                if let Some(dialog) = self
                    .state
                    .leave
                    .as_mut()
                    .filter(|dialog| dialog.group && !dialog.leaving)
                {
                    dialog.silent = !dialog.silent;
                }
                vec![]
            }
            Action::Leave => self.leave(),
            Action::CloseLeave => {
                self.state.leave = None;
                vec![]
            }
            Action::OpenServerPrivacy(server) => self.open_server_privacy(server),
            Action::SetServerPrivacy(privacy) => self.set_server_privacy(privacy),
            Action::CloseServerPrivacy => {
                self.state.server_privacy = None;
                vec![]
            }
            Action::EditProfile => self.edit_profile(false),
            Action::EditProfileInSettings => self.edit_profile(true),
            Action::EditServerProfile(place) => self.edit_server_profile(place),
            Action::WriteProfile { field, text } => {
                self.write_profile(field, text);
                vec![]
            }
            Action::PickProfilePicture { kind, path } => self.pick_profile_picture(kind, path),
            Action::ResetProfilePicture(kind) => {
                self.reset_profile_picture(kind);
                vec![]
            }
            Action::UndoProfileEdits => {
                self.undo_profile_edits();
                vec![]
            }
            Action::SaveProfile => self.save_profile(),
            Action::ChangeUsername { username, password } => {
                self.change_username(username, password)
            }
            Action::ClearUsernameError => {
                self.state.username_error = None;
                vec![]
            }
            Action::UnlockNitro => self.unlock_nitro(),
            Action::CloseProfileEditor => {
                self.state.profile_editor_changed();
                self.state.profile_editor = None;
                vec![]
            }
            _ => unreachable!("the `match` in `mod.rs` sends only this group's actions here"),
        }
    }
}
