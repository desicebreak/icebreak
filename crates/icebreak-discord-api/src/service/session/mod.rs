//! The gateway session: connecting, then answering Icebreak's requests and
//! taking in Discord's events until the connection ends, and reconnecting.

use std::{
    pin::Pin,
    sync::{Arc, RwLock},
};

use anyhow::{Result, anyhow};

use serde_json::Value;

use tokio::{
    sync::{broadcast, mpsc, watch},
    time::{Duration, Instant, Sleep},
};

use super::{
    Live, Request, Snapshot, Status, VoiceStates,
    live::live_events,
    member_lists::{ListTick, MemberLists},
    member_search::MemberSearches,
    now_ms,
    publisher::Publisher,
    read_acks::ReadAcks,
    server,
    stream_openings::StreamOpenings,
    tracker::Tracker,
    voice_join::VoiceJoin,
};

use crate::{
    api::Api,
    cache,
    gateway::{Closed, Dispatch, Gateway, Invalidated, Reconnects, SETTLE, TooManyIdentifies},
    token,
};

use icebreak_model::link;

use icebreak_discord_proto::{
    event::Event,
    member_list::Presence,
    message::{self, Names},
    ready,
    settings::Away,
};

mod connect;
mod event_2;

use event_2::*;

/// What outlasts a session: the handle's channels and what Icebreak has on screen.
pub(super) struct Shared {
    pub(super) snapshots: watch::Sender<Arc<Snapshot>>,
    pub(super) live: broadcast::Sender<Live>,
    pub(super) names: Arc<RwLock<Names>>,
    /// The notes this account has read: USER_NOTE_UPDATE changes them, and a
    /// new session, which may have missed some, forgets them.
    pub(super) notes: super::Notes,
    pub(super) api: Arc<Api>,
    pub(super) lists: MemberLists,
    /// The presence this session last sent, which it identifies with again.
    pub(super) presence: Value,
    /// The game this account plays, as Rich Presence or detection says.
    pub(super) activity: watch::Receiver<Option<Arc<Value>>>,
    /// Whether the account shares it, which runs or stops what finds it.
    pub(super) show_game: watch::Sender<bool>,
    /// The song this account plays, from what follows its linked Spotify,
    /// and those links, which READY and USER_CONNECTIONS_UPDATE give.
    pub(super) music: watch::Receiver<Option<Arc<Value>>>,
    pub(super) spotify: watch::Sender<crate::spotify::Accounts>,
    /// The activity a plugin shows, as the gateway takes it.
    pub(super) plugin_activity: Option<Arc<Value>>,
    /// What is asked before activities are published.
    pub(super) presence_filter: Option<crate::presence_filter::Filter>,
    /// Nobody has used Icebreak since then, in Unix milliseconds, and whether
    /// it may show idle; see [`settings::Away`].
    pub(super) inactive: Option<(u64, bool, Option<u64>)>,
    /// The server and channel or thread on screen, and a thread beside it,
    /// kept through reconnecting.
    pub(super) viewing: Option<(String, String)>,
    pub(super) beside: Option<(String, String)>,
    /// Who the voice server says is in this account's call, which outlasts
    /// a new gateway session's voice states.
    pub(super) heard: Option<super::tracker::Heard>,
    /// Version state from the last READY, sent in IDENTIFY's `client_state`.
    pub(super) client_state: ready::ClientState,
    /// Unread and notification state saved beside `client_state` for partial READY.
    pub(super) saved_unreads: icebreak_discord_proto::unread::SavedUnreads,
}

