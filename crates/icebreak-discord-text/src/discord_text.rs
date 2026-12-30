//! A Discord text channel in Icebreak's conversation view. Icebreak keeps the open
//! channel's loaded messages in memory, and those of channels open lately,
//! so going back to one shows it at once; history loads from Discord and
//! live changes arrive through the gateway. See docs/discord/README.md.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use icebreak_discord_api::service::{Discord, Live, Snapshot, Status};
use icebreak_discord_proto::{
    member_list::ListedMember,
    message::{Message, Names, Page, Reply as DiscordReply, Shown},
};
use tokio::{
    sync::{
        broadcast::{self, error::RecvError},
        mpsc::{UnboundedReceiver, UnboundedSender},
        watch,
    },
    task::JoinSet,
};

use crate::discord::{self, KEPT_CHANNELS, KEPT_MESSAGES};
use icebreak_model::{
    chat::{
        Attachment, Beside, ButtonStyle, Card, CardButton, CardRow, ChatMember, ChatMessage,
        Contact, CustomEmoji, Delivery, Embed, EmbedField, MAX_PREVIEW_DOWNLOAD_BYTES,
        MentionGroup, OutgoingFile, Picture, Placement, Poll, PollAnswer, Profile, ProfileBadge,
        ProfileBadgeLevel, ProfileConnection, ProfileFriend, ProfileRole, ProfileServer, Reaction,
        Reply, Role, SearchHit, ThreadLink, Topic, Video, VideoCommand, VoicePlayback,
    },
    network::Network,
};
use icebreak_protocol::chat::{
    AccountCommand, AccountEvent, AppsCommand, AppsEvent, Command, Direction, Event,
    ExpressionCommand, ExpressionEvent, History, MediaCommand, MediaEvent, Notification,
    PeopleCommand, PeopleEvent, RoomCommand, RoomEvent, ServerCommand, ServerEvent,
};
#[cfg(feature = "plugins")]
use icebreak_protocol::chat::{PluginCommand, PluginEvent};
use icebreak_text::mention::{Mentioned, Target};

mod account;
mod ahead;
mod app_commands;
mod audit_log;
mod channels;
mod commands;
mod connected_apps;
/// A server's Emoji and Stickers, and the pictures a person brings for them.
/// `pub(crate)` for `discord.add_emoji` and `discord.add_sticker`: a plugin's
/// picture takes the reader a person's does.
pub mod expressions;
mod gifs;
mod guesses;
mod in_view;
mod interactions;
mod open_channel;
mod overwrites;
mod own_profile;
mod ownership;
mod people;
#[cfg(feature = "plugins")]
mod plugin_asks;
#[cfg(feature = "plugins")]
mod plugin_more;
#[cfg(feature = "plugins")]
mod plugin_view;
mod render;
mod rendered;
mod reporting;
mod roles;
mod server_settings;
mod stickers;
mod top_emojis;

pub use channels::Channels;
pub use commands::{command, finished, live};
pub use open_channel::{Load, OpenChannel};

mod playback;
mod plugin_feed;
mod waits;

pub use plugin_feed::{NOT_LINKED, without};
#[cfg(feature = "plugins")]
pub use plugin_feed::{plugins_observed, plugins_ready, watch_messages};
use waits::{
    changed, next_live, next_song, next_video, next_voice_message, wait_for_typing_expiry,
};

/// Discord's message length limit without Nitro, in characters.
pub const MAX_CHARS: usize = 2000;

/// The longest message the linked account may send, in characters, by its
/// Nitro; see [`icebreak_discord_api::api::message_limit`].
fn max_chars(discord: &Discord) -> usize {
    let premium = discord
        .snapshots()
        .borrow()
        .account
        .as_ref()
        .map_or(0, |account| account.premium_type);
    icebreak_discord_api::api::message_limit(premium)
}

