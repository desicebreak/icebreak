//! `Application`: the state plus what the areas keep between actions.

use super::*;
#[cfg(feature = "discord")]
use icebreak_model::chat::EMOJI_PICTURE_SIZE;
use icebreak_model::chat::{CustomEmoji, Staged};
use icebreak_protocol::chat::{Alert, Notification};

/// A timeline as the app state holds it, sharing its messages.
pub type TimelineArc = Arc<Vec<Arc<ChatMessage>>>;

/// The Discord account's emoji, as the picker lists them: custom emoji's ids
/// and Unicode emoji's Discord names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscordEmojiLists {
    /// In the order the account favourited them.
    pub favorites: Vec<String>,
    /// Those it uses in messages and those it reacts with, as its clients rank
    /// them when they came, the most used lately first.
    pub frequent: Vec<String>,
    pub reactions: Vec<String>,
}

#[derive(Default)]
pub struct DiscordComposers {
    pub drafts: HashMap<String, String>,
    pub replies: HashMap<String, Compose>,
    pub files: HashMap<String, Vec<Staged>>,
}

#[derive(Default)]
pub struct Application {
    /// Drafts and attachments of Discord accounts other than the active one.
    pub discord_composers: HashMap<String, DiscordComposers>,
    pub state: AppState,
    /// Settings → Plugins' own state: the fetch, its review, and what a review
    /// would install, none of which the runtime's view holds.
    #[cfg(feature = "plugins")]
    pub plugin_page: plugins::page::PageState,
    #[cfg(feature = "plugins")]
    pub pending_activity: Option<plugins::account::PendingActivity>,
    /// The plugins whose save dialog is open: one each at a time, so a plugin
    /// can't stack dialogs in front of a person.
    #[cfg(feature = "plugins")]
    pub plugin_saves: std::collections::BTreeSet<icebreak_plugin_api::PluginId>,
    /// Messages plugins sent that the timeline hasn't shown yet: the room,
    /// the text, the plugin's name and when, matched to the account's own
    /// message when it arrives.
    #[cfg(feature = "plugins")]
    pub plugin_sent_pending: Vec<(String, String, String, u64)>,
    /// Whether `startup_timing` went to the plugins this session.
    #[cfg(feature = "plugins")]
    pub plugin_timing_sent: bool,
    /// The friends and requests the plugins were last told of, so a change in
    /// the lists is told as who was added and who went.
    #[cfg(feature = "plugins")]
    pub plugin_relationships: Option<crate::plugins::presence::Relationships>,
    /// The servers and group DMs the plugins were last told of, so a change
    /// in the lists is told as what was joined and what went.
    #[cfg(feature = "plugins")]
    pub plugin_places: Option<crate::plugins::presence::Places>,
    /// The game the plugins were last told of: `None` until the first sync
    /// after one listens, which says nothing.
    #[cfg(feature = "plugins")]
    pub plugin_game: Option<Option<String>>,
    /// The friends' presences the plugins were last told of, at the
    /// `people_changes` they were read at.
    /// The recording under way, which its plugin or the person stops.
    #[cfg(feature = "plugins")]
    pub plugin_recorder: Option<crate::plugins::recorder::Recording>,
    /// What the timeline and the member list were before plugins dressed the
    /// people in them, and what they were dressed as: see
    /// [`crate::plugins::dress`].
    #[cfg(feature = "plugins")]
    pub plugin_dress: Option<crate::state::plugins::Dressed>,
    /// A plugin asked for its names and pictures to be asked for again
    /// (`identity.refresh`): the people on screen are, at the next dressing.
    #[cfg(feature = "plugins")]
    pub plugin_identity_reask: bool,
    /// The open conversation's composer caret and selection, as the window
    /// last said them.
    #[cfg(feature = "plugins")]
    pub plugin_caret: Option<crate::state::plugins::Caret>,
    #[cfg(feature = "plugins")]
    pub plugin_friend_presences: Option<(u64, std::collections::BTreeMap<String, &'static str>)>,
    pub feed_asks: crate::state::activity_panel::FeedAsks,
    pub last_selected: HashMap<Navigation, String>,
    pub samples: HashMap<String, Vec<Arc<ChatMessage>>>,
    /// How often this device added each reaction.
    pub reaction_uses: HashMap<String, u32>,
    /// Pictures still wanted, including downloads in flight. A late result
    /// for a released URL can be discarded without remembering cancellations.
    pub requested_pictures: HashSet<String>,
    /// Large pictures requested for profile cards: effects, frames and banners.
    pub effect_pictures: Vec<String>,
    pub viewer_request: u64,
    /// Forwards sent, until each conversation they went to answers.
    pub forwards: Vec<ForwardSent>,
    pub forward_request: u64,
    /// The selected room's timeline with the blocked messages
    /// [`AppState::hide_blocked`] left out, to show them again.
    /// Kept with the timeline shown from it, so it's used only while that
    /// still shows.
    pub with_blocked: Option<(TimelineArc, TimelineArc)>,
    /// The timeline whose pictures were asked for, so an unchanged one isn't
    /// gone through again.
    pub pictured_timeline: Arc<Vec<Arc<ChatMessage>>>,
    pub visible_messages: Vec<String>,
    /// The people the member list last reported in view, so a report that says
    /// the same asks nobody and a new one asks only what changed.
    pub visible_members: Vec<String>,
    /// The room the member badges in `state.plugin_slots` were answered for.
    /// `None` forgets them and asks again for everything in sight, which
    /// another room's list does.
    #[cfg(feature = "plugins")]
    pub badges_rooms: Option<String>,
    /// A new snapshot of the same room's member list came: the badges are
    /// asked again for the rows in sight and stay drawn until each answer
    /// replaces them.
    #[cfg(feature = "plugins")]
    pub badges_again: bool,
    /// The people whose open profiles (the card or full one, and the one
    /// beside a DM) plugins were last told of with `profile_open`.
    #[cfg(feature = "plugins")]
    pub plugin_profiles_told: Vec<String>,
    /// The room beside the conversation, and whether it's in split view,
    /// when plugins were last told of it with `beside_change`.
    #[cfg(feature = "plugins")]
    pub plugin_beside_told: Option<(String, bool)>,
    /// Whether typing was in the beside composer when plugins were last told
    /// of it with `beside_focus`.
    #[cfg(feature = "plugins")]
    pub plugin_beside_focus_told: bool,
    /// Who was in each voice channel and DM call the sidebar lists when
    /// plugins were last told of `voice_join` and `voice_leave`, and the
    /// lists' count of changes then; `None` until a plugin wants them.
    #[cfg(feature = "plugins")]
    pub plugin_voice_told: std::collections::HashMap<String, Vec<(String, String)>>,
    #[cfg(feature = "plugins")]
    pub plugin_voice_seen: Option<u64>,
    /// `account_ready` held until the Discord account's own id is known, as
    /// whether the device is trusted: a plugin is told the id it compares
    /// people with, never the word the sign-in gave first.
    #[cfg(feature = "plugins")]
    pub plugin_account_waiting: Option<bool>,
    /// The rail's server list when plugins were last told of it with
    /// `folders_change`, and the lists' count of changes then.
    #[cfg(feature = "plugins")]
    pub plugin_folders_told: Option<Vec<icebreak_plugin_api::call::RailEntry>>,
    #[cfg(feature = "plugins")]
    pub plugin_folders_seen: Option<u64>,
    /// The open room and the scopes' count of changes when what shows of the
    /// plugins there was last worked out (`plugins_place_moved`).
    #[cfg(feature = "plugins")]
    pub plugin_place_seen: Option<(Option<String>, u64)>,
    /// Whose cameras plugins keep from showing (`voice.hide_video`) as last
    /// applied to the call, and the feeds taken out of it for that, by the
    /// participant's id, to put back when a plugin shows them again.
    #[cfg(feature = "plugins")]
    pub plugin_hidden_video: icebreak_plugins_ui::prefs::HiddenVideo,
    #[cfg(feature = "plugins")]
    pub plugin_hidden_feeds: Vec<(String, icebreak_model::picture::Feed)>,
    /// Streamer mode as the window last told it (`privacy.state`'s answer
    /// and `privacy_change`'s payload); none until it has.
    #[cfg(feature = "plugins")]
    pub plugin_privacy: Option<serde_json::Value>,
    /// The enabled plugins' [`crate::plugins::PluginState::interface_key`]
    /// when the interface last built their changes, so a status that changes
    /// nothing it draws rebuilds nothing.
    #[cfg(feature = "plugins")]
    pub plugin_interface: u64,
    /// Safe mode's part of the run: the question about the last one, and
    /// what "Turn all plugins off" remembers.
    #[cfg(feature = "plugins")]
    pub plugin_safe: plugins::SafeState,
    /// The room the `typing.pre_send` chain was last asked about, and when, so
    /// a run of keystrokes asks once per indicator rather than once per key.
    #[cfg(feature = "plugins")]
    pub plugin_typing: Option<(String, std::time::Instant)>,
    #[cfg(feature = "plugins")]
    pub pending_send: Option<Box<plugins::compose::PendingSend>>,
    /// Files the `attachment.pre_upload` chain is holding, by the id it
    /// answered under, each with the room it was going to.
    #[cfg(feature = "plugins")]
    pub pending_uploads: std::collections::BTreeMap<u64, (String, icebreak_model::chat::Staged)>,
    /// Set while a plugin's own `messages.send` is going out, so the
    /// interception chain doesn't see it: that chain is for what the person
    /// wrote, and a plugin that both intercepts and sends would meet itself.
    #[cfg(feature = "plugins")]
    pub plugin_sending: bool,
    /// How many pictures other than custom emoji were kept the last time
    /// those off screen went.
    pub pictures_kept: usize,
    /// How many of the pictures kept are custom emoji, which stay.
    pub emoji_pictures: usize,
    /// Custom emoji pictures queued for the disk cache this session. Shared by
    /// startup and the picker, so neither repeats the other's work, and emoji
    /// added by a later snapshot are fetched too.
    #[cfg(feature = "discord")]
    pub emoji_prefetched: HashSet<String>,
    /// The current emoji list was checked: searches and reflows need not
    /// rebuild every server's emoji just to discover there is nothing new.
    #[cfg(feature = "discord")]
    pub emoji_cache_current: bool,
    /// The server icons fetched ahead, so each is fetched once.
    #[cfg(feature = "discord")]
    pub server_icons_prefetched: HashSet<String>,
    /// Names searched for in the selected room, lowercased.
    pub searched: HashSet<String>,
    /// A conversation to open once it's listed, such as a DM just started.
    pub pending_open: Option<String>,
    /// A server just joined whose onboarding/verification form should open
    /// once Discord lists it.
    pub pending_onboarding: Option<String>,
    /// A server just created, to open once Discord lists it.
    pub pending_server: Option<String>,
    /// Servers whose onboarding screen the user dismissed this session so it
    /// does not re-open automatically on every click (the banner stays).
    pub dismissed_onboarding: HashSet<String>,
    /// A message to jump to once its conversation (`pending_open`) is listed.
    pub pending_jump: Option<(String, String)>,
    /// A thread to show beside the selected channel once it's listed.
    pub pending_aside: Option<String>,
    /// A thread just started, whose first message, its draft, goes once
    /// it shows beside its channel.
    pub first_message: Option<String>,
    /// The items in or near the thread beside's view, as last reported.
    pub aside_visible: Vec<String>,
    /// The newest side-thread message confirmed visible by the viewport.
    pub aside_latest_visible: Option<String>,
    /// Compare timeline identities without keeping a closed thread's previews alive.
    pub pictured_aside: std::sync::Weak<Vec<Arc<ChatMessage>>>,
    /// [`AppState::list_changes`], the navigation and the selected room
    /// when the pictures of the rooms in scope were last asked for: those
    /// rooms are the same until one of them changes.
    pub pictured_rooms: Option<(u64, Navigation, Option<String>)>,
    /// A DM with a friend is starting, to open once it has.
    pub starting_dm: bool,
    /// Its call starts once it opens, as [`SettingsAction::CallPerson`] asks.
    pub pending_call: bool,
    /// What [`Action::MessageFromProfile`] sends once its DM opens.
    pub pending_message: Option<PendingMessage>,
    /// The composer text of the message being sent, which `RoomEvent::SendResult` clears
    /// once sent; the backend has it with its mentions in the network's form.
    pub sent_draft: Option<SentDraft>,
    pub sent_reply: Option<String>,
    /// The files sent with it, which leave the composer once sent.
    pub sent_files: Vec<PathBuf>,
    /// The message [`Action::Jump`] or [`Action::JumpToUnread`] brings into
    /// view once the timeline has it.
    pub seeking: Option<Seeking>,
    /// The messages around one were asked for. Until they come, the
    /// selected room's timelines are of what showed before, and are left.
    pub focusing: bool,
    /// The last message read in the selected room when it was opened, while
    /// the first message after it is still to be found, and whether the
    /// messages around it were asked for.
    pub read_marker: Option<(String, bool)>,
    /// What shows is what was kept, with the newest page on its way, so the
    /// "New" divider isn't placed yet: see [`Direction::Kept`].
    pub divider_waits: bool,
    /// The Discord channel or thread on screen that Mark Unread marked
    /// unread: it isn't read again until it's left, as in Discord's client.
    pub held_unread: Option<String>,
    /// [`AppState::seen`] is still to be checked against the selected room's
    /// timeline, once it comes.
    pub placing_seen: bool,
    /// Discord channels shown lately, newest last: their timeline and
    /// member list as they were left, shown again at once on going back
    /// while the backend sends them afresh.
    pub shown: Vec<Shown>,
    /// The addresses Discord gave for people's activities' Rich Presence
    /// buttons, for this account.
    pub activity_links: crate::state::profiles::ActivityLinks,
}

pub enum SentDraft {
    /// Clear the composer on acknowledgement only if it still has this text.
    Visible(String),
    /// A sticker's replacement text was never in the composer.
    #[cfg(feature = "plugins")]
    Separate,
    /// A hold already emptied the composer. Recover the original on failure.
    #[cfg(feature = "plugins")]
    Cleared(String),
}

/// A message to someone, held until their DM is open and ready to send.
pub struct PendingMessage {
    pub user: String,
    pub text: String,
    /// Their DM showed; the message is dropped if something else shows
    /// before it sends.
    pub shown: bool,
}

pub struct Seeking {
    pub item: String,
    /// Bring it in view as the first unread message, without highlighting it.
    pub unread: bool,
}

pub struct Shown {
    pub room: String,
    pub messages: Arc<Vec<Arc<ChatMessage>>>,
    pub members: Option<Result<Arc<Vec<ChatMember>>, &'static str>>,
    pub member_rows: Option<Arc<MemberRows>>,
}

/// Discord channels whose last view is kept, as many as the Discord side
/// keeps loaded.
pub const SHOWN: usize = discord::KEPT_CHANNELS;
/// DM pictures downloaded for the list. An account can have hundreds of
/// DMs, and the ones further down keep their initials.
pub const LISTED_PICTURES: usize = 150;
/// Server icons and avatars kept beyond those on screen. One is 64 KB
/// decoded, and the window keeps a copy of each it shows. The rail, the DMs
/// listed, a member list and a timeline show a few hundred at most.
pub const KEPT_PICTURES: usize = 400;
/// Timeline rows either side of those on screen whose avatars stay when
/// pictures go.
pub const PICTURED_AROUND: usize = 30;

impl Application {
    /// The Discord account's snapshot, which its view shares as its
    /// directory: for the code that reads Discord's own types, until they
    /// move into the Discord crates.
    #[cfg(feature = "discord")]
    pub fn discord_snapshot(&self) -> Option<&icebreak_discord_api::service::Snapshot> {
        discord_snapshot(self.state.view(Network::Discord)?)
    }

