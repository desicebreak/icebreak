//! What each `Event` from the backend does: the one `match` that calls into the areas.

mod account;
mod lookups;
mod messages;
mod servers;
mod session;

use icebreak_app_conversation::traits::ReportActions;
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
            | Event::Account(_, AccountEvent::Connected { .. })
            | Event::Account(_, AccountEvent::View(..))
            | Event::Media(MediaEvent::Image { .. })
            | Event::Media(MediaEvent::Picture { .. })
            | Event::Media(MediaEvent::NoPicture(..))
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
            | Event::Room(RoomEvent::Saved(..))
            | Event::Expressions(ExpressionEvent::GifCategories(..))
            | Event::Expressions(ExpressionEvent::Gifs { .. })
            | Event::Expressions(ExpressionEvent::GifSuggestions { .. })
            | Event::Expressions(ExpressionEvent::FavoriteGifs(..))
            | Event::Expressions(ExpressionEvent::KeptFavoriteGifs(..))
            | Event::Expressions(ExpressionEvent::MissingFavoriteGifs(..))
            | Event::Expressions(ExpressionEvent::PlacesUsed(..))
            | Event::Expressions(ExpressionEvent::DiscordEmojis(..))
            | Event::Expressions(ExpressionEvent::TopEmojis { .. })
            | Event::Expressions(ExpressionEvent::GifPicture { .. })
            | Event::Expressions(ExpressionEvent::StickerPacks(..))
            | Event::Expressions(ExpressionEvent::KeptStickerPacks(..))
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
            | Event::Account(_, AccountEvent::Captcha(..))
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
            | Event::Server(ServerEvent::ChannelScores(..))
            | Event::Server(ServerEvent::EventCreated { .. })
            | Event::Server(ServerEvent::EventInterestSet { .. })
            | Event::Account(_, AccountEvent::GiftResolved { .. })
            | Event::Account(_, AccountEvent::GiftRedeemed { .. })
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
            | Event::Account(_, AccountEvent::OwnProfile { .. })
            | Event::Account(_, AccountEvent::ProfilePicture { .. })
            | Event::Account(_, AccountEvent::ProfileSaved { .. })
            | Event::Account(_, AccountEvent::UsernameChanged(..))
            | Event::Account(_, AccountEvent::MfaRequired { .. })
            | Event::Account(_, AccountEvent::MfaFinished { .. })
            | Event::Account(_, AccountEvent::MfaTexted { .. })
            | Event::Server(ServerEvent::ServerSettingsLoaded { .. })
            | Event::Server(ServerEvent::ServerGames { .. })
            | Event::Server(ServerEvent::ServerGamesFound { .. })
            | Event::Server(ServerEvent::ServerPicture { .. })
            | Event::Server(ServerEvent::ServerSettingsChanged { .. })
            | Event::Server(ServerEvent::ServerSettingsSaved { .. })
            | Event::Server(ServerEvent::ServerSettingsExtraDone { .. })
            | Event::Server(ServerEvent::ServerRoleChanged { .. })
            | Event::Server(ServerEvent::ServerRoleDeleted { .. })
            | Event::Server(ServerEvent::BansLoaded { .. })
            | Event::Server(ServerEvent::Unbanned { .. })
            | Event::Server(ServerEvent::BanTraced { .. })
            | Event::Server(ServerEvent::AuditLogLoaded { .. })
            | Event::Server(ServerEvent::MembersFound { .. })
            | Event::Server(ServerEvent::MembersDone { .. })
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
            | Event::Account(_, AccountEvent::Unlinked)
            | Event::Account(_, AccountEvent::Switched)
            | Event::Account(_, AccountEvent::Accounts { .. })
            | Event::Account(_, AccountEvent::SessionKept)
            | Event::People(PeopleEvent::Note { .. })
            | Event::People(PeopleEvent::PersonSaved(..))
            | Event::Account(_, AccountEvent::CustomStatusSet(..))
            | Event::Room(RoomEvent::ChannelFavorited(..))
            | Event::Server(ServerEvent::ServerFiled(..))
            | Event::Account(_, AccountEvent::StatusSet(..))
            | Event::Expressions(ExpressionEvent::SoundboardVolumeSet(..))
            | Event::Expressions(ExpressionEvent::JoinSoundSet(..))
            | Event::Expressions(ExpressionEvent::SoundCatalog(..))
            | Event::Account(_, AccountEvent::ShowGameSet(..))
            | Event::People(PeopleEvent::RoleMembers { .. })
            | Event::Room(RoomEvent::MentionGroups { .. })
            | Event::People(PeopleEvent::MemberMatches { .. }) => self.events_account(event),
            Event::Room(RoomEvent::HistoryLoaded { .. })
            | Event::Room(RoomEvent::SendResult { .. })
            | Event::Room(RoomEvent::EditResult { .. })
            | Event::Room(RoomEvent::Forwarded { .. })
            | Event::Room(RoomEvent::Answered { .. })
            | Event::Room(RoomEvent::PollPosted { .. })
            | Event::Room(RoomEvent::Draft { .. })
            | Event::Media(MediaEvent::Saved { .. })
            | Event::Media(MediaEvent::Copied(..))
            | Event::Account(_, AccountEvent::Trust { .. })
            | Event::Account(_, AccountEvent::Sync(..))
            | Event::Error(..)
            | Event::Account(_, AccountEvent::LoggedOut | AccountEvent::SignIn(_)) => {
                self.events_messages(event)
            }
            Event::Room(RoomEvent::ReportMenu { request, result }) => {
                self.report_menu_arrived(request, result);
                vec![]
            }
            Event::Room(RoomEvent::Reported { request, result }) => {
                self.report_sent(request, result);
                vec![]
            }
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Slot(..)) => self.events_session(event),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Presence { .. }) => self.events_session(event),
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
