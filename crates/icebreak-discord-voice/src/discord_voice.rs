//! Discord voice: a call over Icebreak's voice connection with its own audio, from asking
//! Discord to join until leaving.
//!
//! [`DiscordCalls`] offers the account's calls to the voice thread. Its
//! [`call`] asks Discord to join and connects to the voice server it names
//! (`join`). The connected call is a [`CallSession`](session::CallSession):
//! it holds everything the call keeps, and its `run` waits on one `select!`
//! and hands each thing that happens to a method of its own, in the module
//! for that part of the call: the user's commands (`commands`), going live
//! (`streams`), watching others' streams (`watching`), ringing a DM call
//! (`ringing`), the soundboard (`sounds`) and Discord's events (`live`).
//! A method that can end the call says so with a [`Flow`](session::Flow);
//! one that fails it returns the error the call ends with.

mod commands;
mod join;
mod live;
mod participants;
mod ringing;
mod session;
mod sounds;
mod streams;
mod watching;

use std::{path::Path, time::Duration};

use anyhow::{Result, ensure};
#[cfg(test)]
use icebreak_discord_api::service::Status;
use icebreak_discord_api::service::{Discord, Snapshot};
use icebreak_discord_proto::ready::PRIVATE;
use tokio::sync::{mpsc, watch};

use crate::discord_audio;
use icebreak_model::voice::{Command, State};
use icebreak_protocol::backend::{CallContext, CallProvider, LocalBoxFuture};
use session::CallSession;

#[cfg(test)]
use crate::discord_video::Watching as Cameras;
#[cfg(test)]
use icebreak_discord_api::service::Live;
#[cfg(test)]
use icebreak_model::voice::{Phase, SharePhase, Sharing};
#[cfg(test)]
use join::{Step, join_failed};
#[cfg(test)]
use participants::discord_participants;
#[cfg(test)]
use std::sync::Arc;

/// The target of the call's log lines, whichever part of the call logs.
const LOG: &str = module_path!();

/// How long a one-to-one DM call may have nobody else in it before Icebreak
/// leaves, as Discord's client's `CallIdleManager` waits.
const IDLE_DISCONNECT: Duration = Duration::from_secs(180);

/// Clyde's note in the DM as Icebreak leaves, in Discord's client's words.
const IDLE_NOTE: &str = "It appears you've been by yourself in this call for more than 3 \
    minutes. The bandwidth patrol has asked me to disconnect you to save bandwidth. That stuff \
    doesn't grow on trees!";

/// The calls of the account `Discord` connects, as the voice thread joins
/// them: each a [`CallSession`] until it's left.
pub struct DiscordCalls(pub Discord);

impl CallProvider for DiscordCalls {
    fn owns(&self, room: &str) -> bool {
        icebreak_discord_proto::ids::parse_room(room).is_some()
    }

    fn call<'a>(
        &'a self,
        room: &'a str,
        context: CallContext<'a>,
    ) -> LocalBoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let (guild, channel) = icebreak_discord_proto::ids::parse_room(room)
                .ok_or_else(|| anyhow::anyhow!("not a Discord call"))?;
            call(
                &self.0,
                guild,
                channel,
                context.state,
                context.commands,
                context.snapshots,
                context.remembered,
            )
            .await
        })
    }
}

/// A Discord voice call, from asking Discord to join until leaving. Commands
/// stay responsive throughout, as in a Matrix call.
pub(crate) async fn call(
    discord: &Discord,
    guild: &str,
    channel: &str,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    ensure!(
        discord_audio::AVAILABLE,
        "Discord voice has no sound on this system yet."
    );
    match CallSession::join(
        discord, guild, channel, state, commands, snapshots, remembered,
    )
    .await?
    {
        Some(session) => session.run().await,
        // Left, or joined on another client, before the call connected.
        None => Ok(()),
    }
}

/// [`IDLE_DISCONNECT`], or the shorter wait a test sets.
fn idle_wait() -> Duration {
    #[cfg(test)]
    if let Some(wait) = *tests::IDLE_WAIT.lock().unwrap() {
        return wait;
    }
    IDLE_DISCONNECT
}

/// Whether Discord's client would leave this call once it has been so for
/// [`IDLE_DISCONNECT`]: a DM, or a group DM of one other person, where
/// nobody else is in the call. Someone it rings counts only once they
/// answer; a group of more is never left.
fn idle(snapshot: &Snapshot, guild: &str, channel: &str) -> bool {
    guild == PRIVATE
        && snapshot
            .conversations
            .iter()
            .find(|found| found.id == channel)
            .is_some_and(|found| found.people <= 2)
        && snapshot.voice.get(channel).map_or(0, Vec::len) <= 1
}

/// A server's voice channel or a DM's call, for the log.
fn kind(guild: &str) -> &'static str {
    if guild == PRIVATE { "DM" } else { "server" }
}

/// Shows the call in `channel`, where someone moved this account.
fn moved_to(state: &mut State, snapshot: &Snapshot, guild: &str, channel: &str) {
    tracing::info!(target: LOG, "moved to another voice channel");
    state.room = Some(icebreak_discord_proto::ids::room_id(guild, channel));
    if let Some(name) = call_name(snapshot, guild, channel) {
        name.clone_into(&mut state.name);
    }
}

/// The name of the voice channel or DM call, once Discord said it.
fn call_name<'a>(snapshot: &'a Snapshot, guild: &str, channel: &str) -> Option<&'a str> {
    if guild == PRIVATE {
        snapshot
            .conversations
            .iter()
            .find(|found| found.id == channel)
            .map(|found| found.name.as_str())
    } else {
        snapshot
            .servers
            .iter()
            .flat_map(|server| &server.voice_channels)
            .find(|found| found.id == channel)
            .map(|found| found.name.as_str())
    }
}

/// Whether nobody but this account is in a call.
fn alone(snapshot: &Snapshot, channel: &str, me: &str) -> bool {
    snapshot
        .voice
        .get(channel)
        .into_iter()
        .flatten()
        .all(|member| member.user_id == me)
}

#[cfg(all(test, target_os = "linux"))]
mod gpu_camera_tests;
#[cfg(test)]
mod tests;

fn voice_server_host(endpoint: &str) -> &str {
    let endpoint = endpoint
        .strip_prefix("wss://")
        .or_else(|| endpoint.strip_prefix("ws://"))
        .unwrap_or(endpoint);
    let authority = endpoint.split('/').next().unwrap_or(endpoint);
    let host = authority
        .rsplit_once(':')
        .filter(|(_, port)| port.parse::<u16>().is_ok())
        .map_or(authority, |(host, _)| host);
    host.strip_suffix(".discord.media")
        .or_else(|| host.strip_suffix(".discord.gg"))
        .unwrap_or(host)
}