/// Why a message can't go: it's empty or over `limit` characters.
fn too_long(limit: usize) -> &'static str {
    if limit > MAX_CHARS {
        "Discord messages must contain text and be at most 4,000 characters."
    } else {
        "Discord messages must contain text and be at most 2,000 characters."
    }
}
/// How long someone shows as typing after Discord says they started.
const TYPING: Duration = Duration::from_secs(10);
/// How often Discord hears that this account is still typing.
const TYPING_AGAIN: Duration = Duration::from_secs(8);
/// How long an open channel waits for its member list before saying none came.
const MEMBERS_WAIT: Duration = Duration::from_secs(8);
/// How often idle channels' decoded previews are trimmed.
const TRIM_EVERY: Duration = Duration::from_secs(20);
/// The download limit for saving an attachment to disk.
const MAX_SAVE_BYTES: u64 = 1024 * 1024 * 1024;
/// The largest video that plays, past Discord's 500 MB limit for Nitro.
const MAX_VIDEO_BYTES: u64 = 1024 * 1024 * 1024;
/// The largest voice message that plays: Discord's are Opus at a few
/// kilobytes a second, so this holds an hour of one.
const MAX_VOICE_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// Work for the open channel that finished in the background.
pub enum Done {
    History {
        room: String,
        load: Load,
        /// [`OpenChannel::generation`] when it was asked for.
        generation: u64,
        result: Result<Page, String>,
    },
    /// The page around the message `order` of a channel likely to open there.
    Ahead {
        room: String,
        order: u64,
        result: Result<Page, String>,
    },
    /// The original a reply answers: none once it's gone.
    Original {
        room: String,
        id: String,
        result: Result<Option<DiscordReply>, String>,
    },
    UploadProgress {
        room: String,
        nonce: String,
        percent: u8,
    },
    Sent {
        room: String,
        nonce: String,
        result: Result<Message, String>,
    },
    Edited {
        room: String,
        item: String,
        result: Result<Message, String>,
    },
    Deleted {
        room: String,
        id: String,
        result: Result<(), String>,
    },
    Pinned {
        room: String,
        id: String,
        pinned: bool,
        result: Result<(), String>,
    },
    EmbedsSuppressed {
        room: String,
        result: Result<Message, String>,
    },
    Picture {
        room: String,
        url: String,
        picture: Option<Arc<Picture>>,
    },
    Image {
        request: u64,
        room: String,
        item: String,
        index: usize,
        picture: Result<Arc<Picture>, &'static str>,
    },
    Saved {
        room: String,
        name: String,
        result: Result<(), &'static str>,
    },
    Copied {
        room: String,
        picture: Result<Vec<u8>, &'static str>,
    },
    /// An action failed; the reason is for the person.
    Failed { room: String, message: String },
    /// A channel opened a while ago; its member list should have come by now.
    MembersLate { room: String },
}

/// What woke the Discord side of the chat actor.
pub enum Wake {
    Snapshot(Option<Arc<Snapshot>>),
    Live(Option<Result<Live, RecvError>>),
    Finished(Done),
    TypingExpired,
    /// Time to load more of what may open next.
    Ahead,
    /// Time to trim idle channels' decoded previews.
    TrimPreviews,
    Video(icebreak_media::playback::Wake),
    VoiceMessage(Option<icebreak_discord_voice::voice_message::Report>),
    /// The song the session shares changed, for a plugin's `spotify_state`.
    Music(Option<Option<Arc<serde_json::Value>>>),
}

/// The linked Discord account in the chat actor: its connection and the open
/// channel. The chat actor owns it beside Matrix and voice.
pub struct Chat {
    discord: Discord,
    // Each becomes None once the connection is gone.
    states: Option<watch::Receiver<Arc<Snapshot>>>,
    /// The song the session shares, which a plugin's `spotify_state` follows;
    /// none in a build without plugins, which has nobody to tell.
    music: Option<watch::Receiver<Option<Arc<serde_json::Value>>>>,
    live: Option<broadcast::Receiver<Live>>,
    online: bool,
    channels: Channels,
    done: UnboundedSender<Done>,
    finished: UnboundedReceiver<Done>,
    pictures: discord::Pictures,
    trimming: tokio::time::Interval,
    /// The video playing in the open channel or the thread beside it.
    video: Option<icebreak_media::playback::Playback>,
    /// How loud the last video played, and whether muted: the next plays
    /// the same.
    video_sound: (f32, bool),
    /// The voice message playing, or paused, in the open channel or the
    /// thread beside it.
    voice_message: Option<icebreak_discord_voice::voice_message::Player>,
    /// Each snapshot as the view the app shows.
    views: discord::Views,
}

