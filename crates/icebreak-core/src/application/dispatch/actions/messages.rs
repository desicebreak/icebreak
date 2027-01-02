//! The arms of the `Action` match for messages: the aside, composing, polls, forwarding, attachments, voice messages, images and pictures.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_expressions::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::state::prelude::*;
use icebreak_model::chat::{VIEW_AVATAR, VideoCommand};

/// The arms of the `match` in `mod.rs` for messages: the aside, composing, polls, forwarding, attachments, voice messages, images and pictures. It sends this only the [`Action`]s of this group.
pub(super) trait ActionsMessages {
    fn actions_messages(&mut self, action: Action) -> Vec<Effect>;
}

impl ActionsMessages for Application {
    fn actions_messages(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::MessagePerson(user) => self.message_person(user),
            Action::MessageFromProfile { user, text } => self.message_from_profile(user, text),
            Action::AnswerNotified { room, text } => self.answer(room, text),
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
                vec![Effect::Backend(Command::People(
                    PeopleCommand::FindPeople { query },
                ))]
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
            Action::Retry(item) => self.queue_action(item, |room, item| {
                Command::Room(RoomCommand::Retry { room, item })
            }),
            Action::CancelSend(item) if item.starts_with("c:") => {
                self.cancel_command(&item);
                vec![]
            }
            Action::CancelSend(item) => self.queue_action(item, |room, item| {
                Command::Room(RoomCommand::Cancel { room, item })
            }),
            Action::Stage(paths) => {
                self.stage(paths);
                vec![]
            }
            Action::Unstage(index) => self.unstage(index),
            Action::ToggleSpoiler(index) => self.toggle_spoiler(index),
            Action::EditStaged {
                within,
                index,
                edit,
            } => self.edit_staged(within, index, edit),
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
                if command == VideoCommand::Stop {
                    self.state.video = None;
                }
                vec![Effect::Backend(Command::Media(MediaCommand::Video(
                    command,
                )))]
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
                self.state.dismiss_notice();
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
            Action::TrimPictures(held) => {
                self.release_unshown_pictures(held);
                Vec::new()
            }
            Action::HoldPictures => {
                let mut effects = self.hold_favorite_gifs();
                if self.warm_let_go {
                    self.warm_again();
                    effects.extend(self.cache_emoji_pictures());
                    effects.extend(self.prefetch_stickers());
                }
                effects
            }
            Action::ReleasePreviews => {
                if self.state.discord().linked {
                    vec![Effect::Backend(Command::Media(
                        MediaCommand::ReleasePreviews,
                    ))]
                } else {
                    vec![]
                }
            }
            Action::LoadPicturesFirst(urls) | Action::WantedPictures(urls) => {
                self.load_pictures_first(urls)
            }
            Action::ReleaseAvatarPicture(url) if url.ends_with(VIEW_AVATAR) => {
                self.release_pictures(vec![url])
            }
            Action::ReleaseAvatarPicture(_) => vec![],
            Action::UnloadEmojiPictures => self.unload_emoji_pictures(),
            Action::KeepEmojiPictures(keep) => self.keep_emoji_pictures(keep),
            Action::CacheEmojiPictures => {
                self.warm_again();
                self.cache_emoji_pictures()
            }
            Action::Earlier => self.earlier(),
            _ => unreachable!("the `match` in `mod.rs` sends only this group's actions here"),
        }
    }
}