pub(super) async fn run(
    mut token: String,
    mut requests: mpsc::UnboundedReceiver<Request>,
    mut shared: Shared,
) {
    let snapshots = shared.snapshots.clone();
    let mut reconnects = Reconnects::default();
    // With the build number kept from the last start, the web client's page
    // loads beside connecting, rather than before it.
    if let Ok(Some(kept)) = tokio::task::spawn_blocking(crate::cache::build_number).await {
        icebreak_discord_proto::client::recall_build_number(kept);
    }
    if icebreak_discord_proto::client::has_build_number() {
        let api = shared.api.clone();
        tokio::spawn(async move { api.learn_build_number().await });
    }
    loop {
        snapshots.send_modify(|snapshot| Arc::make_mut(snapshot).status = Status::Connecting);
        let connect = async {
            // Without one kept, the page goes first, so the first identify
            // says the current build.
            if !icebreak_discord_proto::client::has_build_number() {
                shared.api.learn_build_number().await;
            }
            let playing = *shared.show_game.borrow();
            let music = shared.music.borrow().clone();
            let music = music.filter(|_| shared.presence["status"] != "invisible");
            crate::own_activity::merge(
                &mut shared.presence,
                shared.activity.borrow().as_deref().filter(|_| playing),
                music.as_deref(),
            );
            let invisible = shared.presence["status"] == "invisible";
            add_plugin_activity(
                &mut shared.presence,
                shared.plugin_activity.as_deref().filter(|_| !invisible),
            );
            crate::presence_filter::apply(shared.presence_filter.as_ref(), &mut shared.presence)
                .await;
            Gateway::connect(
                &token,
                shared.presence.clone(),
                shared.client_state.identify_json(),
                &mut reconnects,
            )
            .await
        };
        let connected = tokio::select! {
            connected = connect => connected,
            () = snapshots.closed() => return,
        };
        let (error, up) = match connected {
            Ok((gateway, ready)) => {
                if let Some(refreshed) = ready::auth_token(&ready) {
                    let earlier = std::mem::replace(&mut token, refreshed.to_owned());
                    relogin(&shared.api, &earlier, &token).await;
                }
                if let Some(own) = ready::own_account(&ready) {
                    tokio::spawn(remember_account(token.clone(), own));
                }
                let started = tokio::time::Instant::now();
                let ended = connected_session(gateway, ready, &mut requests, &mut shared).await;
                shared.lists.disconnected();
                match ended {
                    Ended::Dropped => return,
                    Ended::Failed(error) => (error, Some(started.elapsed())),
                }
            }
            Err(error) => (error, None),
        };
        tracing::warn!(%error, "Discord connection ended");
        let stopped = if error.downcast_ref::<Closed>().is_some_and(Closed::is_final) {
            Some((
                "Discord refused the saved login. Link your Discord account again.",
                true,
            ))
        } else if error.downcast_ref::<TooManyIdentifies>().is_some() {
            Some((
                "Discord keeps ending the connection, so Icebreak stopped reconnecting. Restart Icebreak to try again.",
                false,
            ))
        } else {
            None
        };
        if let Some((reason, relink)) = stopped {
            snapshots.send_modify(|snapshot| {
                let snapshot = Arc::make_mut(snapshot);
                snapshot.status = Status::Stopped {
                    reason: reason.into(),
                    relink,
                };
                snapshot.voice = VoiceStates::default();
            });
            // Keep answering until Icebreak drops the handles.
            while let Some(request) = requests.recv().await {
                refuse(request, &mut shared);
            }
            return;
        }
        snapshots.send_modify(|snapshot| {
            let snapshot = Arc::make_mut(snapshot);
            snapshot.status = Status::Offline("Can't reach Discord. Reconnecting...".into());
            snapshot.voice = VoiceStates::default();
        });
        let wait = tokio::time::sleep(reconnects.wait(&error, up));
        tokio::pin!(wait);
        let earliest_retry = Instant::now() + Duration::from_secs(2);
        let mut link = link::watch();
        loop {
            tokio::select! {
                // Without a network there is nothing to try until one comes.
                () = &mut wait, if link.online() => break,
                online = link.changed() => if online {
                    reconnects.network_changed();
                    wait.as_mut().reset((Instant::now() + SETTLE).max(earliest_retry));
                },
                request = requests.recv() => match request {
                    Some(Request::Reconnect) if !error.is::<Invalidated>() => {
                        let deadline = wait.deadline().min(earliest_retry);
                        wait.as_mut().reset(deadline);
                    }
                    Some(request) => refuse(request, &mut shared),
                    None => return,
                },
            }
        }
    }
}