impl Chat {
    /// Connects when this device has a linked account; without one, there's
    /// nothing to start.
    pub fn start() -> anyhow::Result<Option<Self>> {
        let token = match icebreak_discord_api::token::load() {
            Ok(token) => token,
            Err(error) if error.is::<icebreak_discord_api::token::NotLinked>() => return Ok(None),
            Err(error) => return Err(error),
        };
        let discord = Discord::start(token)?;
        let (done, finished) = tokio::sync::mpsc::unbounded_channel();
        Ok(Some(Self {
            states: Some(discord.snapshots()),
            music: cfg!(feature = "plugins").then(|| discord.shared_music()),
            live: Some(discord.live()),
            discord,
            online: false,
            channels: Channels::default(),
            done,
            finished,
            pictures: discord::Pictures::new(),
            trimming: {
                let mut trimming =
                    tokio::time::interval_at(tokio::time::Instant::now() + TRIM_EVERY, TRIM_EVERY);
                trimming.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                trimming
            },
            video: None,
            video_sound: (1.0, false),
            voice_message: None,
            views: discord::Views::default(),
        }))
    }

    pub fn service(&self) -> Discord {
        self.discord.clone()
    }

    pub fn command(&mut self, command: Command, events: &UnboundedSender<Event>) {
        // A plugin's command is carried out as any other, with the account's
        // requests made for the plugin: whatever it starts holds that copy.
        #[cfg(feature = "plugins")]
        if let Command::Plugin(PluginCommand::OnBehalf { plugin, command }) = command {
            let told = events.clone();
            let name = plugin.clone();
            let asker = icebreak_discord_proto::limits::Asker {
                name: plugin.into(),
                tell: std::sync::Arc::new(move |note: icebreak_discord_proto::limits::RateNote| {
                    let _ = told.send(Event::Plugin(PluginEvent::Rate {
                        plugin: name.clone(),
                        note: icebreak_plugin_types::Note {
                            route: note.route,
                            held_ms: u64::try_from(note.held.as_millis()).unwrap_or(u64::MAX),
                            remaining: note.remaining,
                            limit: note.limit,
                            refused_ms: note
                                .refused
                                .map(|wait| u64::try_from(wait.as_millis()).unwrap_or(u64::MAX)),
                            global: note.global,
                        },
                    }));
                }),
            };
            let asking = self.discord.asking_for(asker);
            let own = std::mem::replace(&mut self.discord, asking);
            self.command(*command, events);
            self.discord = own;
            return;
        }
        match command {
            Command::Room(RoomCommand::VisibleMessages {
                room,
                items,
                at_end,
            }) => {
                if Network::of(&room) == Network::Discord
                    && let Some(channel) = self.channels.shown_mut(&room)
                {
                    let count = icebreak_discord_api::media_policy::current().nearby;
                    let moved = channel.visible_slice(&items);
                    if (at_end && channel.let_go_above_view()) || moved {
                        render::publish(channel, &self.discord, &self.done, events);
                    }
                    if count > 0 {
                        let urls = channel.nearby_media(&items, count);
                        if !urls.is_empty() {
                            self.pictures.nearby(&self.discord, urls);
                        }
                    }
                }
                return;
            }
            Command::Media(MediaCommand::Pictures(urls)) => {
                self.pictures.fetch(&self.discord, urls, events);
                return;
            }
            Command::Media(MediaCommand::CancelPictures(urls)) => {
                self.pictures.cancel(&urls);
                return;
            }
            Command::Media(MediaCommand::ReleasePreviews) => {
                self.channels.release_previews();
                return;
            }
            Command::Account(AccountCommand::Reconnect) => {
                self.discord.reconnect();
                return;
            }
            Command::Account(AccountCommand::ShowHiddenChannels(show)) => {
                if let Some(view) = self.views.show_hidden(show) {
                    let _ = events.send(Event::Account(Network::Discord, AccountEvent::View(view)));
                }
                return;
            }
            Command::Media(MediaCommand::PrefetchPictures(urls)) => {
                self.pictures.prefetch(&self.discord, urls);
                return;
            }
            Command::Media(MediaCommand::WarmPictures(urls)) => {
                self.pictures.warm(&self.discord, urls, events);
                return;
            }
            Command::Media(MediaCommand::PlayVideo {
                room,
                item,
                index,
                width,
                height,
                speakers,
            }) => {
                self.play_video(room, item, index, (width, height), speakers, events);
                return;
            }
            Command::Media(MediaCommand::Video(VideoCommand::Stop)) => {
                self.stop_video(events);
                return;
            }
            Command::Media(MediaCommand::Video(command)) => {
                if let Some(playback) = &mut self.video {
                    playback.command(command);
                    self.video_sound = (playback.video.volume, playback.video.muted);
                    let _ = events.send(Event::Media(MediaEvent::Video(Some(
                        playback.video.clone(),
                    ))));
                }
                return;
            }
            Command::Media(MediaCommand::PlayVoiceMessage {
                room,
                item,
                speakers,
                tuning,
            }) => {
                self.play_voice_message(room, item, speakers, tuning, None, events);
                return;
            }
            Command::Media(MediaCommand::MoveVoiceMessage {
                room,
                item,
                at_ms,
                speakers,
                tuning,
            }) => {
                self.play_voice_message(room, item, speakers, tuning, Some(at_ms), events);
                return;
            }
            Command::Media(MediaCommand::TuneVoiceMessage(tuning)) => {
                if let Some(player) = &self.voice_message {
                    player.tune(tuning);
                }
                return;
            }
            Command::Media(MediaCommand::PauseVoiceMessage) => {
                if let Some(player) = &mut self.voice_message {
                    player.set_playing(false);
                    let _ = events.send(Event::Media(MediaEvent::VoiceMessage(Some(
                        player.playback.clone(),
                    ))));
                }
                return;
            }
            // A video or voice message plays only while its channel is
            // open, or its thread beside it.
            Command::Room(RoomCommand::Open(_)) | Command::Room(RoomCommand::CloseRoom) => {
                self.channels.drop_guess();
                self.stop_video(events);
                self.stop_voice_message(events);
            }
            Command::Room(RoomCommand::Aside(ref beside)) => {
                let shown = self.channels.aside.as_ref().map(|aside| &aside.room);
                let closes = |room: &String| shown == Some(room) && beside.as_ref() != Some(room);
                let video = self
                    .video
                    .as_ref()
                    .is_some_and(|playback| closes(&playback.video.room));
                let voice_message = self
                    .voice_message
                    .as_ref()
                    .is_some_and(|player| closes(&player.playback.room));
                if video {
                    self.stop_video(events);
                }
                if voice_message {
                    self.stop_voice_message(events);
                }
            }
            _ => {}
        }
        let ahead = match &command {
            Command::Room(RoomCommand::Prefetch { room, .. }) => Some(room.clone()),
            _ => None,
        };
        self::command(
            command,
            Ok(&self.discord),
            &mut self.channels,
            &self.done,
            events,
        );
        self.pictures_ahead(ahead);
    }

