//! Watching others' streams in a call: Discord's answer, then a worker
//! showing each stream.

use std::{
    sync::Arc,
    task::{Context, Poll},
};

use anyhow::Result;
use icebreak_discord_api::service::Discord;
use icebreak_discord_proto::stream::{self, StreamServer};
use tokio::sync::mpsc;

use super::{LOG, kind, session::CallSession, streams::Starting};
use icebreak_media::stream_worker::{Report, Worker};
use icebreak_model::voice::{State, Watching, said};

/// Watching someone's stream: Discord's answer, then a worker showing it.
pub(super) struct Watch {
    pub(super) key: String,
    /// Whose stream it is, by Discord user id.
    pub(super) user: String,
    opening: Starting,
    worker: Option<(Worker, mpsc::UnboundedReceiver<Report>)>,
}

impl Watch {
    /// Plays the streams' sound, or not, as being deafened changes.
    pub(super) fn hear(watches: &mut [Self], hearing: bool) {
        for (worker, _) in watches.iter_mut().filter_map(|watch| watch.worker.as_mut()) {
            if let Err(error) = worker.hear(hearing) {
                tracing::warn!(
                    target: LOG,
                    error = format!("{error:#}"),
                    "could not tell the stream worker"
                );
            }
        }
    }

    /// Plays each stream's sound at the volume chosen for it, times the
    /// speakers'.
    pub(super) fn volume(watches: &mut [Self]) {
        for watching in watches {
            if let Some((worker, _)) = watching.worker.as_mut()
                && let Err(error) = worker.volume(icebreak_audio::volume::heard(
                    icebreak_audio::volume::Kind::Stream,
                    &watching.user,
                ))
            {
                tracing::warn!(
                    target: LOG,
                    error = format!("{error:#}"),
                    "could not tell the stream worker"
                );
            }
        }
    }

    fn start(discord: &Discord, guild: &str, channel: &str, user: &str, state: &mut State) -> Self {
        let key = stream::key(guild, channel, user);
        let name = state
            .participants
            .iter()
            .find(|person| person.id == user)
            .map_or_else(|| "Someone".into(), |person| person.user.clone());
        state.watching.push(Watching {
            user: user.to_owned(),
            name,
            opening: true,
            undecodable: false,
            frames: None,
            viewers: vec![],
        });
        let (discord, asked) = (discord.clone(), key.clone());
        Self {
            key,
            user: user.to_owned(),
            opening: Some(Box::pin(async move { discord.watch(&asked).await })),
            worker: None,
        }
    }

    /// What the call shows of this stream.
    pub(super) fn shown<'a>(&self, state: &'a mut State) -> Option<&'a mut Watching> {
        state
            .watching
            .iter_mut()
            .find(|watching| watching.user == self.user)
    }

    /// Shows the stream from `server`, in place of a worker showing it from
    /// the server it was on before.
    fn open(&mut self, server: &StreamServer, state: &mut State) -> Result<()> {
        self.opening = None;
        let volume =
            icebreak_audio::volume::heard(icebreak_audio::volume::Kind::Stream, &self.user);
        let (worker, frames, reports) =
            Worker::watch(server, state.speaker.clone(), state.deafened, volume)?;
        self.worker = Some((worker, reports));
        if let Some(shown) = self.shown(state) {
            shown.frames = Some(Arc::new(frames));
        }
        Ok(())
    }

    /// Stops watching on Discord, and the worker with it.
    pub(super) fn stop(self, discord: &Discord, state: &mut State) {
        discord.end_stream(&self.key);
        drop(self.worker);
        state.watching.retain(|watching| watching.user != self.user);
    }
}

pub(super) enum WatchEvent {
    Opened(Result<StreamServer>),
    Report(Option<Report>),
}

/// Discord's answer, then the worker's reports, for one stream.
fn poll_watch(watch: &mut Watch, context: &mut Context<'_>) -> Poll<WatchEvent> {
    if let Some(opening) = watch.opening.as_mut() {
        return opening.as_mut().poll(context).map(WatchEvent::Opened);
    }
    match watch.worker.as_mut() {
        Some((_, reports)) => reports.poll_recv(context).map(WatchEvent::Report),
        None => Poll::Pending,
    }
}