    #[cfg(feature = "discord")]
    pub fn discord_place<'a>(
        &'a self,
        at: &'a str,
    ) -> Option<(
        &'a icebreak_discord_proto::marked::MarkedServer,
        Option<&'a str>,
        &'a str,
    )> {
        let snapshot = self.discord_snapshot()?;
        let (guild, channel) = ids::split_place(at)?;
        let server = snapshot.servers.iter().find(|server| server.id == guild)?;
        Some((server, channel, snapshot.user_id.as_deref()?))
    }
}

impl Application {
    pub fn alert(&self, notification: Notification) -> Alert {
        let Notification {
            room,
            author,
            body,
            avatar,
            mention,
            ..
        } = notification;
        let place = self.state.rooms.iter().find(|known| known.id == room);
        let server = self
            .state
            .servers
            .iter()
            .find(|server| server.channels.contains(&room));
        let title = match (place, server) {
            (Some(place), _) if place.direct && place.person.is_some() => author,
            (Some(place), Some(server)) if server.discord => {
                format!("{author} in #{} ({})", place.name, server.name)
            }
            (Some(place), _) => format!("{author} in {}", place.name),
            (None, _) => author,
        };
        let picture = avatar.and_then(|avatar| self.state.pictures.get(&avatar).cloned());
        Alert {
            room,
            title,
            body,
            picture,
            call: false,
            mention,
            quiet: false,
            volume: None,
            plugin: None,
        }
    }
}