    /// Waits for Discord. Cancel safe: the chat actor handles what it returns.
    pub async fn wait(&mut self) -> Wake {
        let typing_deadline = self.channels.typing_deadline;
        tokio::select! {
            snapshot = changed(&mut self.states) => Wake::Snapshot(snapshot),
            event = next_live(&mut self.live) => Wake::Live(event),
            Some(finished) = self.finished.recv() => Wake::Finished(finished),
            _ = self.trimming.tick() => Wake::TrimPreviews,
            () = wait_for_typing_expiry(typing_deadline) => Wake::TypingExpired,
            () = self.channels.in_view.wait() => Wake::Ahead,
            wake = next_video(&mut self.video) => Wake::Video(wake),
            report = next_voice_message(&mut self.voice_message) => Wake::VoiceMessage(report),
            song = next_song(&mut self.music) => Wake::Music(song),
        }
    }

    pub fn handle(&mut self, wake: Wake, events: &UnboundedSender<Event>) {
        match wake {
            Wake::Snapshot(Some(snapshot)) => {
                let online = snapshot.status == Status::Online;
                // Live events stop with the connection: kept channels load
                // their latest page again when opened, and messages sent
                // while disconnected arrive with the open one's.
                if !online && self.online {
                    self.channels.missed();
                }
                if online
                    && !self.online
                    && let Some(channel) = &mut self.channels.open
                {
                    channel.refresh(&self.discord, &self.done);
                }
                // The account's lists are here for the first time since it
                // connected, so a plugin that reads them can look things up.
                #[cfg(feature = "plugins")]
                plugins_ready(&snapshot, online && !self.online, events);
                // The session asks the plugins about the activities it
                // publishes, from when it connects.
                #[cfg(feature = "plugins")]
                plugin_more::filter_presence(&self.discord, online && !self.online, events);
                if online && !self.online {
                    self.channels.prefetch(&snapshot, &self.discord, &self.done);
                    if let Some(thread) = &mut self.channels.aside {
                        thread.refresh(&self.discord, &self.done);
                    }
                }
                self.online = online;
                // Refresh collapsed messages and thread links when their snapshot data changes.
                for channel in self
                    .channels
                    .open
                    .iter_mut()
                    .chain(&mut self.channels.aside)
                {
                    if channel.loaded
                        && (channel.message_visibility_changed(&snapshot)
                            || channel.links_changed(&snapshot))
                    {
                        render::publish(channel, &self.discord, &self.done, events);
                    }
                }
                let view = self.views.build(snapshot);
                let _ = events.send(Event::Account(Network::Discord, AccountEvent::View(view)));
                if let Some(channel) = &mut self.channels.open {
                    render::send_topic(channel, &self.discord, events, false);
                }
            }
            Wake::Live(Some(event)) => {
                live(event, &self.discord, &mut self.channels, &self.done, events);
            }
            Wake::Finished(done) => {
                let ahead = ahead::loaded(&done);
                finished(
                    done,
                    Some(&self.discord),
                    &mut self.channels,
                    &self.done,
                    events,
                );
                self.channels.next_guess(&self.discord, &self.done);
                self.pictures_ahead(ahead);
            }
            Wake::Ahead => self.load_ahead(),
            Wake::TrimPreviews => self.channels.trim_previews(),
            Wake::TypingExpired => self.channels.expire_typing(Instant::now(), events),
            Wake::Video(wake) => {
                if let Some(playback) = &mut self.video {
                    playback.handle(wake);
                    let _ = events.send(Event::Media(MediaEvent::Video(Some(
                        playback.video.clone(),
                    ))));
                }
            }
            Wake::VoiceMessage(report) => {
                if let Some(player) = &mut self.voice_message {
                    let gone = report.is_none();
                    let playing = player.handle(report);
                    let _ = events.send(Event::Media(MediaEvent::VoiceMessage(
                        (!gone).then(|| player.playback.clone()),
                    )));
                    if !playing {
                        self.voice_message = None;
                    }
                }
            }
            #[cfg(feature = "plugins")]
            Wake::Music(Some(song)) => {
                let now = icebreak_discord_api::spotify::now_of_activity(
                    song.as_deref(),
                    icebreak_text::clock::now_ms(),
                );
                let _ = events.send(Event::Plugin(PluginEvent::SpotifyShared(now)));
            }
            #[cfg(not(feature = "plugins"))]
            Wake::Music(Some(_)) => {}
            Wake::Music(None) => {}
            Wake::Snapshot(None) | Wake::Live(None) => {}
        }
    }
}

#[cfg(test)]
mod tests;
