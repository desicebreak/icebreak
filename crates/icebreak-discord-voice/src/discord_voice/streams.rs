//! Going live in a call: sharing the screen through a worker, the stream
//! Discord starts for it, and what Discord says of the streams in the call.

use std::{future::Future, pin::Pin, sync::Arc};

use anyhow::Result;
use icebreak_discord_api::service::Discord;
use icebreak_discord_proto::stream::{self, StreamServer};
use tokio::sync::mpsc;

use super::{LOG, kind, session::CallSession};
use icebreak_media::{
    stream_worker::{self, Report, Worker},
    voice_devices::{Chosen, ShareAudio},
};
use icebreak_model::voice::{
    Command, Resolution, SharePhase, Sharing, State, StreamAudio, StreamQuality, said,
};

/// Going live: the worker capturing the screen, then the stream Discord
/// started for it.
pub(super) struct Share {
    pub(super) worker: Worker,
    reports: mpsc::UnboundedReceiver<Report>,
    /// The stream's key once Discord was asked to start it, so stopping ends
    /// it even before Discord answers.
    pub(super) key: Option<String>,
    /// Uploading the stream's latest preview.
    preview: Option<tokio::task::JoinHandle<()>>,
}

impl Share {
    /// Starts the worker; Discord hears of the stream once there's something
    /// to show, so a cancelled dialog shares nothing.
    fn start(state: &mut State, quality: StreamQuality) -> Result<Self> {
        // Tests and screenshots share colour bars instead of a screen.
        let source = if std::env::var_os("ICEBREAK_STREAM_TEST_PATTERN").is_some() {
            stream_worker::Source::TestPattern
        } else {
            stream_worker::Source::Screen
        };
        let (worker, frames, reports) = Worker::share(source, quality, state.stream_audio.clone())?;
        state.sharing = Some(Sharing {
            phase: SharePhase::Choosing,
            resolution: quality.resolution,
            source_size: None,
            source_title: None,
            gpu_encoding_fallback: false,
            frames: Arc::new(frames),
            viewers: vec![],
        });
        Ok(Self {
            worker,
            reports,
            key: None,
            preview: None,
        })
    }

    /// Uploads a preview of the stream, in place of one still uploading.
    /// A failed upload is tried again a minute later, as Discord's client
    /// does, up to three times.
    fn show_preview(&mut self, discord: &Discord, thumbnail: String) {
        let Some(key) = self.key.clone() else { return };
        if let Some(older) = self.preview.take() {
            older.abort();
        }
        let discord = discord.clone();
        self.preview = Some(tokio::spawn(async move {
            for attempt in 1..=3 {
                if attempt > 1 {
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
                match discord.stream_preview(&key, &thumbnail).await {
                    Ok(()) => {
                        tracing::debug!(target: LOG, "uploaded the stream's preview");
                        return;
                    }
                    Err(error) => {
                        tracing::warn!(
                            target: LOG,
                            error = format!("{error:#}"),
                            attempt,
                            "could not upload the stream's preview"
                        );
                    }
                }
            }
        }));
    }

    /// Ends the stream on Discord, and the worker with it.
    pub(super) fn stop(self, discord: &Discord, state: &mut State) {
        if let Some(preview) = &self.preview {
            preview.abort();
        }
        if let Some(key) = &self.key {
            discord.end_stream(key);
        }
        drop(self.worker);
        state.sharing = None;
    }

    /// Whether this is the stream with `key`.
    pub(super) fn is(share: Option<&Self>, key: &str) -> bool {
        share.is_some_and(|share| share.key.as_deref() == Some(key))
    }
}

/// The next report from the share's worker, or never without a share.
pub(super) async fn next_report(share: &mut Option<Share>) -> Option<Report> {
    match share {
        Some(share) => share.reports.recv().await,
        None => std::future::pending().await,
    }
}

/// Asking Discord to start the stream, once frames flow.
pub(super) type Starting = Option<Pin<Box<dyn Future<Output = Result<StreamServer>>>>>;

/// Discord's answer to going live, or never while it isn't asked.
pub(super) async fn started(starting: &mut Starting) -> Result<StreamServer> {
    match starting {
        Some(starting) => starting.await,
        None => std::future::pending().await,
    }
}

impl CallSession<'_> {
    pub(super) fn stream_audio(&mut self, audio: StreamAudio) {
        self.state.share_audio(audio.clone());
        Chosen::write(self.remembered, self.state);
        if let Some(going) = self.share.as_mut()
            && let Err(error) = going.worker.tell(&stream_worker::Control::Audio(audio))
        {
            self.state.error = Some(format!("Could not change stream audio: {error:#}"));
        }
    }

