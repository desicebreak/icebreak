//! What each `Action` does: the one `match` that calls into the areas.

mod messages;
mod overlays;
mod pickers;
mod places;
mod preferences;
mod session;
mod settings;

use crate::application::state::prelude::*;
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
            Action::UseButton { .. }
            | Action::OpenSelect { .. }
            | Action::OpenModalSelect { .. }
            | Action::ToggleSelect { .. }
            | Action::SearchSelect { .. }
            | Action::SubmitSelect { .. }
            | Action::CloseSelect { .. }
            | Action::SetModalField { .. }
            | Action::AddModalFiles { .. }
            | Action::RemoveModalFile { .. }
            | Action::SubmitModal { .. }
            | Action::SlashQuery { .. }
            | Action::PickCommand { .. }
            | Action::SetCommandOption { .. }
            | Action::RunAppCommand { .. }
            | Action::AskAppCommands { .. }
            | Action::FocusCommandOption { .. }
            | Action::CloseCommand { .. }
            | Action::DismissEphemeral { .. }
            | Action::CloseModal { .. }
            | Action::VisibleMessages { .. }
            | Action::VisibleMembers { .. }
            | Action::Navigate { .. }
            | Action::OpenDmScreen { .. }
            | Action::OpenDiscover { .. }
            | Action::DiscoverCategory { .. }
            | Action::DiscoverQuery { .. }
            | Action::DiscoverSearch { .. }
            | Action::DiscoverMore { .. }
            | Action::OpenDiscoveredServer { .. }
            | Action::BrowseChannels { .. }
            | Action::BrowseFollow { .. }
            | Action::LoadConnectedApps { .. }
            | Action::SetLinkedAccount { .. }
            | Action::RemoveLinkedAccount { .. }
            | Action::LinkAccount { .. }
            | Action::Deauthorize { .. }
            | Action::OpenOnboarding { .. }
            | Action::ToggleOnboardingOption { .. }
            | Action::OnboardingNext { .. }
            | Action::OnboardingBack { .. }
            | Action::SubmitOnboarding { .. }
            | Action::DismissOnboarding { .. }
            | Action::SetVerificationTerms { .. }
            | Action::SetVerificationText { .. }
            | Action::SetVerificationChoice { .. } => self.actions_overlays(action),
            Action::MessagePerson { .. }
            | Action::MessageFromProfile { .. }
            | Action::ShowProfilePanel { .. }
            | Action::Open { .. }
            | Action::OpenChat { .. }
            | Action::ShowVoiceChat { .. }
            | Action::GoToCall { .. }
            | Action::OpenAside { .. }
            | Action::CloseAside { .. }
            | Action::ExpandAside { .. }
            | Action::AsideEarlier { .. }
            | Action::SetAsideDraft { .. }
            | Action::SendAside { .. }
            | Action::CancelAsideCompose { .. }
            | Action::StageAside { .. }
            | Action::UnstageAside { .. }
            | Action::ToggleAsideSpoiler { .. }
            | Action::SelectRoom { .. }
            | Action::MarkRead { .. }
            | Action::EditLast { .. }
            | Action::OpenNewDm { .. }
            | Action::NewDmQuery { .. }
            | Action::StartDm { .. }
            | Action::CloseNewDm { .. }
            | Action::MentionQuery { .. }
            | Action::SetDraft { .. }
            | Action::Send { .. }
            | Action::Reply { .. }
            | Action::Edit { .. }
            | Action::SetEditText { .. }
            | Action::SaveEdit { .. }
            | Action::CancelEdit { .. }
            | Action::CancelCompose { .. }
            | Action::React { .. }
            | Action::RequestDelete { .. }
            | Action::DeleteNow { .. }
            | Action::Vote { .. }
            | Action::OpenPollDraft { .. }
            | Action::EditPoll { .. }
            | Action::PostPoll { .. }
            | Action::ClosePollDraft { .. }
            | Action::AskEndPoll { .. }
            | Action::CancelEndPoll { .. }
            | Action::EndPoll { .. }
            | Action::ShowVoters { .. }
            | Action::PinMessage { .. }
            | Action::SuppressEmbeds { .. }
            | Action::MarkUnread { .. }
            | Action::StartForward { .. }
            | Action::ChooseForward { .. }
            | Action::SearchForward { .. }
            | Action::Forward { .. }
            | Action::CloseForward { .. }
            | Action::ToggleSwitcher { .. }
            | Action::SearchSwitcher { .. }
            | Action::SwitchTo { .. }
            | Action::CloseSwitcher { .. }
            | Action::CancelDelete { .. }
            | Action::ConfirmDelete { .. }
            | Action::Retry { .. }
            | Action::CancelSend { .. }
            | Action::Stage { .. }
            | Action::Unstage { .. }
            | Action::ToggleSpoiler { .. }
            | Action::SaveAttachment { .. }
            | Action::CopyAttachment { .. }
            | Action::ViewImage { .. }
            | Action::PlayVideo { .. }
            | Action::Video { .. }
            | Action::ToggleVoiceMessage { .. }
            | Action::StartVoiceRecording { .. }
            | Action::CancelVoiceRecording { .. }
            | Action::SendVoiceRecording { .. }
            | Action::MoveVoiceMessage { .. }
            | Action::CycleVoiceMessageSpeed { .. }
            | Action::VoiceMessageVolume { .. }
            | Action::MuteVoiceMessages { .. }
            | Action::StepImage { .. }
            | Action::CloseImage { .. }
            | Action::DismissNotice { .. }
            | Action::Jump { .. }
            | Action::JumpInRoom { .. }
            | Action::JumpToUnread { .. }
            | Action::Reading { .. }
            | Action::Later { .. }
            | Action::JumpToPresent { .. }
            | Action::LoadPictures { .. }
            | Action::ReleasePictures { .. }
            | Action::ReleasePreviews { .. }
            | Action::LoadPicturesFirst { .. }
            | Action::WantedPictures { .. }
            | Action::ReleaseAvatarPicture { .. }
            | Action::UnloadEmojiPictures { .. }
            | Action::KeepEmojiPictures { .. }
            | Action::CacheEmojiPictures { .. }
            | Action::Earlier { .. } => self.actions_messages(action),
            Action::Login { .. }
            | Action::Restore { .. }
            | Action::Recover { .. }
            | Action::RefreshTrust { .. }
            | Action::RetrySync { .. }
            | Action::Logout { .. }
            | Action::Preview { .. }
            | Action::RequestJoinVoice { .. }
            | Action::StartVideoCall { .. }
            | Action::NavigateBack { .. }
            | Action::NavigateForward { .. }
            | Action::LoadCallRegions { .. }
            | Action::SetCallRegion { .. }
            | Action::AcceptCall { .. }
            | Action::DeclineCall { .. }
            | Action::Befriend { .. }
            | Action::RemoveFriendRequest { .. }
            | Action::Pin { .. }
            | Action::SetPinned { .. }
            | Action::CloseDm { .. }
            | Action::ShowPins { .. }
            | Action::Peek { .. }
            | Action::LoadUnreads { .. }
            | Action::UndoMarkRead { .. }
            | Action::ForgetUnreads { .. }
            | Action::LoadRecentMentions { .. } => self.actions_session(action),
            Action::HoverReaction { .. }
            | Action::OpenGifs { .. }
            | Action::OpenStickers { .. }
            | Action::CloseStickers { .. }
            | Action::StickersShown { .. }
            | Action::SearchStickers { .. }
            | Action::PickSticker { .. }
            | Action::FavoriteSticker { .. }
            | Action::FavoriteEmoji { .. }
            | Action::CloseGifs { .. }
            | Action::SearchGifs { .. }
            | Action::ShowGifs { .. }
            | Action::SearchGifCategory { .. }
            | Action::GifsShown { .. }
            | Action::PickGif { .. }
            | Action::FavoriteGif { .. }
            | Action::FavoriteMessageGif { .. }
            | Action::LoadFavoriteGifs { .. }
            | Action::ShowReactions { .. }
            | Action::CloseReactions { .. }
            | Action::ShowReactors { .. }
            | Action::MoreReactors { .. }
            | Action::RemoveReactor { .. }
            | Action::ShowThreads { .. }
            | Action::SearchThreads { .. }
            | Action::MoreThreads { .. }
            | Action::SearchPosts { .. }
            | Action::ToggleForumTag { .. }
            | Action::ClearForumTags { .. }
            | Action::SetForumSort { .. }
            | Action::SetForumGallery { .. }
            | Action::MorePosts { .. }
            | Action::NewPost { .. }
            | Action::WriteNewPost { .. }
            | Action::TogglePostTag { .. }
            | Action::CreatePost { .. }
            | Action::CloseNewPost { .. }
            | Action::LeaveNewPost { .. }
            | Action::StayInNewPost { .. }
            | Action::NewThread { .. }
            | Action::WriteNewThread { .. }
            | Action::SetThreadPrivate { .. }
            | Action::StageFirst { .. }
            | Action::UnstageFirst { .. }
            | Action::ToggleFirstSpoiler { .. }
            | Action::CreateThread { .. }
            | Action::CloseNewThread { .. }
            | Action::LeaveNewThread { .. }
            | Action::StayInNewThread { .. } => self.actions_pickers(action),
            Action::Search { .. }
            | Action::SearchPage { .. }
            | Action::SearchSort { .. }
            | Action::ShowHiddenResults { .. }
            | Action::OpenAddPeople { .. }
            | Action::AddPeopleQuery { .. }
            | Action::ChoosePerson { .. }
            | Action::AddPeople { .. }
            | Action::CloseAddPeople { .. }
            | Action::OpenGroupEdit { .. }
            | Action::GroupEditName { .. }
            | Action::GroupEditIcon { .. }
            | Action::SaveGroupEdit { .. }
            | Action::CloseGroupEdit { .. }
            | Action::DiscardGroupEdit { .. }
            | Action::KeepEditingGroup { .. }
            | Action::MuteDm { .. }
            | Action::ChangeNotifications { .. }
            | Action::PinChannel { .. }
            | Action::FavoriteChannel { .. }
            | Action::MoveChannel { .. }
            | Action::AnswerMoveSync { .. }
            | Action::FollowChannel { .. }
            | Action::ShowAllChannels { .. }
            | Action::JoinThread { .. }
            | Action::OpenInvite { .. }
            | Action::MakeInvite { .. }
            | Action::CloseInvite { .. }
            | Action::InviteToServer { .. }
            | Action::OpenJoinServer { .. }
            | Action::OpenCreateServer { .. }
            | Action::CreateServerName { .. }
            | Action::CreateServerIcon { .. }
            | Action::CreateServer { .. }
            | Action::CloseCreateServer { .. }
            | Action::FindInvite { .. }
            | Action::EditInvite { .. }
            | Action::OpenInviteLink { .. }
            | Action::ResolveInlineInvite { .. }
            | Action::AcceptInlineInvite { .. }
            | Action::JoinServer { .. }
            | Action::OpenJoinCaptcha { .. }
            | Action::CloseJoin { .. }
            | Action::OpenEventLink { .. }
            | Action::ToggleEventInterest { .. }
            | Action::CloseEvent { .. }
            | Action::OpenGiftLink { .. }
            | Action::RedeemGift { .. }
            | Action::OpenGiftInBrowser { .. }
            | Action::CloseGift { .. }
            | Action::OpenOAuthLink { .. }
            | Action::ChooseOAuthGuild { .. }
            | Action::AuthorizeOAuth { .. }
            | Action::CloseOAuth { .. }
            | Action::NewChannel { .. }
            | Action::AskChannel { .. }
            | Action::OpenChannelSettings { .. }
            | Action::ChannelSettings { .. }
            | Action::SaveChannel { .. }
            | Action::SaveThreadTags { .. }
            | Action::CloseChannelDialog { .. }
            | Action::AskLeaveServer { .. }
            | Action::AskLeaveGroup { .. }
            | Action::ToggleSilentLeave { .. }
            | Action::Leave { .. }
            | Action::CloseLeave { .. }
            | Action::OpenServerPrivacy { .. }
            | Action::SetServerPrivacy { .. }
            | Action::CloseServerPrivacy { .. }
            | Action::EditProfile { .. }
            | Action::EditProfileInSettings { .. }
            | Action::EditServerProfile { .. }
            | Action::WriteProfile { .. }
            | Action::PickProfilePicture { .. }
            | Action::ResetProfilePicture { .. }
            | Action::UndoProfileEdits { .. }
            | Action::SaveProfile { .. }
            | Action::ChangeUsername { .. }
            | Action::ClearUsernameError { .. }
            | Action::UnlockNitro { .. }
            | Action::CloseProfileEditor { .. } => self.actions_places(action),
            Action::OpenServerSettings { .. }
            | Action::ServerSettingsSection { .. }
            | Action::WriteServerSetting { .. }
            | Action::ToggleServerSetting { .. }
            | Action::ChooseServerSetting { .. }
            | Action::PickServerPicture { .. }
            | Action::RemoveServerPicture { .. }
            | Action::UndoServerSettings { .. }
            | Action::SaveServerSettings { .. }
            | Action::Roles { .. }
            | Action::Emoji { .. }
            | Action::Stickers { .. }
            | Action::Soundboard { .. }
            | Action::ServerExtra { .. }
            | Action::Members { .. }
            | Action::Ownership { .. }
            | Action::Invites { .. }
            | Action::Bans { .. }
            | Action::AuditLog { .. }
            | Action::CloseServerSettings { .. }
            | Action::ChooseMfa { .. }
            | Action::WriteMfa { .. }
            | Action::ResendMfa { .. }
            | Action::ConfirmMfa { .. }
            | Action::CancelMfa { .. }
            | Action::ChangeRelationship { .. }
            | Action::AskPerson { .. }
            | Action::AnswerPerson { .. }
            | Action::RemoveFromGroup { .. }
            | Action::ClosePersonDialog { .. }
            | Action::MentionPerson { .. }
            | Action::CallPerson { .. }
            | Action::SaveNote { .. }
            | Action::AskMember { .. }
            | Action::ChoosePersonOption { .. }
            | Action::ChangeMember { .. }
            | Action::LinkDiscord { .. }
            | Action::LinkDiscordToken { .. }
            | Action::OpenDiscordCaptcha { .. }
            | Action::KeepDiscordLoginInFile { .. }
            | Action::OpenKeyringGuide { .. }
            | Action::CancelDiscordLink { .. }
            | Action::UnlinkDiscord { .. }
            | Action::OpenManageAccounts { .. }
            | Action::CloseManageAccounts { .. }
            | Action::OpenAccountMenu { .. }
            | Action::SwitchDiscordAccount { .. }
            | Action::LogOutDiscordAccount { .. }
            | Action::OpenAddFriend { .. }
            | Action::AddFriend { .. }
            | Action::CloseAddFriend { .. }
            | Action::OpenStatusEditor { .. }
            | Action::SetCustomStatus { .. }
            | Action::ClearCustomStatus { .. }
            | Action::CloseStatusEditor { .. } => self.actions_settings(action),
            Action::FileServer { .. }
            | Action::SetStatus { .. }
            | Action::ShowGame { .. }
            | Action::SoundboardVolume { .. }
            | Action::LoadSoundCatalog { .. }
            | Action::SetJoinSound { .. }
            | Action::FoldedCategories { .. }
            | Action::OpenFolders { .. }
            | Action::ThemeColours { .. }
            | Action::BesideFocus { .. }
            | Action::PaneFolded { .. }
            | Action::FixedPanes { .. }
            | Action::Inactive { .. }
            | Action::ConfirmVoiceSwitch { .. }
            | Action::CancelVoiceSwitch { .. }
            | Action::ShowVoicePerson { .. }
            | Action::DismissVoiceError { .. }
            | Action::ReplyPing { .. }
            | Action::ToggleReplyPing { .. }
            | Action::StripTracking { .. }
            | Action::HideNameplates { .. }
            | Action::OpenProfileTab { .. }
            | Action::OpenActivityButton { .. }
            | Action::LoadOwnProfile { .. }
            | Action::OpenWishlist { .. }
            | Action::ChooseServerTag { .. }
            | Action::ChooseNameStyle { .. }
            | Action::SetCosmetics { .. }
            | Action::WindowFocused { .. }
            | Action::MemberRowsInView { .. }
            | Action::ActivityCardsHidden { .. }
            | Action::SkipCallPrompt { .. }
            | Action::HideBlocked { .. }
            | Action::ShowHiddenChannels { .. }
            | Action::SyncDiscordReads { .. }
            | Action::ShowProfile { .. }
            | Action::ShowDmProfile { .. }
            | Action::PreviewServer { .. }
            | Action::OpenServerTag { .. }
            | Action::ShowFriendProfile { .. }
            | Action::EnlargeProfile { .. }
            | Action::CloseProfile { .. }
            | Action::ShowRole { .. }
            | Action::CloseRole { .. }
            | Action::AnswerRequest { .. }
            | Action::Voice { .. }
            | Action::WatchAlongside { .. }
            | Action::UnmuteOnJoin { .. }
            | Action::DeafenOnJoin { .. } => self.actions_preferences(action),
            #[cfg(feature = "plugins")]
            Action::PluginInput { .. } => self.actions_overlays(action),
            #[cfg(feature = "plugins")]
            Action::Plugin { .. } => self.actions_preferences(action),
            #[cfg(feature = "plugins")]
            Action::PluginsPage { .. } => self.actions_preferences(action),
        }
    }
}