/// The next event of any stream watched, with the stream's place in
/// `watches`; never without a watch.
pub(super) async fn watch_event(watches: &mut [Watch]) -> (usize, WatchEvent) {
    std::future::poll_fn(|context| {
        watches
            .iter_mut()
            .enumerate()
            .find_map(|(index, watch)| match poll_watch(watch, context) {
                Poll::Ready(event) => Some((index, event)),
                Poll::Pending => None,
            })
            .map_or(Poll::Pending, Poll::Ready)
    })
    .await
}

impl CallSession<'_> {
    pub(super) fn watch(&mut self, user: String) {
        if user != self.me && !self.watches.iter().any(|watch| watch.user == user) {
            self.state.error = None;
            self.watches.push(Watch::start(
                self.discord,
                self.guild,
                &self.channel,
                &user,
                self.state,
            ));
        }
    }

    pub(super) fn stop_watching(&mut self, user: &str) {
        if let Some(at) = self.watches.iter().position(|watch| watch.user == user) {
            self.watches.remove(at).stop(self.discord, self.state);
        }
    }

    /// What Discord or the worker said of the stream at `at` in the watches.
    pub(super) fn on_watch(&mut self, at: usize, event: WatchEvent) {
        let mut stop = None;
        match event {
            WatchEvent::Opened(Ok(server)) => {
                if let Err(error) = self.watches[at].open(&server, self.state) {
                    tracing::warn!(target: LOG, error = format!("{error:#}"), "could not watch the stream");
                    stop = Some(Some(format!("{error:#}")));
                }
            }
            WatchEvent::Opened(Err(error)) => {
                tracing::warn!(
                    target: LOG,
                    error = format!("{error:#}"),
                    kind = kind(self.guild),
                    "could not watch the stream"
                );
                stop = Some(Some(error.to_string()));
            }
            WatchEvent::Report(Some(Report::Ready)) => {
                if let Some(frames) = self.watches[at]
                    .shown(self.state)
                    .and_then(|watching| watching.frames.as_ref())
                {
                    frames.unlink();
                }
            }
            WatchEvent::Report(Some(Report::Streaming)) => {
                if let Some(watching) = self.watches[at].shown(self.state) {
                    watching.opening = false;
                    watching.undecodable = false;
                }
            }
            WatchEvent::Report(Some(Report::Undecodable)) => {
                if let Some(watching) = self.watches[at].shown(self.state) {
                    watching.undecodable = true;
                    watching.opening = false;
                }
            }
            // The call's details show the first stream watched, rather than
            // whichever reported last.
            WatchEvent::Report(Some(Report::Receiving(stats))) => {
                if at == 0 {
                    *self
                        .receiving
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                        Some((std::time::Instant::now(), stats));
                }
            }
            WatchEvent::Report(Some(Report::Ended { error })) => stop = Some(error),
            WatchEvent::Report(Some(
                Report::AudioError(_)
                | Report::NotSwitched(_)
                | Report::GpuEncodingFallback { .. }
                | Report::Engines(_)
                | Report::Decodes(_)
                | Report::Sharing { .. }
                | Report::SourceSize { .. }
                | Report::SourceTitle(_)
                | Report::Sending(_)
                | Report::Preview { .. }
                | Report::Opened { .. }
                | Report::Needs { .. }
                | Report::Finished
                | Report::Played { .. }
                | Report::Screen { .. },
            )) => {}
            WatchEvent::Report(None) => stop = Some(None),
        }
        if let Some(error) = stop {
            self.watches.remove(at).stop(self.discord, self.state);
            self.state.error =
                error.map(|error| said(&error, "The stream stopped.", "The stream stopped."));
        }
        self.send_state();
    }

    /// Follows a stream this account watches to the server Discord moved it
    /// to.
    pub(super) fn watch_moved(&mut self, next: &StreamServer) {
        if let Some(at) = self
            .watches
            .iter()
            .position(|watching| watching.key == next.stream_key && watching.opening.is_none())
        {
            if let Some(shown) = self.watches[at].shown(self.state) {
                shown.opening = true;
            }
            if let Err(error) = self.watches[at].open(next, self.state) {
                self.watches.remove(at).stop(self.discord, self.state);
                self.state.error = Some(said(
                    &format!("{error:#}"),
                    "The stream stopped.",
                    "The stream stopped.",
                ));
            }
        }
    }
}
