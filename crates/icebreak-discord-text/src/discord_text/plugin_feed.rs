use super::*;

/// Why Discord commands fail when no account is linked.
pub const NOT_LINKED: &str = "Discord isn't linked on this device.";

/// Whether a plugin may want what Discord's gateway says.
///
/// Discord hands the chat actor every message and reaction the account may
/// read, whether or not a conversation shows it, so this is the only place a
/// plugin hears of a conversation that isn't on screen. The check costs one
/// relaxed load, and while it is off nothing else happens: no envelope is
/// built, nothing is serialized, and no event is sent.
#[cfg(feature = "plugins")]
pub(super) static PLUGIN_WATCH: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The kinds of gateway event a plugin subscribed to, one bit per
/// [`EventKind`](icebreak_plugin_api::event::EventKind), in the layout
/// [`Subscriptions::bit`](icebreak_plugin_types::Subscriptions::bit) gives
/// them: the same number the bridge reads before it writes an event, so a kind
/// it would drop is one the gateway never builds.
///
/// The flag above says a plugin is on; this says which of the gateway's events
/// one wants, so an event nobody subscribed to costs one relaxed load here
/// instead of a room lookup and a serialized payload.
#[cfg(feature = "plugins")]
pub(super) static PLUGIN_WANTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Says whether the gateway's events are handed to the plugin system, and
/// which kinds a plugin subscribed to. The application sets both once the
/// store says a plugin is enabled, and clears them when the last one is turned
/// off.
#[cfg(feature = "plugins")]
pub fn watch_messages(watching: bool, wanted: u64) {
    PLUGIN_WANTS.store(wanted, std::sync::atomic::Ordering::Relaxed);
    PLUGIN_WATCH.store(watching, std::sync::atomic::Ordering::Relaxed);
}

/// Whether a plugin wants this kind of gateway event: one relaxed load, and
/// nothing built while it says no.
#[cfg(feature = "plugins")]
pub(super) fn wants(kind: icebreak_plugin_api::event::EventKind) -> bool {
    PLUGIN_WANTS.load(std::sync::atomic::Ordering::Relaxed)
        & icebreak_plugin_types::Subscriptions::bit(kind)
        != 0
}

/// The account connected and Discord's own lists came with it, which is when a
/// plugin that asks for the account may read them.
#[cfg(feature = "plugins")]
pub fn plugins_ready(snapshot: &Snapshot, connected: bool, events: &UnboundedSender<Event>) {
    use icebreak_plugin_types::{News, envelope};
    if !connected || !PLUGIN_WATCH.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let account = snapshot.user_id.clone().unwrap_or_default();
    let payload = serde_json::json!({ "account": &account });
    let envelope = envelope(
        icebreak_plugin_api::event::EventKind::AccountReady,
        icebreak_plugin_api::event::Network::new("discord"),
        None,
        Some(account),
        true,
        payload,
    );
    let _ = events.send(Event::Plugin(PluginEvent::News(News::Observed(envelope))));
}