    /// Changes the live stream's resolution or frame rate: false for one it
    /// can't have, which changes nothing.
    pub(super) fn stream_quality(&mut self, command: Command) -> bool {
        let state = &mut *self.state;
        if let (Some(going), Some(sharing)) = (&mut self.share, &mut state.sharing)
            && sharing.phase == SharePhase::Live
        {
            let (resolution, fps) = match command {
                Command::StreamResolution(resolution)
                    if resolution == Resolution::Source
                        || sharing
                            .source_size
                            .is_none_or(|(_, height)| resolution.bounds().1 <= height) =>
                {
                    (resolution, state.quality.fps)
                }
                Command::StreamFps(fps) if StreamQuality::FRAME_RATES.contains(&fps) => {
                    (sharing.resolution, fps)
                }
                _ => return false,
            };
            if (resolution, fps) != (sharing.resolution, state.quality.fps) {
                match going
                    .worker
                    .tell(&stream_worker::Control::Quality { resolution, fps })
                {
                    Ok(()) => {
                        if matches!(command, Command::StreamResolution(_)) {
                            state.quality.resolution = resolution;
                        }
                        sharing.resolution = resolution;
                        state.quality.fps = fps;
                        Chosen::write(self.remembered, state);
                    }
                    Err(error) => {
                        state.error = Some(format!("Could not change stream quality: {error:#}"));
                    }
                }
            }
        }
        true
    }

    pub(super) fn go_live(&mut self, quality: StreamQuality, effective_resolution: Resolution) {
        if self.share.is_none() {
            self.state.quality = quality;
            Chosen::write(self.remembered, self.state);
            match Share::start(
                self.state,
                StreamQuality {
                    resolution: effective_resolution,
                    ..quality
                },
            ) {
                Ok(started) => {
                    self.share = Some(started);
                    self.state.error = None;
                }
                Err(error) => {
                    self.state.error = Some(said(
                        &format!("{error:#}"),
                        "Could not share your screen.",
                        "Could not share your screen.",
                    ));
                }
            }
        }
    }

    pub(super) fn switch_live(&mut self) {
        let choosing = self
            .state
            .sharing
            .as_ref()
            .is_none_or(|sharing| sharing.phase == SharePhase::Choosing);
        if let Some(going) = self.share.as_mut()
            && !choosing
            && let Err(error) = going.worker.switch(stream_worker::Source::Screen)
        {
            tracing::warn!(target: LOG, error = format!("{error:#}"), "could not switch what's shared");
        }
    }

    pub(super) fn stop_live(&mut self) {
        if let Some(stopped) = self.share.take() {
            stopped.stop(self.discord, self.state);
        }
        self.starting = None;
    }

