use super::*;

impl MoreCall {
    /// The capability it needs.
    pub fn capability(&self) -> Option<Capability> {
        match self {
            // One of the app's sounds is a sound the plugin plays.
            MoreCall::AudioPlayBuiltin(_) => Some(Capability::AudioPlay),
            MoreCall::VoiceSoundboardPlay(_) => Some(Capability::VoiceSoundboard),
            // Folding and pinning panes change the window's layout, as
            // hiding a part does.
            MoreCall::UiPinPane(_) | MoreCall::UiFoldPanes(_) => Some(Capability::UiModify),
            // A dot by a room's name is a mark on it, as a row's are.
            MoreCall::UiMarkBeside(_) => Some(Capability::ChannelsDecorate),
            // Moving typing between two composers of the person's own is a
            // navigation, behind their gesture.
            MoreCall::UiFocusBeside(_) => None,
            MoreCall::UiOpenFolder(_) => Some(Capability::UiModify),
            // A strip over the conversation and a column by the rail change
            // the window's layout, as hiding a part does.
            MoreCall::UiClearColumn(_)
            | MoreCall::UiSetColumn(_)
            | MoreCall::UiClearTabs(_)
            | MoreCall::UiSetTabs(_) => Some(Capability::UiModify),
            MoreCall::PresenceWake(_) | MoreCall::PresenceIdleOptions(_) => {
                Some(Capability::PresenceWrite)
            }
            // The theme's colours are on every screen: reading them costs
            // nobody anything.
            MoreCall::UiColors(_) => None,
            MoreCall::UiSetColors(_) | MoreCall::UiHideParts(_) => Some(Capability::UiModify),
            // Opening a page is a navigation: a click's, or startup.open's
            // once at start (`session_calls`), as `discord.open_room` is.
            MoreCall::UiOpenPage(_) => None,
            MoreCall::VoiceIgnoreCall(_) | MoreCall::VoiceDecline(_) => {
                Some(Capability::VoiceControl)
            }
            // Whether streamer mode is on is told to every plugin.
            MoreCall::PrivacyState(_) => None,
            // Keeping it off shows on stream what it hides: a capability of
            // its own. Holding it on, or taking the say back, changes only
            // how the window looks.
            MoreCall::PrivacyRequest(asked) if asked.on == Some(false) => {
                Some(Capability::PrivacyOverride)
            }
            MoreCall::PrivacyRequest(_) => Some(Capability::UiModify),
            MoreCall::UiLinkOptions(_) => Some(Capability::UiModify),
            MoreCall::PeoplePlatforms(_) => Some(Capability::PeopleRead),
            MoreCall::ComposerReplyPing(_) => Some(Capability::MessagesIntercept),
            // As an edit is: the person's own message, or one they may
            // manage, which Discord's permissions decide.
            MoreCall::SuppressEmbeds { .. } | MoreCall::Pin { .. } => {
                Some(Capability::MessagesSend)
            }
            MoreCall::ReactionUsers { .. } => Some(Capability::MessagesRead),
            // Discord's servers fetch each link, as the account: a request
            // out by another road, so it reaches what `http.fetch` reaches
            // (`network` and the listed hosts, or `net.any`), checked again
            // link by link in `session_calls`.
            MoreCall::Unfurl { .. } => Some(Capability::Network),
            MoreCall::SetPersonVolume { .. } => Some(Capability::VoiceControl),
            // The camera and the screen show what is around the person: each
            // a permission of its own. Turning them off and stopping takes
            // nothing, and `voice.control` still does it (`also_allowed_by`).
            MoreCall::Camera { .. } => Some(Capability::VoiceCamera),
            MoreCall::GoLive {
                source: Some(source),
                ..
            } if source.kind == "camera" => Some(Capability::VoiceCamera),
            MoreCall::GoLive { .. } | MoreCall::StopLive => Some(Capability::VoiceScreen),
            MoreCall::Overwrites { .. } | MoreCall::HiddenRooms { .. } => {
                Some(Capability::ServersRead)
            }
            MoreCall::Befriend { .. }
            | MoreCall::Unfriend { .. }
            | MoreCall::FriendInvites
            | MoreCall::FriendInviteCreate
            | MoreCall::FriendInvitesRevoke => Some(Capability::RelationshipsWrite),
            MoreCall::ChannelCreate { .. }
            | MoreCall::ChannelDelete { .. }
            | MoreCall::InviteCreate { .. }
            | MoreCall::InvitesDisabled { .. } => Some(Capability::ServersManage),
            MoreCall::InviteGet { .. } => Some(Capability::ServersRead),
            MoreCall::PersonVolume { .. } => Some(Capability::VoiceRead),
        }
    }