impl Application {
    pub fn status_emoji(&self, name: &str) -> Result<CustomEmoji, &'static str> {
        #[cfg(feature = "discord")]
        if let Some(snapshot) = self.discord_snapshot() {
            if !snapshot
                .account
                .as_ref()
                .is_some_and(|account| account.premium_type > 0)
            {
                return Err("A custom emoji in a status needs Discord Nitro.");
            }
            return snapshot
                .servers
                .iter()
                .flat_map(|server| server.emojis.iter())
                .find(|emoji| {
                    emoji.available
                        && (format!(":{}:", emoji.name) == name
                            || format!("{}:{}", emoji.name, emoji.id) == name)
                })
                .map(|emoji| CustomEmoji {
                    text: format!(":{}:", emoji.name),
                    id: emoji.id.clone(),
                    animated: emoji.animated,
                    usable: true,
                    picture: icebreak_discord_proto::ready::custom_emoji(
                        &emoji.id,
                        emoji.animated,
                        EMOJI_PICTURE_SIZE,
                    ),
                })
                .ok_or("None of your servers has that emoji.");
        }
        let _ = name;
        Err("Discord isn't linked on this device.")
    }
}

/// The snapshot a Discord account's view shares as its directory; see
/// [`Application::discord_snapshot`].
#[cfg(feature = "discord")]
pub fn discord_snapshot(
    view: &icebreak_protocol::chat::AccountView,
) -> Option<&icebreak_discord_api::service::Snapshot> {
    view.directory.as_any().downcast_ref()
}