    /// What the share's worker reported.
    pub(super) fn on_report(&mut self, report: Option<Report>) {
        match report {
            Some(Report::AudioError(error) | Report::NotSwitched(error)) => {
                self.state.error = Some(error);
            }
            Some(Report::GpuEncodingFallback { active }) => {
                if let Some(sharing) = self.state.sharing.as_mut() {
                    sharing.gpu_encoding_fallback = active;
                }
            }
            Some(Report::Ready) => {
                if let Some(sharing) = &self.state.sharing {
                    sharing.frames.unlink();
                }
            }
            Some(Report::SourceTitle(title)) => {
                if let Some(sharing) = &mut self.state.sharing {
                    sharing.source_title = Some(title.into());
                }
            }
            Some(Report::SourceSize { width, height }) => {
                if let Some(sharing) = &mut self.state.sharing {
                    sharing.source_size = Some((width, height));
                }
            }
            Some(Report::Sharing { .. }) => {
                if let Some(sharing) = self.state.sharing.as_mut()
                    && sharing.phase == SharePhase::Choosing
                {
                    sharing.phase = SharePhase::Starting;
                    if let Some(going) = self.share.as_mut() {
                        going.key = Some(stream::key(self.guild, &self.channel, &self.me));
                    }
                    let (discord, guild, channel) = (
                        self.discord.clone(),
                        self.guild.to_owned(),
                        self.channel.clone(),
                    );
                    self.starting =
                        Some(Box::pin(
                            async move { discord.go_live(&guild, &channel).await },
                        ));
                }
            }
            Some(Report::Streaming) => {
                if let Some(sharing) = self.state.sharing.as_mut() {
                    sharing.phase = SharePhase::Live;
                }
            }
            Some(Report::Preview { thumbnail }) => {
                if let Some(going) = self.share.as_mut() {
                    going.show_preview(self.discord, thumbnail);
                }
            }
            // For the call's details, which read it when they show; nothing
            // else changed.
            Some(Report::Sending(stats)) => {
                *self
                    .sending
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                    Some((std::time::Instant::now(), stats));
                return;
            }
            // Only a video's worker, or a watching one, reports these.
            Some(
                Report::Engines(_)
                | Report::Decodes(_)
                | Report::Receiving(_)
                | Report::Undecodable
                | Report::Opened { .. }
                | Report::Needs { .. }
                | Report::Finished
                | Report::Played { .. }
                | Report::Screen { .. },
            ) => {}
            Some(Report::Ended { error }) => {
                self.stop_live();
                self.state.error = error.map(|error| {
                    said(&error, "Screen sharing stopped.", "Screen sharing stopped.")
                });
            }
            // The reports end with Ended, so this is a worker gone quietly.
            None => self.stop_live(),
        }
        self.send_state();
    }

    /// Discord's answer to going live.
    pub(super) fn on_started(&mut self, result: Result<StreamServer>) {
        self.starting = None;
        match result {
            // The worker sends the video there, then reports it streaming.
            Ok(server) => self.send_stream(&server),
            Err(error) => {
                tracing::warn!(
                    target: LOG,
                    error = format!("{error:#}"),
                    kind = kind(self.guild),
                    "could not start the stream"
                );
                if let Some(stopped) = self.share.take() {
                    stopped.stop(self.discord, self.state);
                }
                self.state.error = Some(said(
                    &error.to_string(),
                    "Could not share your screen.",
                    "Could not share your screen.",
                ));
            }
        }
        self.send_state();
    }

    /// Has the share's worker send the stream to `server`, or stops sharing
    /// if it can't.
    fn send_stream(&mut self, server: &StreamServer) {
        if let Some(going) = self.share.as_mut()
            && let Err(error) = going.worker.send(server)
            && let Some(stopped) = self.share.take()
        {
            stopped.stop(self.discord, self.state);
            self.state.error = Some(said(
                &error.to_string(),
                "Screen sharing stopped.",
                "Screen sharing stopped.",
            ));
        }
    }

    /// Who watches this account's stream, or one it watches.
    pub(super) fn on_stream_updated(&mut self, stream_key: &str, viewers: Vec<String>) {
        let shown = if Share::is(self.share.as_ref(), stream_key) {
            self.state
                .sharing
                .as_mut()
                .map(|sharing| &mut sharing.viewers)
        } else if let Some(watch) = self.watches.iter().find(|watch| watch.key == stream_key) {
            watch
                .shown(self.state)
                .map(|watching| &mut watching.viewers)
        } else {
            None
        };
        if let Some(shown) = shown
            && *shown != viewers
        {
            *shown = viewers;
            self.send_state();
        }
    }

    /// The streamer stopped, or Discord ended watching.
    pub(super) fn on_stream_ended(&mut self, stream_key: &str, reason: Option<&str>) {
        if let Some(at) = self
            .watches
            .iter()
            .position(|watch| watch.key == stream_key)
        {
            self.watches.remove(at).stop(self.discord, self.state);
            self.send_state();
        }
        if Share::is(self.share.as_ref(), stream_key)
            && let Some(stopped) = self.share.take()
        {
            stopped.stop(self.discord, self.state);
            if reason != Some("user_requested") {
                self.state.error = Some("Discord ended your stream.".into());
            }
            self.send_state();
        }
    }

    /// Discord moved a stream this account shares or watches to another
    /// server.
    pub(super) fn on_stream_moved(&mut self, next: &StreamServer) {
        if self.starting.is_none() && Share::is(self.share.as_ref(), &next.stream_key) {
            self.send_stream(next);
        }
        self.watch_moved(next);
        self.send_state();
    }
}