/// Discord refreshed the login, in READY or in its answer to a changed
/// username, and the one Icebreak identified with is to go: requests,
/// identifying again, the credential store and the files kept all take the
/// new one. The gateway takes it from READY itself.
pub(super) async fn relogin(api: &Api, earlier: &str, token: &str) {
    tracing::info!("Discord refreshed the login");
    api.relogin(token);
    let (earlier, token) = (earlier.to_owned(), token.to_owned());
    let stored = tokio::task::spawn_blocking(move || {
        cache::relogin(&earlier, &token);
        // The account this login belonged to takes it, whichever is active now.
        token::refresh(&earlier, &token)
    })
    .await;
    if let Ok(Err(error)) = stored {
        tracing::warn!(%error, "could not save Discord's refreshed login");
    }
}

/// Keeps the account's username, name and avatar with its login, for the
/// account switcher to show before it connects.
async fn remember_account(token: String, own: ready::OwnAccount) {
    let kept = tokio::task::spawn_blocking(move || {
        token::describe(&token, &own.username, &own.name, &own.avatar)
    })
    .await;
    if let Ok(Err(error)) = kept {
        tracing::warn!(%error, "could not keep the account's name for the switcher");
    }
}

/// Answers a request while disconnected. Viewing a channel, being idle,
/// and sharing the game played are remembered.
fn refuse(request: Request, shared: &mut Shared) {
    match request {
        Request::Join { reply, .. } => {
            let _ = reply.send(Err(anyhow!(
                "Discord isn't connected right now. Try again in a moment."
            )));
        }
        Request::View { guild, channel } => {
            shared.viewing = channel.clone().map(|channel| (guild.clone(), channel));
            shared.lists.view_offline(&shared.snapshots, guild, channel);
        }
        Request::MemberRows {
            guild,
            channel,
            first,
            last,
        } => {
            shared.lists.wants((&guild, &channel), first, last);
        }
        Request::Beside { guild, thread } => {
            shared.beside = thread.map(|thread| (guild, thread));
        }
        Request::Heard(heard) => shared.heard = heard,
        // The next session shows it once it connects.
        Request::PluginActivity(activity) => shared.plugin_activity = activity,
        Request::PresenceFilter(filter) => shared.presence_filter = filter,
        Request::Inactive(since, show_idle, idle_after_ms) => {
            shared.inactive = since.map(|since| (since, show_idle, idle_after_ms));
        }
        // The settings changed already; what finds the game stops or
        // runs now, and the next READY says the same.
        Request::ShowGame(shown) => {
            shared.show_game.send_replace(shown);
            shared.snapshots.send_modify(|snapshot| {
                let snapshot = Arc::make_mut(snapshot);
                snapshot.show_game = shown;
                snapshot.playing = None;
            });
        }
        _ => {}
    }
}

/// Puts a plugin's activity after the custom status, the game and the song.
fn add_plugin_activity(presence: &mut Value, activity: Option<&Value>) {
    if let (Some(activities), Some(activity)) = (presence["activities"].as_array_mut(), activity) {
        activities.push(activity.clone());
    }
}

enum Ended {
    /// Every handle was dropped.
    Dropped,
    Failed(anyhow::Error),
}

