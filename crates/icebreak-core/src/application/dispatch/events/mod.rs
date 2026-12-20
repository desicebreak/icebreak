//! What each `Event` from the backend does: the one `match` that calls into the areas.

mod account;
mod lookups;
mod messages;
mod servers;
mod session;

use crate::application::state::prelude::*;
use {
    account::EventsAccount, lookups::EventsLookups, messages::EventsMessages,
    servers::EventsServers, session::EventsSession,
};

#[doc(hidden)]
pub trait ApplierActions {
    /// `messages` as the timeline shows them: without those from people
    /// this account blocked when they're hidden. The whole timeline is kept
    /// aside then, sharing its messages, to show them again.
    fn without_blocked(&mut self, messages: TimelineArc) -> TimelineArc;
    fn apply_event(&mut self, event: Event) -> Vec<Effect>;
}

impl ApplierActions for Application {
    fn without_blocked(&mut self, messages: TimelineArc) -> TimelineArc {
        if !self.state.hide_blocked || !messages.iter().any(|message| message.blocked) {
            self.with_blocked = None;
            return messages;
        }
        let shown: TimelineArc = Arc::new(
            messages
                .iter()
                .filter(|message| !message.blocked)
                .cloned()
                .collect(),
        );
        self.with_blocked = Some((messages, shown.clone()));
        shown
    }

