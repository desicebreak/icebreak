//! What each `Event` from the backend does: the one `match` that calls into the areas.

mod account;
mod lookups;
mod messages;
mod servers;
mod session;

use icebreak_app_state::state::prelude::*;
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
            Event::Apps(AppsEvent::InteractionModal(..))
            | Event::Apps(AppsEvent::InteractionFailed { .. })
            | Event::Apps(AppsEvent::InteractionSucceeded(..))
            | Event::Apps(AppsEvent::InteractionSettled(..))
            | Event::Apps(AppsEvent::InteractionCreated { .. })
            | Event::Apps(AppsEvent::CommandIndex { .. })
            | Event::Apps(AppsEvent::CommandIndexChanged { .. })
            | Event::Apps(AppsEvent::AutocompleteChoices { .. })
            | Event::Voice(..)
            | Event::Account(AccountEvent::Connected { .. })
            | Event::Account(AccountEvent::Rooms(..))
            | Event::Media(MediaEvent::Image { .. })
            | Event::Media(MediaEvent::Picture { .. })
            | Event::Media(MediaEvent::Video(..))
            | Event::Media(MediaEvent::VoiceMessage(..))
            | Event::Notify(..)
            | Event::Room(RoomEvent::Typing { .. })
            | Event::Room(RoomEvent::Timeline { .. })
            | Event::Room(RoomEvent::RoomError { .. }) => self.events_session(event),
            Event::People(PeopleEvent::Profile { .. })
            | Event::People(PeopleEvent::ActivityFeed(..))
            | Event::People(PeopleEvent::ActivityFeedDue)
            | Event::People(PeopleEvent::ActivityPeople { .. })
            | Event::People(PeopleEvent::KeptProfile { .. })
            | Event::People(PeopleEvent::Wishlist { .. })
            | Event::People(PeopleEvent::ProfileBoard { .. })
            | Event::People(PeopleEvent::ProfileRecent { .. })
            | Event::People(PeopleEvent::ActivityLinks { .. })
            | Event::People(PeopleEvent::BadgeLevels { .. })
            | Event::People(PeopleEvent::ProfileFrame { .. })
            | Event::People(PeopleEvent::ProfilePresence { .. })
            | Event::People(PeopleEvent::ProfileEffect(..))
            | Event::People(PeopleEvent::Members { .. })
            | Event::People(PeopleEvent::MemberRows { .. })
            | Event::People(PeopleEvent::People { .. })
            | Event::People(PeopleEvent::DmStarted(..))
            | Event::Room(RoomEvent::ThreadOpened { .. })
            | Event::Room(RoomEvent::Pins { .. })
            | Event::Room(RoomEvent::Peeked { .. })
            | Event::Room(RoomEvent::Unreads { .. })
            | Event::Room(RoomEvent::RecentMentions { .. })
            | Event::Expressions(ExpressionEvent::GifCategories(..))
            | Event::Expressions(ExpressionEvent::Gifs { .. })
            | Event::Expressions(ExpressionEvent::GifSuggestions { .. })
            | Event::Expressions(ExpressionEvent::FavoriteGifs(..))
            | Event::Expressions(ExpressionEvent::KeptFavoriteGifs(..))
            | Event::Expressions(ExpressionEvent::PlacesUsed(..))
            | Event::Expressions(ExpressionEvent::DiscordEmojis(..))
            | Event::Expressions(ExpressionEvent::GifPicture { .. })
            | Event::Expressions(ExpressionEvent::StickerPacks(..))
            | Event::Expressions(ExpressionEvent::KeptStickerPacks(..))
            | Event::Expressions(ExpressionEvent::StickerPicture { .. })
            | Event::Expressions(ExpressionEvent::StickerSent { .. })
            | Event::Room(RoomEvent::Reactors { .. })
            | Event::Room(RoomEvent::Threads { .. })
            | Event::Room(RoomEvent::Posts { .. })
            | Event::Room(RoomEvent::ThreadStarted { .. })
            | Event::Room(RoomEvent::ForumPosted { .. })
            | Event::Room(RoomEvent::Found { .. })
            | Event::Room(RoomEvent::Topic { .. }) => self.events_lookups(event),
            Event::People(PeopleEvent::GroupChanged(..))
            | Event::People(PeopleEvent::GroupIconRead(..))
            | Event::People(PeopleEvent::GroupEdited(..))
            | Event::Server(ServerEvent::DiscoverLoaded { .. })
            | Event::Server(ServerEvent::ServerCreateIconRead(..))
            | Event::Server(ServerEvent::ServerCreated(..))
            | Event::Media(MediaEvent::VoiceRecordingProgress { .. })
            | Event::Media(MediaEvent::VoiceRecordingEnded(..))
            | Event::Server(ServerEvent::InviteMade { .. })
            | Event::Server(ServerEvent::InviteSent { .. })
            | Event::Server(ServerEvent::InviteResolved { .. })
            | Event::Server(ServerEvent::JoinCaptcha { .. })
            | Event::Account(AccountEvent::Captcha(..))
            | Event::Server(ServerEvent::ServerJoined { .. })
            | Event::Apps(AppsEvent::ConnectedAppsLoaded(..))
            | Event::Apps(AppsEvent::LinkedAccountChanged { .. })
            | Event::Apps(AppsEvent::LinkAccountAt { .. })
            | Event::Apps(AppsEvent::Deauthorized { .. })
            | Event::Server(ServerEvent::OnboardingLoaded { .. })
            | Event::Server(ServerEvent::OnboardingSubmitted { .. })
            | Event::Apps(AppsEvent::OAuthResolved { .. })
            | Event::Apps(AppsEvent::OAuthAuthorized { .. })
            | Event::Server(ServerEvent::EventResolved { .. })
            | Event::Server(ServerEvent::EventInterestSet { .. })
            | Event::Account(AccountEvent::GiftResolved { .. })
            | Event::Account(AccountEvent::GiftRedeemed { .. })
            | Event::Room(RoomEvent::CallRegions(..))
            | Event::Server(ServerEvent::ChannelLoaded { .. })
            | Event::Server(ServerEvent::ChannelSaved(..))
            | Event::Server(ServerEvent::OverwritesChanged { .. })
            | Event::Server(ServerEvent::OverwriteNames { .. })
            | Event::Server(ServerEvent::Left { .. })
            | Event::Server(ServerEvent::ServerPrivacySaved { .. })
            | Event::Server(ServerEvent::ServerDeleted { .. })
            | Event::Server(ServerEvent::ServerTransferred { .. })
            | Event::Server(ServerEvent::ServerPincodeSent { .. })
            | Event::Account(AccountEvent::OwnProfile { .. })
            | Event::Account(AccountEvent::ProfilePicture { .. })
            | Event::Account(AccountEvent::ProfileSaved { .. })
            | Event::Account(AccountEvent::UsernameChanged(..))
            | Event::Account(AccountEvent::MfaRequired { .. })
            | Event::Account(AccountEvent::MfaFinished { .. })
            | Event::Account(AccountEvent::MfaTexted { .. })
            | Event::Server(ServerEvent::ServerSettingsLoaded { .. })
            | Event::Server(ServerEvent::ServerPicture { .. })
            | Event::Server(ServerEvent::ServerSettingsChanged { .. })
            | Event::Server(ServerEvent::ServerSettingsSaved { .. })
            | Event::Server(ServerEvent::ServerSettingsExtraDone { .. })
            | Event::Server(ServerEvent::ServerRoleChanged { .. })
            | Event::Server(ServerEvent::ServerRoleDeleted { .. })
            | Event::Server(ServerEvent::BansLoaded { .. })
            | Event::Server(ServerEvent::Unbanned { .. })
            | Event::Server(ServerEvent::AuditLogLoaded { .. })
            | Event::Server(ServerEvent::MembersFound { .. })
            | Event::Server(ServerEvent::MembersIndexing { .. })
            | Event::Server(ServerEvent::InvitesLoaded { .. })
            | Event::Server(ServerEvent::InviteRevoked { .. })
            | Event::Server(ServerEvent::ServerPaused { .. })
            | Event::Server(ServerEvent::ServerPreview { .. })
            | Event::Server(ServerEvent::TagServer { .. })
            | Event::Server(ServerEvent::EmojisChanged { .. })
            | Event::Server(ServerEvent::StickersChanged { .. })
            | Event::Server(ServerEvent::ServerStickers { .. })
            | Event::Server(ServerEvent::SoundboardChanged { .. })
            | Event::Server(ServerEvent::ServerSoundFile { .. })
            | Event::Server(ServerEvent::ServerBan { .. })
            | Event::Server(ServerEvent::RoleHolders { .. })
            | Event::Server(ServerEvent::RoleCount { .. })
            | Event::Server(ServerEvent::RoleCandidates { .. }) => self.events_servers(event),
            Event::People(PeopleEvent::FriendAdded(..))
            | Event::Account(AccountEvent::Unlinked)
            | Event::Account(AccountEvent::Switched)
            | Event::Account(AccountEvent::Accounts { .. })
            | Event::Account(AccountEvent::SessionKept)
            | Event::People(PeopleEvent::Note { .. })
            | Event::People(PeopleEvent::PersonSaved(..))
            | Event::Account(AccountEvent::CustomStatusSet(..))
            | Event::Room(RoomEvent::ChannelFavorited(..))
            | Event::Server(ServerEvent::ServerFiled(..))
            | Event::Account(AccountEvent::StatusSet(..))
            | Event::Expressions(ExpressionEvent::SoundboardVolumeSet(..))
            | Event::Expressions(ExpressionEvent::JoinSoundSet(..))
            | Event::Expressions(ExpressionEvent::SoundCatalog(..))
            | Event::Account(AccountEvent::ShowGameSet(..))
            | Event::People(PeopleEvent::RoleMembers { .. })
            | Event::Room(RoomEvent::MentionGroups { .. })
            | Event::People(PeopleEvent::MemberMatches { .. }) => self.events_account(event),
            Event::Room(RoomEvent::HistoryLoaded { .. })
            | Event::Room(RoomEvent::SendResult { .. })
            | Event::Room(RoomEvent::EditResult { .. })
            | Event::Room(RoomEvent::Forwarded { .. })
            | Event::Room(RoomEvent::PollPosted { .. })
            | Event::Room(RoomEvent::Draft { .. })
            | Event::Media(MediaEvent::Saved { .. })
            | Event::Media(MediaEvent::Copied(..))
            | Event::Account(AccountEvent::Trust { .. })
            | Event::Account(AccountEvent::Sync(..))
            | Event::Error(..)
            | Event::Account(AccountEvent::LoggedOut) => self.events_messages(event),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Slot(..)) => self.events_session(event),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Presence { .. }) => self.events_session(event),
            #[cfg(feature = "discord")]
            Event::Account(AccountEvent::DiscordSnapshot(..)) => self.events_session(event),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::News(..)) => self.events_messages(event),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Answered { .. }) => self.events_messages(event),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Rate { .. }) => self.events_messages(event),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::SpotifyShared(..)) => self.events_messages(event),
        }
    }
}