    /// Another capability that does as well as [`Self::capability`]:
    /// `voice.control` turns the camera off and stops a share, as it did
    /// before the camera and the screen were split from it, and `net.any`
    /// reaches any host an unfurl names.
    pub fn also_allowed_by(&self) -> Option<Capability> {
        match self {
            MoreCall::Camera { on: false } | MoreCall::StopLive => Some(Capability::VoiceControl),
            MoreCall::Unfurl { .. } => Some(Capability::NetAny),
            _ => None,
        }
    }

    /// The capability the person is asked about the first time this call
    /// uses it, before it does anything: the camera turned on, a share.
    pub fn asks_first(&self) -> Option<Capability> {
        match self {
            MoreCall::Camera { on: true } | MoreCall::GoLive { .. } => self.capability(),
            _ => None,
        }
    }

    /// Whether it needs a person's recent click, as an edit from a menu row
    /// does.
    pub fn needs_gesture(&self) -> bool {
        matches!(
            self,
            MoreCall::UiPinPane(_)
                | MoreCall::UiFocusBeside(_)
                | MoreCall::UiOpenPage(_)
                | MoreCall::SuppressEmbeds { .. }
                | MoreCall::Pin { .. }
                | MoreCall::Befriend { .. }
                | MoreCall::Unfriend { .. }
                | MoreCall::FriendInviteCreate
                | MoreCall::FriendInvitesRevoke
                | MoreCall::ChannelCreate { .. }
                | MoreCall::ChannelDelete { .. }
                | MoreCall::InviteCreate { .. }
                | MoreCall::InvitesDisabled { .. }
        )
    }

    /// Whether Discord answers it, later.
    pub fn answered_later(&self) -> bool {
        matches!(
            self,
            MoreCall::PeoplePlatforms(_)
                | MoreCall::SuppressEmbeds { .. }
                | MoreCall::Unfurl { .. }
                | MoreCall::Pin { .. }
                | MoreCall::ReactionUsers { .. }
                | MoreCall::Overwrites { .. }
                | MoreCall::HiddenRooms { .. }
                | MoreCall::Befriend { .. }
                | MoreCall::Unfriend { .. }
                | MoreCall::FriendInvites
                | MoreCall::FriendInviteCreate
                | MoreCall::FriendInvitesRevoke
                | MoreCall::ChannelCreate { .. }
                | MoreCall::ChannelDelete { .. }
                | MoreCall::InviteCreate { .. }
                | MoreCall::InviteGet { .. }
                | MoreCall::InvitesDisabled { .. }
        )
    }
}

/// Round 14b's notices to the application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoreNotice {
    /// The `notification_pre_show` chain answered the notification held
    /// under `id`.
    Notification { id: u64, shown: Shown },
    /// The `activity_pre_publish` chain answered the activities held under
    /// `id`: those to publish, or `None` for them as they were.
    Activity {
        id: u64,
        activities: Option<serde_json::Value>,
    },
    /// The `toast_pre_show` chain answered a plugin's notification
    /// (`notify.send`) the application holds under `id`.
    Toast { id: u64, shown: ToastShown },
    /// The `voice_pre_leave` chain ended for the leave held under `id`: the
    /// call closes now.
    VoiceLeave { id: u64 },
}

/// What becomes of a held toast or plugin notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastShown {
    /// As its plugin posted it.
    AsIs,
    /// As a plugin rewrote it, shown when its `show` says.
    Changed(Box<icebreak_plugin_api::hook::ToastPending>),
    /// Not at all.
    Dropped,
}

/// What becomes of a held notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// As Icebreak would show it, or not in Do Not Disturb.
    AsIs,
    /// As a plugin rewrote it, shown when its `show` says.
    Changed(Box<icebreak_plugin_api::hook::NotificationPending>),
    /// As a plugin rewrote it, with that plugin's buttons after Open, checked
    /// (id and words), whose presses reach that plugin.
    Buttons(
        Box<icebreak_plugin_api::hook::NotificationPending>,
        String,
        Vec<(String, String)>,
    ),
    /// Not at all.
    Dropped,
}
