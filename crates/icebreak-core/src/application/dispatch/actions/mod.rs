//! What each `Action` does: the one `match` that calls into the areas.

mod messages;
mod overlays;
mod pickers;
mod places;
mod preferences;
mod session;
mod settings;

use crate::application::discord_account::traits::DiscordSaved as _;
use icebreak_app_conversation::traits::{ReportActions, SpeechActions};
use icebreak_app_state::state::prelude::*;
use {
    messages::ActionsMessages, overlays::ActionsOverlays, pickers::ActionsPickers,
    places::ActionsPlaces, preferences::ActionsPreferences, session::ActionsSession,
    settings::ActionsSettings,
};

#[doc(hidden)]
pub trait DispatcherActions {
    fn dispatch_action(&mut self, action: Action) -> Vec<Effect>;
}

impl DispatcherActions for Application {
    fn dispatch_action(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::Overlay(action) => self.actions_overlays(action),
            Action::MessagePerson(..)
            | Action::MessageFromProfile { .. }
            | Action::AnswerNotified { .. }
            | Action::ShowProfilePanel(..)
            | Action::Open(..)
            | Action::OpenChat(..)
            | Action::ShowVoiceChat(..)
            | Action::GoToCall
            | Action::OpenAside(..)
            | Action::CloseAside
            | Action::ExpandAside
            | Action::AsideEarlier
            | Action::SetAsideDraft(..)
            | Action::SendAside
            | Action::CancelAsideCompose
            | Action::StageAside(..)
            | Action::UnstageAside(..)
            | Action::ToggleAsideSpoiler(..)
            | Action::SelectRoom(..)
            | Action::MarkRead(..)
            | Action::EditLast
            | Action::OpenNewDm
            | Action::NewDmQuery(..)
            | Action::StartDm(..)
            | Action::CloseNewDm
            | Action::MentionQuery(..)
            | Action::SetDraft(..)
            | Action::Send
            | Action::Reply(..)
            | Action::Edit(..)
            | Action::SetEditText(..)
            | Action::SaveEdit
            | Action::CancelEdit
            | Action::CancelCompose
            | Action::React { .. }
            | Action::RequestDelete(..)
            | Action::DeleteNow(..)
            | Action::Vote { .. }
            | Action::OpenPollDraft
            | Action::EditPoll(..)
            | Action::PostPoll
            | Action::ClosePollDraft
            | Action::AskEndPoll(..)
            | Action::CancelEndPoll
            | Action::EndPoll
            | Action::ShowVoters { .. }
            | Action::PinMessage(..)
            | Action::SuppressEmbeds(..)
            | Action::MarkUnread(..)
            | Action::StartForward(..)
            | Action::ChooseForward(..)
            | Action::SearchForward(..)
            | Action::Forward(..)
            | Action::CloseForward
            | Action::ToggleSwitcher
            | Action::SearchSwitcher(..)
            | Action::SwitchTo(..)
            | Action::CloseSwitcher
            | Action::CancelDelete
            | Action::ConfirmDelete
            | Action::Retry(..)
            | Action::CancelSend(..)
            | Action::Stage(..)
            | Action::Unstage(..)
            | Action::ToggleSpoiler(..)
            | Action::EditStaged { .. }
            | Action::SaveAttachment { .. }
            | Action::CopyAttachment { .. }
            | Action::ViewImage { .. }
            | Action::PlayVideo { .. }
            | Action::Video(..)
            | Action::ToggleVoiceMessage(..)
            | Action::StartVoiceRecording
            | Action::CancelVoiceRecording
            | Action::SendVoiceRecording
            | Action::MoveVoiceMessage(..)
            | Action::CycleVoiceMessageSpeed
            | Action::VoiceMessageVolume(..)
            | Action::MuteVoiceMessages(..)
            | Action::StepImage(..)
            | Action::CloseImage
            | Action::DismissNotice
            | Action::Jump(..)
            | Action::JumpInRoom { .. }
            | Action::JumpToUnread
            | Action::Reading(..)
            | Action::Later
            | Action::JumpToPresent
            | Action::LoadPictures(..)
            | Action::ReleasePictures(..)
            | Action::ReleasePreviews
            | Action::TrimPictures(..)
            | Action::HoldPictures
            | Action::LoadPicturesFirst(..)
            | Action::WantedPictures(..)
            | Action::ReleaseAvatarPicture(..)
            | Action::UnloadEmojiPictures
            | Action::KeepEmojiPictures(..)
            | Action::CacheEmojiPictures
            | Action::Earlier => self.actions_messages(action),
            Action::AddAccount(..)
            | Action::SignInAnswer(..)
            | Action::CancelSignIn
            | Action::SwitchAccount(..)
            | Action::RemoveAccount(..)
            | Action::Restore
            | Action::Recover(..)
            | Action::RefreshTrust
            | Action::RetrySync
            | Action::Logout
            | Action::Preview
            | Action::RequestJoinVoice(..)
            | Action::StartVideoCall(..)
            | Action::NavigateBack
            | Action::NavigateForward
            | Action::LoadCallRegions
            | Action::SetCallRegion { .. }
            | Action::AcceptCall(..)
            | Action::DeclineCall(..)
            | Action::Befriend(..)
            | Action::RemoveFriendRequest(..)
            | Action::Pin { .. }
            | Action::SetPinned(..)
            | Action::CloseDm(..)
            | Action::ShowPins(..)
            | Action::Peek(..)
            | Action::Prefetch { .. }
            | Action::RoomsInView(..)
            | Action::ShowOpening
            | Action::LoadUnreads(..)
            | Action::UndoMarkRead { .. }
            | Action::ForgetUnreads
            | Action::LoadRecentMentions(..) => self.actions_session(action),
            Action::Saved(action) => self.saved_action(action),
            Action::Picker(action) => self.actions_pickers(action),
            Action::Place(action) => self.actions_places(action),
            Action::Settings(action) => self.actions_settings(action),
            Action::Report(action) => self.report_action(action),
            Action::Speech(action) => self.speech_action(action),
            Action::FileServer { .. }
            | Action::SetStatus(..)
            | Action::ShowGame(..)
            | Action::SoundboardVolume(..)
            | Action::LoadSoundCatalog
            | Action::SetJoinSound { .. }
            | Action::FoldedCategories(..)
            | Action::OpenFolders(..)
            | Action::ThemeColours(..)
            | Action::BesideFocus(..)
            | Action::PaneFolded { .. }
            | Action::FixedPanes(..)
            | Action::Inactive { .. }
            | Action::ConfirmVoiceSwitch
            | Action::CancelVoiceSwitch
            | Action::ShowVoicePerson { .. }
            | Action::DismissVoiceError
            | Action::DismissDiscordStopped
            | Action::ReplyPing(..)
            | Action::ToggleReplyPing { .. }
            | Action::StripTracking(..)
            | Action::HideNameplates(..)
            | Action::OpenProfileTab(..)
            | Action::OpenActivityButton(..)
            | Action::LoadOwnProfile
            | Action::OpenWishlist
            | Action::ChooseServerTag(..)
            | Action::ChooseNameStyle { .. }
            | Action::SetCosmetics(..)
            | Action::WindowFocused(..)
            | Action::MemberRowsInView { .. }
            | Action::ActivityCardsHidden(..)
            | Action::SkipCallPrompt(..)
            | Action::HideBlocked(..)
            | Action::ShowHiddenChannels(..)
            | Action::SyncDiscordReads(..)
            | Action::ShowProfile { .. }
            | Action::ShowDmProfile(..)
            | Action::PreviewServer(..)
            | Action::OpenServerTag(..)
            | Action::ShowFriendProfile { .. }
            | Action::EnlargeProfile
            | Action::CloseProfile
            | Action::ShowRole(..)
            | Action::CloseRole
            | Action::AnswerRequest { .. }
            | Action::Voice(..)
            | Action::WatchAlongside(..)
            | Action::UnmuteOnJoin
            | Action::DeafenOnJoin { .. } => self.actions_preferences(action),
            #[cfg(feature = "plugins")]
            Action::Plugin(..) => self.actions_preferences(action),
            #[cfg(feature = "plugins")]
            Action::PluginsPage(..) => self.actions_preferences(action),
        }
    }
}