/// Hands one of the gateway's events to the plugin system, if any plugin is
/// watching.
///
/// The room is the one Discord shows the channel in, from the conversations
/// held here or the account's own list for a channel nobody has open: a plugin
/// hears of every channel the account may read, not only those on screen.
#[cfg(feature = "plugins")]
pub fn plugins_observed(
    event: &Result<Live, RecvError>,
    discord: &Discord,
    channels: &Channels,
    events: &UnboundedSender<Event>,
) {
    use icebreak_plugin_api::event::EventKind;
    if !PLUGIN_WATCH.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Ok(event) = event else {
        return;
    };
    // Each arm asks for its own kind first: an event nobody subscribed to is
    // dropped before the room is looked up and the payload built, which is what
    // makes a busy account cost nothing when the one plugin watching only reads
    // messages.
    match event {
        Live::Created(message) if wants(EventKind::MessageCreate) => {
            plugin_message(discord, channels, events, EventKind::MessageCreate, message);
        }
        Live::Updated(message) if wants(EventKind::MessageUpdate) => {
            plugin_message(discord, channels, events, EventKind::MessageUpdate, message);
        }
        Live::Deleted { channel, id } if wants(EventKind::MessageDelete) => {
            // The message as it was, when a conversation Icebreak holds had it
            // loaded: the event comes before the conversation lets it go, so
            // a logger hears what was deleted, not only its id.
            let room = plugin_room(discord, channels, channel);
            let kept = id.parse::<u64>().ok().and_then(|order| {
                channels
                    .open
                    .iter()
                    .chain(&channels.aside)
                    .chain(&channels.recent)
                    .find(|held| held.channel == *channel)
                    .and_then(|held| held.message(order))
            });
            let (payload, author, own) = match kept {
                Some(message) => {
                    let (view, own) = self::plugin_view::message_view(discord, &room, message);
                    let author = view.author.id.clone();
                    (
                        serde_json::json!({ "id": format!("d:{id}"), "message": view }),
                        Some(author),
                        own,
                    )
                }
                None => (serde_json::json!({ "id": format!("d:{id}") }), None, false),
            };
            plugin_said(events, EventKind::MessageDelete, room, author, own, payload);
        }
        Live::Reaction {
            channel,
            message,
            key,
            emoji,
            me,
            added,
            user,
            ..
        } => {
            let kind = if *added {
                EventKind::ReactionAdd
            } else {
                EventKind::ReactionRemove
            };
            if wants(kind) {
                plugin_said(
                    events,
                    kind,
                    plugin_room(discord, channels, channel),
                    (!user.is_empty()).then(|| user.clone()),
                    *me,
                    serde_json::json!({ "message": format!("d:{message}"), "key": key, "emoji": emoji, "person": user }),
                );
            }
        }
        Live::Typing {
            guild,
            channel,
            user,
            name,
        } if wants(EventKind::Typing) => plugin_said(
            events,
            EventKind::Typing,
            crate::discord::room_id(
                guild
                    .as_deref()
                    .unwrap_or(icebreak_discord_proto::ready::PRIVATE),
                channel,
            ),
            Some(user.clone()),
            false,
            serde_json::json!({ "name": name }),
        ),
        _ => {}
    }
}

/// A message the gateway brought or changed, as a plugin sees it.
#[cfg(feature = "plugins")]
pub(super) fn plugin_message(
    discord: &Discord,
    channels: &Channels,
    events: &UnboundedSender<Event>,
    kind: icebreak_plugin_api::event::EventKind,
    message: &Message,
) {
    use crate::discord_text::plugin_view::message_view;
    let room = plugin_room(discord, channels, &message.channel_id);
    let (view, own) = message_view(discord, &room, message);
    plugin_said(
        events,
        kind,
        room,
        Some(view.author.id.clone()),
        own,
        serde_json::to_value(&view).unwrap_or_default(),
    );
}

/// One envelope to the plugin system, by the event path every other event
/// takes.
#[cfg(feature = "plugins")]
pub(super) fn plugin_said(
    events: &UnboundedSender<Event>,
    kind: icebreak_plugin_api::event::EventKind,
    room: String,
    author: Option<String>,
    own: bool,
    payload: serde_json::Value,
) {
    use icebreak_plugin_types::{News, envelope};
    let envelope = envelope(
        kind,
        icebreak_plugin_api::event::Network::new("discord"),
        Some(room),
        author,
        own,
        payload,
    );
    let _ = events.send(Event::Plugin(PluginEvent::News(News::Observed(envelope))));
}

/// The room Discord shows a channel in: one of the conversations held here, or
/// from the account's own channel list for a channel nobody has open.
#[cfg(feature = "plugins")]
pub(super) fn plugin_room(discord: &Discord, channels: &Channels, channel: &str) -> String {
    let held = channels
        .open
        .iter()
        .chain(&channels.aside)
        .chain(&channels.recent)
        .find(|held| held.channel == channel)
        .map(|held| held.room.clone());
    if let Some(room) = held {
        return room;
    }
    let snapshot = discord.snapshots().borrow().clone();
    let guild = snapshot.servers.iter().find_map(|marked| {
        let server = &marked.server;
        server
            .text_channels
            .iter()
            .chain(&server.voice_channels)
            .chain(server.threads.iter())
            .any(|known| known.id == channel)
            .then(|| server.id.clone())
    });
    crate::discord::room_id(
        guild
            .as_deref()
            .unwrap_or(icebreak_discord_proto::ready::PRIVATE),
        channel,
    )
}

/// Answers a command for Discord while Discord isn't running, which `why`
/// explains: it fails, so nothing waits on it.
pub fn without(command: Command, why: &str, events: &UnboundedSender<Event>) {
    #[cfg(feature = "plugins")]
    if let Command::Plugin(PluginCommand::OnBehalf { command, .. }) = command {
        return without(*command, why, events);
    }
    let (done, _) = tokio::sync::mpsc::unbounded_channel();
    self::command(command, Err(why), &mut Channels::default(), &done, events);
}