    fn apply_event(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::InteractionModal { .. }
            | Event::InteractionFailed { .. }
            | Event::InteractionSucceeded { .. }
            | Event::InteractionSettled { .. }
            | Event::InteractionCreated { .. }
            | Event::CommandIndex { .. }
            | Event::CommandIndexChanged { .. }
            | Event::AutocompleteChoices { .. }
            | Event::Voice { .. }
            | Event::Connected { .. }
            | Event::Rooms { .. }
            | Event::Image { .. }
            | Event::Picture { .. }
            | Event::Video { .. }
            | Event::VoiceMessage { .. }
            | Event::Notify { .. }
            | Event::Typing { .. }
            | Event::Timeline { .. }
            | Event::RoomError { .. } => self.events_session(event),
            Event::Profile { .. }
            | Event::ActivityFeed { .. }
            | Event::ActivityFeedDue { .. }
            | Event::ActivityPeople { .. }
            | Event::KeptProfile { .. }
            | Event::Wishlist { .. }
            | Event::ProfileBoard { .. }
            | Event::ProfileRecent { .. }
            | Event::ActivityLinks { .. }
            | Event::BadgeLevels { .. }
            | Event::ProfileFrame { .. }
            | Event::ProfilePresence { .. }
            | Event::ProfileEffect { .. }
            | Event::Members { .. }
            | Event::MemberRows { .. }
            | Event::People { .. }
            | Event::DmStarted { .. }
            | Event::ThreadOpened { .. }
            | Event::Pins { .. }
            | Event::Peeked { .. }
            | Event::Unreads { .. }
            | Event::RecentMentions { .. }
            | Event::GifCategories { .. }
            | Event::Gifs { .. }
            | Event::GifSuggestions { .. }
            | Event::FavoriteGifs { .. }
            | Event::KeptFavoriteGifs { .. }
            | Event::PlacesUsed { .. }
            | Event::DiscordEmojis { .. }
            | Event::GifPicture { .. }
            | Event::StickerPacks { .. }
            | Event::KeptStickerPacks { .. }
            | Event::StickerPicture { .. }
            | Event::StickerSent { .. }
            | Event::Reactors { .. }
            | Event::Threads { .. }
            | Event::Posts { .. }
            | Event::ThreadStarted { .. }
            | Event::ForumPosted { .. }
            | Event::Found { .. }
            | Event::Topic { .. } => self.events_lookups(event),
            Event::GroupChanged { .. }
            | Event::GroupIconRead { .. }
            | Event::GroupEdited { .. }
            | Event::DiscoverLoaded { .. }
            | Event::ServerCreateIconRead { .. }
            | Event::ServerCreated { .. }
            | Event::VoiceRecordingProgress { .. }
            | Event::VoiceRecordingEnded { .. }
            | Event::InviteMade { .. }
            | Event::InviteSent { .. }
            | Event::InviteResolved { .. }
            | Event::JoinCaptcha { .. }
            | Event::Captcha { .. }
            | Event::ServerJoined { .. }
            | Event::ConnectedAppsLoaded { .. }
            | Event::LinkedAccountChanged { .. }
            | Event::LinkAccountAt { .. }
            | Event::Deauthorized { .. }
            | Event::OnboardingLoaded { .. }
            | Event::OnboardingSubmitted { .. }
            | Event::OAuthResolved { .. }
            | Event::OAuthAuthorized { .. }
            | Event::EventResolved { .. }
            | Event::EventInterestSet { .. }
            | Event::GiftResolved { .. }
            | Event::GiftRedeemed { .. }
            | Event::CallRegions { .. }
            | Event::ChannelLoaded { .. }
            | Event::ChannelSaved { .. }
            | Event::OverwritesChanged { .. }
            | Event::OverwriteNames { .. }
            | Event::Left { .. }
            | Event::ServerPrivacySaved { .. }
            | Event::ServerDeleted { .. }
            | Event::ServerTransferred { .. }
            | Event::ServerPincodeSent { .. }
            | Event::OwnProfile { .. }
            | Event::ProfilePicture { .. }
            | Event::ProfileSaved { .. }
            | Event::UsernameChanged { .. }
            | Event::MfaRequired { .. }
            | Event::MfaFinished { .. }
            | Event::MfaTexted { .. }
            | Event::ServerSettingsLoaded { .. }
            | Event::ServerPicture { .. }
            | Event::ServerSettingsChanged { .. }
            | Event::ServerSettingsSaved { .. }
            | Event::ServerSettingsExtraDone { .. }
            | Event::ServerRoleChanged { .. }
            | Event::ServerRoleDeleted { .. }
            | Event::BansLoaded { .. }
            | Event::Unbanned { .. }
            | Event::AuditLogLoaded { .. }
            | Event::MembersFound { .. }
            | Event::MembersIndexing { .. }
            | Event::InvitesLoaded { .. }
            | Event::InviteRevoked { .. }
            | Event::ServerPaused { .. }
            | Event::ServerPreview { .. }
            | Event::TagServer { .. }
            | Event::EmojisChanged { .. }
            | Event::StickersChanged { .. }
            | Event::ServerStickers { .. }
            | Event::SoundboardChanged { .. }
            | Event::ServerSoundFile { .. }
            | Event::ServerBan { .. }
            | Event::RoleHolders { .. }
            | Event::RoleCount { .. }
            | Event::RoleCandidates { .. } => self.events_servers(event),
            Event::FriendAdded { .. }
            | Event::DiscordUnlinked { .. }
            | Event::DiscordSwitched { .. }
            | Event::DiscordAccounts { .. }
            | Event::DiscordSessionKept { .. }
            | Event::Note { .. }
            | Event::PersonSaved { .. }
            | Event::CustomStatusSet { .. }
            | Event::ChannelFavorited { .. }
            | Event::ServerFiled { .. }
            | Event::StatusSet { .. }
            | Event::SoundboardVolumeSet { .. }
            | Event::JoinSoundSet { .. }
            | Event::SoundCatalog { .. }
            | Event::ShowGameSet { .. }
            | Event::RoleMembers { .. }
            | Event::MentionGroups { .. }
            | Event::MemberMatches { .. } => self.events_account(event),
            Event::HistoryLoaded { .. }
            | Event::SendResult { .. }
            | Event::EditResult { .. }
            | Event::Forwarded { .. }
            | Event::PollPosted { .. }
            | Event::Draft { .. }
            | Event::Saved { .. }
            | Event::Copied { .. }
            | Event::Trust { .. }
            | Event::Sync { .. }
            | Event::Error { .. }
            | Event::LoggedOut { .. } => self.events_messages(event),
            #[cfg(feature = "plugins")]
            Event::PluginSlot { .. } => self.events_session(event),
            #[cfg(feature = "plugins")]
            Event::PluginPresence { .. } => self.events_session(event),
            #[cfg(feature = "discord")]
            Event::Discord { .. } => self.events_session(event),
            #[cfg(feature = "plugins")]
            Event::Plugin { .. } => self.events_messages(event),
            #[cfg(feature = "plugins")]
            Event::PluginAnswered { .. } => self.events_messages(event),
            #[cfg(feature = "plugins")]
            Event::PluginRate { .. } => self.events_messages(event),
            #[cfg(feature = "plugins")]
            Event::SpotifyShared { .. } => self.events_messages(event),
        }
    }
}
