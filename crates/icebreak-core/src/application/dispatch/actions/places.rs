//! The `Action`s for search, group chats, channels, invites, servers, links, leaving and the profile editor: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for search, group chats, channels, invites, servers, links, leaving and the profile editor. It takes this group's [`PlaceAction`]s.
pub(super) trait ActionsPlaces {
    fn actions_places(&mut self, action: PlaceAction) -> Vec<Effect>;
}

impl ActionsPlaces for Application {
    fn actions_places(&mut self, action: PlaceAction) -> Vec<Effect> {
        match action {
            PlaceAction::Search(query) => self.search(query),
            PlaceAction::SearchPage(page) => self.search_page(page),
            PlaceAction::SearchSort(sort) => self.search_sort(sort),
            PlaceAction::ShowHiddenResults(shown) => {
                if let Some(search) = &mut self.state.search {
                    search.show_hidden = shown;
                }
                vec![]
            }
            PlaceAction::OpenAddPeople => self.open_add_people(),
            PlaceAction::AddPeopleQuery(query) => {
                if let Some(picker) = &mut self.state.add_people {
                    picker.query = query;
                }
                vec![]
            }
            PlaceAction::ChoosePerson(user) => self.choose_person(user),
            PlaceAction::AddPeople => self.add_people(),
            PlaceAction::CloseAddPeople => {
                self.state.add_people = None;
                vec![]
            }
            PlaceAction::OpenGroupEdit(room) => self.open_group_edit(room),
            PlaceAction::GroupEditName(name) => {
                if let Some(edit) = &mut self.state.group_edit
                    && !edit.saving
                {
                    edit.name = name.chars().take(GROUP_NAME_LIMIT).collect();
                    edit.error = None;
                }
                vec![]
            }
            PlaceAction::GroupEditIcon(icon) => self.group_edit_icon(icon),
            PlaceAction::SaveGroupEdit => self.save_group_edit(),
            PlaceAction::CloseGroupEdit => {
                // A save under way isn't lost, so it closes; changes not
                // saved ask first.
                match &mut self.state.group_edit {
                    Some(edit) if !edit.saving && edit.changed() => edit.discarding = true,
                    _ => self.state.group_edit = None,
                }
                vec![]
            }
            PlaceAction::DiscardGroupEdit => {
                self.state.group_edit = None;
                vec![]
            }
            PlaceAction::KeepEditingGroup => {
                if let Some(edit) = &mut self.state.group_edit {
                    edit.discarding = false;
                }
                vec![]
            }
            PlaceAction::MuteDm { room, muting } => self.mute_dm(room, muting),
            PlaceAction::ChangeNotifications { place, change } => {
                self.change_notifications(place, change)
            }
            PlaceAction::PinChannel { room, pinned } => self.pin_channel(room, pinned),
            PlaceAction::FavoriteChannel { room, favorite } => {
                self.favorite_channel(room, favorite)
            }
            PlaceAction::MoveChannel { room, landing } => self.move_channel(room, landing),
            PlaceAction::AnswerMoveSync(sync) => self.answer_move_sync(sync),
            PlaceAction::FollowChannel { room, follow } => self.follow_channel(room, follow),
            PlaceAction::ShowAllChannels { server, show } => self.show_all_channels(server, show),
            PlaceAction::JoinThread {
                room,
                join,
                location,
            } => self.join_thread(room, join, location),
            PlaceAction::OpenInvite(place) => self.open_invite(place),
            PlaceAction::MakeInvite { max_age, max_uses } => self.make_invite(max_age, max_uses),
            PlaceAction::CloseInvite => {
                self.state.invite = None;
                vec![]
            }
            PlaceAction::InviteFriend(user) => self.invite_friend(user),
            PlaceAction::InviteToServer { user, server } => self.invite_to_server(user, server),
            PlaceAction::OpenJoinServer => self.open_join(),
            PlaceAction::OpenCreateServer => self.open_create_server(),
            PlaceAction::CreateServerName(name) => self.create_server_name(name),
            PlaceAction::CreateServerIcon(path) => self.create_server_icon(path),
            PlaceAction::CreateServer => self.create_server(),
            PlaceAction::CloseCreateServer => {
                self.state.create_server = None;
                vec![]
            }
            PlaceAction::FindInvite(typed) => self.find_invite(typed),
            PlaceAction::EditInvite(typed) => self.edit_invite(&typed),
            PlaceAction::OpenInviteLink(code) => self.open_invite_link(code),
            PlaceAction::ResolveInlineInvite(code) => self.resolve_inline_invite(code),
            PlaceAction::AcceptInlineInvite(code) => self.accept_inline_invite(code),
            PlaceAction::JoinServer => self.join_server(),
            PlaceAction::OpenJoinCaptcha => self.open_join_captcha(),
            PlaceAction::CloseJoin => {
                self.state.join = None;
                vec![]
            }
            PlaceAction::OpenEventLink { guild, event } => self.open_event_link(guild, event),
            PlaceAction::ToggleEventInterest => self.toggle_event_interest(),
            PlaceAction::CloseEvent => {
                self.state.scheduled_event = None;
                vec![]
            }
            PlaceAction::OpenGiftLink(code) => self.open_gift_link(code),
            PlaceAction::RedeemGift => self.redeem_gift(),
            PlaceAction::OpenGiftInBrowser => self.open_gift_in_browser(),
            PlaceAction::CloseGift => {
                self.state.gift = None;
                vec![]
            }
            PlaceAction::OpenOAuthLink(query) => self.open_oauth_link(query),
            PlaceAction::ChooseOAuthGuild(guild) => self.choose_oauth_guild(guild),
            PlaceAction::AuthorizeOAuth => self.authorize_oauth(),
            PlaceAction::CloseOAuth => {
                self.state.oauth = None;
                vec![]
            }
            PlaceAction::NewChannel { place, kind } => self.new_channel(place, kind),
            PlaceAction::AskChannel(ask) => self.ask_channel(ask),
            PlaceAction::OpenChannelSettings(room) => self.open_channel_settings(room),
            PlaceAction::ChannelSettings(input) => self.channel_input(input),
            PlaceAction::SaveChannel { kind, settings } => self.save_channel(kind, settings),
            PlaceAction::SaveThreadTags(tags) => self.save_thread_edit(String::new(), tags),
            PlaceAction::CloseChannelDialog => {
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
            PlaceAction::AskLeaveServer(server) => self.ask_leave(server),
            PlaceAction::AskLeaveGroup(room) => self.ask_leave_group(room),
            PlaceAction::ToggleSilentLeave => {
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
            PlaceAction::Leave => self.leave(),
            PlaceAction::CloseLeave => {
                self.state.leave = None;
                vec![]
            }
            PlaceAction::OpenServerPrivacy(server) => self.open_server_privacy(server),
            PlaceAction::SetServerPrivacy(privacy) => self.set_server_privacy(privacy),
            PlaceAction::CloseServerPrivacy => {
                self.state.server_privacy = None;
                vec![]
            }
            PlaceAction::OpenNewEvent(server) => self.open_new_event(server),
            PlaceAction::CreateEvent(event) => self.create_event(*event),
            PlaceAction::CloseNewEvent => {
                self.state.new_event = None;
                vec![]
            }
            PlaceAction::OpenFolderSettings(folder) => self.open_folder_settings(folder),
            PlaceAction::SaveFolder { name, color } => self.save_folder(&name, color),
            PlaceAction::CloseFolderSettings => {
                self.state.folder_dialog = None;
                vec![]
            }
            PlaceAction::EditProfile => self.edit_profile(false),
            PlaceAction::EditProfileInSettings => self.edit_profile(true),
            PlaceAction::EditServerProfile(place) => self.edit_server_profile(place),
            PlaceAction::WriteProfile { field, text } => {
                self.write_profile(field, text);
                vec![]
            }
            PlaceAction::PickProfilePicture { kind, path } => self.pick_profile_picture(kind, path),
            PlaceAction::ResetProfilePicture(kind) => {
                self.reset_profile_picture(kind);
                vec![]
            }
            PlaceAction::UndoProfileEdits => {
                self.undo_profile_edits();
                vec![]
            }
            PlaceAction::SaveProfile => self.save_profile(),
            PlaceAction::ChangeUsername { username, password } => {
                self.change_username(username, password)
            }
            PlaceAction::ClearUsernameError => {
                self.state.username_error = None;
                vec![]
            }
            PlaceAction::CloseProfileEditor => {
                self.state.profile_editor_changed();
                self.state.profile_editor = None;
                vec![]
            }
        }
    }
}
