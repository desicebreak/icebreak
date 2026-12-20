//! What each `Action` does: the one `match` that calls into the areas.

use crate::application::*;
use crate::application::{prelude::*, state::prelude::*};

#[doc(hidden)]
pub trait DispatcherActions {
    fn dispatch_action(&mut self, action: Action) -> Vec<Effect>;
}

impl DispatcherActions for Application {
    fn dispatch_action(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::UseButton { item, custom_id } => self.use_button(item, custom_id),
            Action::OpenSelect { item, custom_id } => self.open_select(item, custom_id),
            Action::OpenModalSelect(index) => self.open_modal_select(index),
            Action::ToggleSelect(index) => self.toggle_select(index),
            Action::SearchSelect(query) => self.search_select(query),
            Action::SubmitSelect => self.submit_select(),
            Action::CloseSelect => self.close_select(),
            Action::SetModalField { index, value } => self.set_modal_field(index, value),
            Action::AddModalFiles { index, files } => self.add_modal_files(index, files),
            Action::RemoveModalFile { index, file } => self.remove_modal_file(index, file),
            Action::SubmitModal => self.submit_modal(),
            Action::SlashQuery(_)
            | Action::PickCommand(_)
            | Action::SetCommandOption { .. }
            | Action::RunAppCommand { .. }
            | Action::AskAppCommands
            | Action::FocusCommandOption(_)
            | Action::CloseCommand(_) => self.command_action(action),
            Action::DismissEphemeral(item) => self.dismiss_ephemeral(item),
            Action::CloseModal => {
                // A form being sent stays until Discord answers.
                if self
                    .state
                    .interaction_modal
                    .as_ref()
                    .is_none_or(|modal| modal.nonce.is_none())
                {
                    self.state.interaction_modal = None;
                }
                vec![]
            }
            // The preview has no backend to tell, and its messages are all
            // there.
            // The preview has no backend to tell what is on screen, and its
            // plugins still draw over the sample conversation: a decoration and
            // a code block's colours are asked for the rows in view there too.
            Action::VisibleMessages { room, items, .. } if self.state.preview => {
                #[cfg(feature = "plugins")]
                if self.state.selected.as_ref() == Some(&room) && self.visible_messages != items {
                    self.visible_messages.clone_from(&items);
                    self.plugins_decorate_visible(&room, &items);
                    self.plugins_colour_code_visible(&room, &items);
                }
                #[cfg(not(feature = "plugins"))]
                let _ = (room, items);
                vec![]
            }
            Action::VisibleMessages {
                room,
                items,
                at_end,
            } if self
                .state
                .aside
                .as_ref()
                .is_some_and(|aside| aside.room == room) =>
            {
                self.aside_latest_visible = if at_end { items.last().cloned() } else { None };
                let mut effects = self.mark_aside_read();
                if self.aside_visible != items {
                    self.aside_visible.clone_from(&items);
                    effects.push(Effect::Backend(Command::VisibleMessages {
                        room,
                        items,
                        at_end,
                    }));
                }
                effects
            }
            Action::VisibleMessages {
                room,
                items,
                at_end,
            } => {
                if self.state.selected.as_ref() != Some(&room) || self.visible_messages == items {
                    return vec![];
                }
                self.visible_messages.clone_from(&items);
                self.pictured_timeline = Arc::new(Vec::new());
                // A plugin that draws under messages is asked about the rows on
                // screen and no others, so a long channel costs what a screen
                // costs. The same pass asks a plugin that colours code blocks
                // about the fences in those rows.
                #[cfg(feature = "plugins")]
                self.plugins_decorate_visible(&room, &items);
                #[cfg(feature = "plugins")]
                self.plugins_colour_code_visible(&room, &items);
                vec![Effect::Backend(Command::VisibleMessages {
                    room,
                    items,
                    at_end,
                })]
            }
            Action::VisibleMembers { room, ids } => {
                if self.state.selected.as_ref() != Some(&room) {
                    return vec![];
                }
                // Only a list that changed asks anyone: scrolling a list that
                // nobody badges costs one compare.
                if self.visible_members == ids {
                    return vec![];
                }
                self.visible_members.clone_from(&ids);
                #[cfg(feature = "plugins")]
                self.plugins_decorate_members(&room, &ids);
                vec![]
            }
            Action::Navigate(navigation) => self.navigate(navigation),
            #[cfg(feature = "plugins")]
            Action::PluginInput(input) => self.plugin_input(input),
            Action::OpenDmScreen(screen) => self.open_dm_screen(screen),
            Action::OpenDiscover => self.open_discover(),
            Action::DiscoverCategory(category) => self.discover_category(category),
            Action::DiscoverQuery(query) => {
                if let Some(discover) = &mut self.state.discover {
                    discover.query = query;
                }
                vec![]
            }
            Action::DiscoverSearch => {
                if let Some(discover) = &mut self.state.discover {
                    discover.searched = discover.query.trim().to_owned();
                }
                self.discover_search(false)
            }
            Action::DiscoverMore => self.discover_search(true),
            Action::OpenDiscoveredServer(guild_id) => self.open_discovered_server(guild_id),
            Action::BrowseChannels => self.open_browse(),
            Action::BrowseFollow { room, follow } => self.browse_follow(room, follow),
            Action::LoadConnectedApps => self.load_connected_apps(),
            Action::SetLinkedAccount {
                kind,
                id,
                on_profile,
                show_activity,
            } => self.set_linked_account(kind, id, on_profile, show_activity),
            Action::RemoveLinkedAccount { kind, id } => self.remove_linked_account(kind, id),
            Action::LinkAccount(kind) => self.link_account(kind),
            Action::Deauthorize(id) => self.deauthorize(id),
            Action::OpenOnboarding {
                server,
                edit_prompts,
            } => self.open_onboarding(server, edit_prompts),
            Action::ToggleOnboardingOption { prompt, option } => {
                self.toggle_onboarding_option(prompt, option);
                vec![]
            }
            Action::OnboardingNext => self.onboarding_next(),
            Action::OnboardingBack => {
                self.onboarding_back();
                vec![]
            }
            Action::SubmitOnboarding => self.submit_onboarding(),
            Action::DismissOnboarding => {
                self.dismiss_onboarding();
                vec![]
            }
            Action::SetVerificationTerms { index, agreed } => {
                self.set_verification_terms(index, agreed);
                vec![]
            }
            Action::SetVerificationText { index, text } => {
                self.set_verification_text(index, text);
                vec![]
            }
            Action::SetVerificationChoice { index, choice } => {
                self.set_verification_choice(index, choice);
                vec![]
            }
            Action::MessagePerson(user) => self.message_person(user),
            Action::MessageFromProfile { user, text } => self.message_from_profile(user, text),
            Action::ShowProfilePanel(shown) => {
                self.state.profile_panel = shown;
                self.show_panel_profile()
            }
            Action::Open(id) => self.open(id, false),
            Action::OpenChat(id) => self.open(id, true),
            Action::ShowVoiceChat(chat) => self.show_voice_chat(chat),
            Action::GoToCall => self.go_to_call(),
            Action::OpenAside(id) => self.open_aside(id),
            Action::CloseAside => self.close_aside(),
            Action::ExpandAside => self.expand_aside(),
            Action::AsideEarlier => self.aside_earlier(),
            Action::SetAsideDraft(body) => match self.state.aside.as_ref() {
                Some(aside) => self.set_draft_in(aside.room.clone(), body),
                None => vec![],
            },
            Action::SendAside => self.send_aside(),
            Action::CancelAsideCompose => {
                if let Some(aside) = self.state.aside.as_ref().map(|aside| aside.room.clone()) {
                    self.finish_compose(&aside);
                }
                vec![]
            }
            Action::StageAside(paths) => {
                self.stage_aside(paths);
                vec![]
            }
            Action::UnstageAside(index) => match self.state.aside.as_ref() {
                Some(aside) => self.unstage_in(aside.room.clone(), index),
                None => vec![],
            },
            Action::ToggleAsideSpoiler(index) => match self.state.aside.as_ref() {
                Some(aside) => self.toggle_spoiler_in(aside.room.clone(), index),
                None => vec![],
            },
            Action::SelectRoom(id) => {
                // Before it changes, so a plugin hears the conversation that
                // opened rather than every room drawn again.
                #[cfg(feature = "plugins")]
                self.plugins_room_selected(&id);
                self.select_room(id)
            }
            Action::MarkRead(id) => self.mark_read(id),
            Action::EditLast => self.edit_last(),
            Action::OpenNewDm => self.open_new_dm(),
            Action::NewDmQuery(query) => {
                let Some(new_dm) = &mut self.state.new_dm else {
                    return vec![];
                };
                new_dm.query.clone_from(&query);
                new_dm.error = None;
                vec![Effect::Backend(Command::FindPeople { query })]
            }
            Action::StartDm(contact) => self.start_dm(contact),
            Action::CloseNewDm => {
                self.state.new_dm = None;
                vec![]
            }
            Action::MentionQuery(query) => self.mention_query(query),
            Action::SetDraft(body) => self.set_draft(body),
            Action::Send => self.send(),
            Action::Reply(item) => self.reply(item),
            Action::Edit(item) => self.begin_edit(item),
            Action::SetEditText(text) => self.set_edit_text(text),
            Action::SaveEdit => self.save_edit(),
            Action::CancelEdit => self.cancel_edit(),
            Action::CancelCompose => {
                if let Some(id) = self.state.selected.clone() {
                    self.finish_compose(&id);
                }
                vec![]
            }
            Action::React { item, key } => self.react(item, key),
            Action::RequestDelete(item) => self.request_delete(item),
            Action::DeleteNow(item) => self.delete_now(item),
            Action::Vote { item, answers } => self.vote(item, answers),
            Action::OpenPollDraft => self.open_poll_draft(),
            Action::EditPoll(edit) => self.edit_poll(edit),
            Action::PostPoll => self.post_poll(),
            Action::ClosePollDraft => {
                self.state.poll_draft = None;
                vec![]
            }
            Action::AskEndPoll(item) => self.ask_end_poll(item),
            Action::CancelEndPoll => {
                self.state.confirm_end_poll = None;
                vec![]
            }
            Action::EndPoll => self.end_poll(),
            Action::ShowVoters { item, answer } => self.show_voters(item, answer),
            Action::PinMessage(item) => self.pin_message(item),
            Action::SuppressEmbeds(item) => self.suppress_embeds(item),
            Action::MarkUnread(item) => self.mark_unread(item),
            Action::StartForward(item) => self.start_forward(item),
            Action::ChooseForward(target) => self.choose_forward(target),
            Action::SearchForward(query) => self.search_forward(query),
            Action::Forward(note) => self.forward(note),
            Action::CloseForward => {
                self.state.forwarding = None;
                vec![]
            }
            Action::ToggleSwitcher => self.toggle_switcher(),
            Action::SearchSwitcher(query) => {
                if let Some(switcher) = &mut self.state.switcher {
                    *switcher = query;
                }
                #[cfg(feature = "plugins")]
                self.plugins_rank_switcher();
                vec![]
            }
            Action::SwitchTo(id) => self.switch_to(id),
            Action::CloseSwitcher => {
                self.state.switcher = None;
                #[cfg(feature = "plugins")]
                {
                    self.state.plugin_switcher = None;
                }
                vec![]
            }
            Action::CancelDelete => {
                self.state.confirm_delete = None;
                vec![]
            }
            Action::ConfirmDelete => self.confirm_delete(),
            Action::Retry(item) if item.starts_with("c:") => self.retry_command(&item),
            Action::Retry(item) => {
                self.queue_action(item, |room, item| Command::Retry { room, item })
            }
            Action::CancelSend(item) if item.starts_with("c:") => {
                self.cancel_command(&item);
                vec![]
            }
            Action::CancelSend(item) => {
                self.queue_action(item, |room, item| Command::Cancel { room, item })
            }
            Action::Stage(paths) => {
                self.stage(paths);
                vec![]
            }
            Action::Unstage(index) => self.unstage(index),
            Action::ToggleSpoiler(index) => self.toggle_spoiler(index),
            Action::SaveAttachment { item, index, path } => self.save_attachment(item, index, path),
            Action::CopyAttachment { item, index } => self.copy_attachment(item, index),
            Action::ViewImage { item, index } => self.view_image(item, index),
            Action::PlayVideo {
                item,
                index,
                width,
                height,
            } => self.play_video(item, index, (width, height)),
            Action::Video(command) => {
                if command == chat::VideoCommand::Stop {
                    self.state.video = None;
                }
                vec![Effect::Backend(Command::Video(command))]
            }
            Action::ToggleVoiceMessage(item) => self.toggle_voice_message(item),
            Action::StartVoiceRecording => self.start_voice_recording(),
            Action::CancelVoiceRecording => self.cancel_voice_recording(),
            Action::SendVoiceRecording => self.send_voice_recording(),
            Action::MoveVoiceMessage(item, fraction) => self.move_voice_message(item, fraction),
            Action::CycleVoiceMessageSpeed => {
                let speed = &mut self.state.voice_tuning.speed;
                *speed = if *speed < 1.25 {
                    1.5
                } else if *speed < 1.75 {
                    2.0
                } else {
                    1.0
                };
                self.tune_voice_message()
            }
            Action::VoiceMessageVolume(volume) => {
                let tuning = &mut self.state.voice_tuning;
                let volume = volume.clamp(0.0, 1.0);
                tuning.muted = volume == 0.0;
                if volume > 0.0 {
                    tuning.volume = volume;
                }
                self.tune_voice_message()
            }
            Action::MuteVoiceMessages(muted) => {
                self.state.voice_tuning.muted = muted;
                self.tune_voice_message()
            }
            Action::StepImage(step) => self.step_image(step),
            Action::CloseImage => {
                self.state.viewer = None;
                vec![]
            }
            Action::DismissNotice => {
                self.state.notice = None;
                vec![]
            }
            Action::Jump(item) => self.jump(item, false),
            Action::JumpInRoom { room, item } => self.jump_in_room(room, item),
            Action::JumpToUnread => match self.state.first_unread.clone() {
                Some(item) => self.jump(item, true),
                None => vec![],
            },
            Action::Reading(reading) => {
                self.state.reading = reading;
                self.read_latest()
            }
            Action::Later => self.later(),
            Action::JumpToPresent => self.jump_to_present(),
            Action::LoadPictures(urls) => self.load_pictures(urls),
            Action::ReleasePictures(urls) => self.release_pictures(urls),
            Action::ReleasePreviews => {
                if self.state.discord_linked {
                    vec![Effect::Backend(Command::Discord(
                        DiscordCommand::ReleasePreviews,
                    ))]
                } else {
                    vec![]
                }
            }
            Action::LoadPicturesFirst(urls) | Action::WantedPictures(urls) => {
                self.load_pictures_first(urls)
            }
            Action::ReleaseAvatarPicture(url) if url.ends_with(chat::VIEW_AVATAR) => {
                self.release_pictures(vec![url])
            }
            Action::ReleaseAvatarPicture(_) => vec![],
            Action::UnloadEmojiPictures => self.unload_emoji_pictures(),
            Action::KeepEmojiPictures(keep) => self.keep_emoji_pictures(keep),
            Action::CacheEmojiPictures => self.cache_emoji_pictures(),
            Action::Earlier => self.earlier(),
            Action::Login {
                homeserver,
                username,
                password,
            } => self.login(homeserver, username, password),
            Action::Restore => {
                if self.state.busy || self.state.account.is_some() || self.state.preview {
                    vec![]
                } else {
                    self.start(chat::Start::Restore)
                }
            }
            Action::Recover(key) => self.recover(key),
            Action::RefreshTrust => {
                if self.state.busy || self.state.preview || self.state.account.is_none() {
                    return vec![];
                }
                self.state.busy = true;
                vec![Effect::Backend(Command::RefreshTrust)]
            }
            Action::RetrySync => {
                if self.state.busy || self.state.preview {
                    return vec![];
                }
                // Each account that is offline tries again.
                let mut effects = vec![];
                if self.state.discord_linked && !self.state.discord_online {
                    effects.push(Effect::Backend(Command::Discord(DiscordCommand::Reconnect)));
                }
                if self.state.account.is_some() {
                    effects.push(Effect::Backend(Command::RetrySync));
                }
                effects
            }
            Action::Logout => self.logout(),
            Action::Preview => self.start_preview(),
            Action::RequestJoinVoice(id) => self.request_join_voice(id),
            Action::StartVideoCall(id) => self.request_video_call(id),
            Action::NavigateBack => self.walk_history(true),
            Action::NavigateForward => self.walk_history(false),
            Action::LoadCallRegions => {
                if !self.state.discord_online
                    || self.state.call_regions.as_ref().is_some_and(Result::is_ok)
                {
                    return vec![];
                }
                self.state.call_regions = None;
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::CallRegions,
                ))]
            }
            Action::SetCallRegion { room, region } => {
                let eligible = self.state.discord_online
                    && self.state.voice.phase == voice::Phase::Connected
                    && self.state.voice.room.as_ref() == Some(&room)
                    && self.state.rooms.iter().any(|known| {
                        known.id == room
                            && known.direct
                            && known.call_region.as_deref() != Some(&region)
                    })
                    && self
                        .state
                        .call_regions
                        .as_ref()
                        .and_then(|known| known.as_ref().ok())
                        .is_some_and(|known| known.iter().any(|known| known.id == region));
                if !eligible {
                    return vec![];
                }
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::SetCallRegion { room, region },
                ))]
            }
            Action::AcceptCall(id) => self.accept_call(id),
            Action::DeclineCall(room) => vec![Effect::Backend(Command::Discord(
                DiscordCommand::DeclineCall { room },
            ))],
            // Discord takes no request to someone blocked.
            Action::Befriend(user) => match self.state.relation(&user) {
                Relation::Stranger | Relation::Incoming if !self.state.is_blocked(&user) => {
                    vec![Effect::Backend(Command::Discord(DiscordCommand::Friend {
                        user,
                        add: true,
                    }))]
                }
                _ => vec![],
            },
            Action::RemoveFriendRequest(user) => match self.state.relation(&user) {
                Relation::Incoming | Relation::Outgoing => {
                    vec![Effect::Backend(Command::Discord(DiscordCommand::Friend {
                        user,
                        add: false,
                    }))]
                }
                _ => vec![],
            },
            Action::Pin { room, pinned } => self.pin(room, pinned),
            Action::SetPinned(pinned) => {
                self.state.pinned = pinned;
                self.state.people_changed();
                vec![]
            }
            Action::CloseDm(room) => self.close_dm(room),
            Action::ShowPins(shown) => self.show_pins(shown),
            Action::Peek(room) => self.peek(room),
            Action::LoadUnreads(rooms) => self.load_unreads(rooms),
            Action::UndoMarkRead {
                room,
                last_read,
                mentions,
            } => self.undo_mark_read(room, &last_read, mentions),
            Action::ForgetUnreads => {
                self.state.unreads.clear();
                vec![]
            }
            Action::LoadRecentMentions(query) => self.load_recent_mentions(query),
            Action::HoverReaction(hovered) => self.hover_reaction(hovered),
            Action::OpenGifs => self.open_gifs(),
            Action::OpenStickers => self.open_stickers(),
            Action::CloseStickers => self.close_stickers(),
            Action::StickersShown(shown) => self.stickers_shown(shown),
            Action::SearchStickers(query) => self.search_stickers(query),
            Action::PickSticker(id) => self.pick_sticker(id),
            Action::FavoriteSticker(id) => self.favorite_sticker(id),
            Action::FavoriteEmoji(key) => self.favorite_emoji(key),
            Action::CloseGifs => self.close_gifs(),
            Action::SearchGifs(query) => self.search_gifs(query),
            Action::ShowGifs(view) => self.show_gifs(view),
            Action::SearchGifCategory(name) => self.search_gif_category(name),
            Action::GifsShown { shown, near_end } => self.gifs_shown(shown, near_end),
            Action::PickGif { url, insert } => self.pick_gif(url, insert),
            Action::FavoriteGif(url) => self.favorite_gif(url),
            Action::FavoriteMessageGif { item, index } => self.favorite_message_gif(item, index),
            Action::LoadFavoriteGifs => self.load_favorite_gifs(),
            Action::ShowReactions { item, key } => self.show_reactions(item, key),
            Action::CloseReactions => self.close_reactions(),
            Action::ShowReactors(key) => self.show_reactors(key),
            Action::MoreReactors => self.more_reactors(),
            Action::RemoveReactor(user) => self.remove_reactor(user),
            Action::ShowThreads(shown) => self.show_threads(shown),
            Action::SearchThreads(query) => self.search_threads(query),
            Action::MoreThreads => self.more_threads(),
            Action::SearchPosts(query) => self.search_posts(query),
            Action::ToggleForumTag(tag) => self.toggle_forum_tag(tag),
            Action::ClearForumTags => self.clear_forum_tags(),
            Action::SetForumSort(by_creation) => self.set_forum_sort(by_creation),
            Action::SetForumGallery(gallery) => {
                self.set_forum_gallery(gallery);
                vec![]
            }
            Action::MorePosts => self.more_posts(),
            Action::NewPost => {
                self.open_new_post();
                vec![]
            }
            Action::WriteNewPost { title, body } => {
                self.write_new_post(title, body);
                vec![]
            }
            Action::TogglePostTag(tag) => {
                self.toggle_post_tag(tag);
                vec![]
            }
            Action::CreatePost => self.create_post(),
            Action::CloseNewPost => {
                self.close_new_post(false);
                vec![]
            }
            Action::LeaveNewPost => {
                self.close_new_post(true);
                vec![]
            }
            Action::StayInNewPost => {
                if let Some(post) = &mut self.state.new_post {
                    post.leaving = false;
                }
                vec![]
            }
            Action::NewThread { message, from } => self.open_new_thread(message, from),
            Action::WriteNewThread { name, body } => {
                self.write_new_thread(name, body);
                vec![]
            }
            Action::SetThreadPrivate(private) => {
                self.set_thread_private(private);
                vec![]
            }
            Action::StageFirst(paths) => {
                self.stage_first(paths);
                vec![]
            }
            Action::UnstageFirst(index) => {
                self.unstage_first(index);
                vec![]
            }
            Action::ToggleFirstSpoiler(index) => {
                self.toggle_first_spoiler(index);
                vec![]
            }
            Action::CreateThread => self.create_thread(),
            Action::CloseNewThread => {
                self.close_new_thread(false);
                vec![]
            }
            Action::LeaveNewThread => {
                self.close_new_thread(true);
                vec![]
            }
            Action::StayInNewThread => {
                if let Some(form) = &mut self.state.new_thread {
                    form.leaving = false;
                }
                vec![]
            }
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
            Action::FileServer {
                server,
                target,
                before,
            } => {
                if self.state.preview || self.state.discord_user.is_none() || server == target {
                    return vec![];
                }
                let source_folder = crate::discord::parse_folder(&server);
                let Some(server) = source_folder.or_else(|| crate::discord::parse_server(&server))
                else {
                    return vec![];
                };
                let folder = crate::discord::parse_folder(&target);
                let Some(id) = folder.or_else(|| crate::discord::parse_server(&target)) else {
                    return vec![];
                };
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::FileServer {
                        server: server.to_owned(),
                        source_folder: source_folder.is_some(),
                        target: id.to_owned(),
                        folder: folder.is_some(),
                        before,
                    },
                ))]
            }
            Action::SetStatus(status) => {
                if self.state.preview
                    || self.state.discord_user.is_none()
                    || self.state.discord_presence == Some(status)
                {
                    return vec![];
                }
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::SetStatus(status),
                ))]
            }
            Action::ShowGame(shown) => {
                if self.state.preview
                    || self.state.discord_user.is_none()
                    || self.state.discord_show_game == shown
                {
                    return vec![];
                }
                // The switch moves at once; a refusal moves it back.
                self.state.discord_show_game = shown;
                vec![Effect::Backend(Command::Discord(DiscordCommand::ShowGame(
                    shown,
                )))]
            }
            Action::SoundboardVolume(slider) => {
                // Discord keeps the volume on its slider's curve.
                let volume = crate::volume::from_slider(slider.clamp(0.0, 100.0)) * 100.0;
                if self.state.preview
                    || self.state.discord_user.is_none()
                    || (self.state.soundboard_volume - volume).abs() < 0.01
                {
                    return vec![];
                }
                self.state.soundboard_volume = volume;
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::SoundboardVolume(volume),
                ))]
            }
            Action::LoadSoundCatalog => {
                if self.state.preview || self.state.discord_user.is_none() {
                    return vec![];
                }
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::SoundCatalog,
                ))]
            }
            Action::SetJoinSound { server, sound } => {
                if self.state.preview || self.state.discord_user.is_none() {
                    return vec![];
                }
                // The sound's own server, from the sounds Settings offered.
                let sound = match sound {
                    None => None,
                    Some(id) => {
                        let found = self
                            .state
                            .sound_catalog
                            .iter()
                            .flat_map(|groups| groups.iter())
                            .flat_map(|group| &group.sounds)
                            .find(|sound| sound.id == id);
                        let Some(found) = found else { return vec![] };
                        Some((id, found.guild.clone()))
                    }
                };
                // Shown at once; the settings Discord sends back confirm it.
                self.state.join_sounds.retain(|join| join.server != server);
                if let Some((id, guild)) = &sound {
                    self.state.join_sounds.push(JoinSound {
                        server: server.clone(),
                        sound: id.clone(),
                        guild: guild.clone(),
                    });
                }
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::SetJoinSound { server, sound },
                ))]
            }
            Action::FoldedCategories(folded) => {
                let folded: std::collections::BTreeSet<String> = folded.into_iter().collect();
                if folded != self.state.folded_categories {
                    self.state.folded_categories = folded;
                    // Plugins read the folds with the rooms, so the rooms
                    // are published again.
                    self.state.list_changes += 1;
                }
                vec![]
            }
            Action::OpenFolders(open) => {
                let open: std::collections::BTreeSet<String> = open.into_iter().collect();
                if open == self.state.open_folders {
                    return vec![];
                }
                let before = std::mem::replace(&mut self.state.open_folders, open);
                self.state.list_changes += 1;
                #[cfg(feature = "plugins")]
                self.plugins_folders_toggled(&before);
                #[cfg(not(feature = "plugins"))]
                let _ = before;
                vec![]
            }
            Action::ThemeColours(colours) => {
                self.state.theme_colours = colours;
                vec![]
            }
            Action::BesideFocus(beside) => {
                self.state.beside_focus = beside;
                vec![]
            }
            Action::PaneFolded { pane, open, pinned } => {
                #[cfg(feature = "plugins")]
                self.plugins_pane_fold(&pane, open, pinned);
                #[cfg(not(feature = "plugins"))]
                let _ = (pane, open, pinned);
                vec![]
            }
            Action::FixedPanes(panes) => {
                self.state.fixed_panes = panes;
                vec![]
            }
            Action::Inactive { since, show_idle } => {
                // Discord keeps it through reconnecting, so it goes even
                // before Discord connects. On the sign-in screen nothing
                // runs to hear it.
                let signed_out = self.state.account.is_none() && !self.state.busy;
                if self.state.preview || signed_out {
                    return vec![];
                }
                self.state.away_told = Some((since, show_idle));
                self.tell_discord_away(since, show_idle)
            }
            Action::ConfirmVoiceSwitch => self.confirm_voice_switch(),
            Action::CancelVoiceSwitch => {
                self.state.switch_voice = None;
                self.state.pending_watch = None;
                self.state.pending_camera = None;
                vec![]
            }
            Action::ShowVoicePerson { room, user } => self.show_voice_person(room, user),
            Action::DismissVoiceError => {
                self.state.voice.error = None;
                vec![]
            }
            Action::ReplyPing(ping) => {
                self.state.reply_ping = ping;
                vec![]
            }
            Action::ToggleReplyPing { aside } => {
                let room = if aside {
                    self.state.aside.as_ref().map(|aside| &aside.room)
                } else {
                    self.state.selected.as_ref()
                };
                if let Some(room) = room.cloned()
                    && let Some(Compose::Reply { ping, .. }) = self.state.compose.get_mut(&room)
                {
                    *ping = !*ping;
                }
                vec![]
            }
            Action::StripTracking(strip) => {
                self.state.strip_tracking = strip;
                vec![]
            }
            Action::HideNameplates(hide) => {
                self.state.hide_nameplates = hide;
                vec![]
            }
            Action::OpenProfileTab(tab) => self.open_profile_tab(tab),
            Action::OpenActivityButton(press) => self.open_activity_button(press),
            Action::LoadOwnProfile => self.load_own_profile(),
            Action::OpenWishlist => self.open_wishlist(),
            Action::ChooseServerTag(server) => {
                self.choose_server_tag(server);
                vec![]
            }
            Action::ChooseNameStyle {
                font,
                effect,
                colours,
            } => {
                self.choose_name_style(font, effect, &colours);
                vec![]
            }
            Action::SetCosmetics(cosmetics) => {
                self.state.cosmetics = cosmetics;
                vec![]
            }
            Action::WindowFocused(focused) => {
                #[cfg(feature = "plugins")]
                self.plugins_focus(focused);
                #[cfg(feature = "plugins")]
                let revisited = if focused {
                    self.plugins_catalog_revisit()
                } else {
                    Vec::new()
                };
                #[cfg(not(feature = "plugins"))]
                let revisited = Vec::new();
                let mut effects = self.window_focused(focused);
                effects.extend(revisited);
                effects
            }
            Action::MemberRowsInView { first, last } => self
                .state
                .selected
                .clone()
                .filter(|_| self.state.member_rows.is_some())
                .map(|room| {
                    Effect::Backend(Command::Discord(DiscordCommand::MemberRows {
                        room,
                        first,
                        last,
                    }))
                })
                .into_iter()
                .collect(),
            Action::ActivityCardsHidden(hidden) => self.set_activity_cards_hidden(hidden),
            Action::SkipCallPrompt(skip) => {
                self.state.skip_call_prompt = skip;
                vec![]
            }
            Action::HideBlocked(hide) => {
                if self.state.hide_blocked == hide {
                    return vec![];
                }
                self.state.hide_blocked = hide;
                let all = match self.with_blocked.take() {
                    Some((all, shown)) if Arc::ptr_eq(&shown, &self.state.messages) => all,
                    _ => self.state.messages.clone(),
                };
                self.state.messages = self.without_blocked(all);
                vec![]
            }
            Action::ShowHiddenChannels(shown) => {
                if self.state.show_hidden_channels == shown {
                    return vec![];
                }
                self.state.show_hidden_channels = shown;
                self.list_discord()
            }
            Action::SyncDiscordReads(sync) => {
                self.state.sync_discord_reads = sync;
                vec![]
            }
            Action::ShowProfile { user, large } => self.show_profile(user, large),
            Action::ShowDmProfile(id) => self.show_dm_profile(id),
            Action::PreviewServer(server) => self.preview_server(server),
            Action::OpenServerTag(server) => self.open_server_tag(server),
            Action::ShowFriendProfile { user, large } => self.show_friend_profile(user, large),
            Action::EnlargeProfile => {
                if let Some(view) = self.state.profile.as_mut().filter(|view| !view.large) {
                    Arc::make_mut(view).large = true;
                }
                vec![]
            }
            Action::CloseProfile => {
                self.state.profile = None;
                vec![]
            }
            Action::ShowRole(role) => self.show_role(role),
            Action::CloseRole => {
                self.state.role = None;
                vec![]
            }
            Action::AnswerRequest(accept) => self.answer_request(accept),
            Action::Voice(voice::Command::Join(id)) => self.dispatch(Action::RequestJoinVoice(id)),
            Action::Voice(voice::Command::Watch(user)) => self.watch(user, false),
            Action::Voice(voice::Command::Leave) => self.leave_voice(),
            Action::Voice(command) => self.voice_command(command),
            Action::WatchAlongside(user) => self.watch(user, true),
            Action::UnmuteOnJoin => self.voice_command_quietly(voice::Command::Mute(false)),
            Action::DeafenOnJoin { unmuted } => self.voice_command_quietly(if unmuted {
                voice::Command::DeafenUnmuted
            } else {
                voice::Command::Deafen(true)
            }),
            #[cfg(feature = "plugins")]
            Action::Plugin(action) => self.plugins_action(action),
            #[cfg(feature = "plugins")]
            Action::PluginsPage(request) => self.plugins_page_request(request),
        }
    }
}