async fn connected_session(
    gateway: Gateway,
    ready: Value,
    requests: &mut mpsc::UnboundedReceiver<Request>,
    shared: &mut Shared,
) -> Ended {
    let Some(me) = ready::user_id(&ready).map(str::to_owned) else {
        return Ended::Failed(anyhow!("Discord's READY had no user"));
    };
    let earlier = shared.snapshots.borrow().servers.clone();
    // The tracker's unreads take over; the saved ones come back when the
    // session ends, rather than lasting through it beside them.
    let saved_unreads = std::mem::take(&mut shared.saved_unreads);
    let mut tracker = Tracker::from_ready_with_cache(
        me,
        &ready,
        shared.names.clone(),
        &earlier,
        Some(&saved_unreads),
    );
    drop(saved_unreads);
    shared
        .spotify
        .send_if_modified(|accounts| accounts.keep(&tracker.me, &ready["connected_accounts"]));
    shared
        .notes
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
    shared.client_state = ready::ClientState::from_ready(
        &ready,
        &shared.client_state,
        tracker.unreads.highest_last_message_id(),
        &tracker.servers,
    );
    // READY can contain tens of megabytes of JSON. Only the parsed account
    // state is needed while connected; release the payload before waiting.
    drop(ready);
    trim_startup_heap();
    tracker.keep_unavailable(&earlier);
    // Only what's kept of the earlier servers stays: held to the end of
    // this function, they would last as long as the session.
    for (guild, channel) in shared.viewing.iter().chain(&shared.beside) {
        tracker.keep_thread(&earlier, guild, channel);
    }
    drop(earlier);
    shared
        .client_state
        .retain_servers(&tracker.servers, tracker.unreads.highest_last_message_id());
    cache::keep_ready_state(shared.client_state.clone(), tracker.unreads.save());
    if let Some((guild, channel)) = &shared.viewing {
        tracker.view(guild, Some(channel));
    }
    tracker.beside(shared.beside.as_ref().map(|(_, thread)| thread.as_str()));
    tracker.hear(shared.heard.clone());
    shared.snapshots.send_replace(Arc::new(tracker.snapshot()));
    // Discord's client counts every command index out of date in a new
    // session.
    let _ = shared
        .live
        .send(Live::CommandIndexStale(crate::commands::Stale::All));
    // Saved messages aren't in READY, so whoever lists them asks again.
    let _ = shared.live.send(Live::SavedMessagesStale);
    let quiet = tracker.next_quiet(now_ms());
    let mut session = Session {
        gateway,
        publisher: Publisher::new(shared.snapshots.clone()),
        acks: ReadAcks::new(shared.api.clone()),
        status_ends: Box::pin(tokio::time::sleep(status_left(&tracker))),
        mute_end: tracker.unreads.next_mute_end(),
        mutes_end: Box::pin(tokio::time::sleep(until(tracker.unreads.next_mute_end()))),
        quiet,
        quiets: Box::pin(tokio::time::sleep(until(quiet))),
        away_change: None,
        away_changes: Box::pin(tokio::time::sleep(until(None))),
        tracker,
        shared,
        join: VoiceJoin::new(),
        streams: StreamOpenings::new(),
        searches: MemberSearches::default(),
        previews: mpsc::unbounded_channel(),
    };
    if let Err(error) = session.connect().await {
        session.save_ready_state();
        return Ended::Failed(error);
    }
    session.run(requests).await
}

/// glibc otherwise holds freed READY allocations for the entire session.
/// Trim once after parsing, before the session starts handling requests.
fn trim_startup_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: malloc_trim only returns unused allocator pages to the OS.
        unsafe { malloc_trim(0) };
    }
}

/// A connected session, and what it waits on.
struct Session<'a> {
    gateway: Gateway,
    tracker: Tracker,
    shared: &'a mut Shared,
    publisher: Publisher,
    join: VoiceJoin,
    streams: StreamOpenings,
    searches: MemberSearches,
    acks: ReadAcks,
    /// When the custom status ends by itself.
    status_ends: Pin<Box<Sleep>>,
    /// When the soonest mute in force ends, in Unix milliseconds, and the
    /// wait for it, after which what shows muted changes by itself.
    mute_end: Option<u64>,
    mutes_end: Pin<Box<Sleep>>,
    /// When the next thread this account is in goes quiet, or its next
    /// timeout ends, in Unix milliseconds, and the wait for it, after which
    /// the thread stops listing or the timeout's limits lift.
    quiet: Option<u64>,
    quiets: Pin<Box<Sleep>>,
    /// When being away next changes the presence, in Unix milliseconds,
    /// and the wait for it.
    away_change: Option<u64>,
    away_changes: Pin<Box<Sleep>>,
    /// Discord's answers when asked for message requests' latest messages.
    previews: (mpsc::UnboundedSender<Value>, mpsc::UnboundedReceiver<Value>),
}

#[cfg(test)]
mod tests;
