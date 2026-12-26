//! Sharing this account's screen in a call on the pure-Rust engine, on
//! Linux: the screen or window the portal's dialog picks, encoded to H264
//! on a GPU as Discord's share is (`icebreak_media::call_share`), and
//! published as the call's screen share once its first picture comes: one
//! layer the size the pictures are sent at, with LiveKit's bitrate for a
//! screen that size and rate. Nothing is encoded for the call while no one
//! watches. A picture of another size, as a window resized, needs another
//! layer, which a published track can't change, so the share is published
//! anew, as the camera is. The window previews what's shared, on the GPU
//! where it imports the pictures.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use icebreak_media::call_share::{CallShare, Destination, Event, Pick, Quality, Wanted};
use icebreak_media::voice_devices::Chosen;
use icebreak_model::voice::{
    Command, Resolution, SharePhase, Sharing as Shown, State, StreamQuality, said,
};
use matrix_rtc_media::{LocalTrackHandle, MediaStreamKind, PublishOptions, VideoSourceConfig};
use tokio::sync::mpsc;

use super::rust_filming::Publishes;
use super::rust_simulcast::Layered;
use crate::rust_webrtc::video::{EncodedFrame, VideoCodec, VideoLayer, VideoSources};

/// The call carries this account's screen share.
pub(super) const CAN_SHARE: bool = true;

/// LiveKit's bitrate for a screen share at 30 frames a second as tall as
/// this or taller, as its clients' presets have it.
const BITRATES: [(u32, u32); 3] = [(1080, 5_000_000), (720, 2_000_000), (0, 1_000_000)];

/// This account's screen share, while it's live.
pub(crate) struct Sharing {
    share: Option<(CallShare, mpsc::UnboundedReceiver<Event>)>,
    /// What the share's pictures are encoded into, once published.
    source: Arc<Mutex<Option<Arc<Layered>>>>,
    track: Option<Arc<dyn LocalTrackHandle>>,
    sources: VideoSources,
    /// The capture clock's start.
    started: Instant,
}

impl Sharing {
    pub(crate) fn new(sources: &VideoSources) -> Self {
        Self {
            share: None,
            source: Arc::default(),
            track: None,
            sources: sources.clone(),
            started: Instant::now(),
        }
    }

    /// Starts sharing what the portal's dialog picks, at `quality` but as
    /// large as `resolution`; the call hears of it once it shows.
    pub(super) fn go_live(
        &mut self,
        state: &mut State,
        chosen: (StreamQuality, Resolution),
        remembered: Option<&std::path::Path>,
    ) {
        let cursor = !icebreak_media::stream_worker::hides_cursor();
        self.start(state, chosen, Pick::chosen(cursor), remembered);
    }

    /// Starts sharing what `pick` picks, as [`Self::go_live`].
    pub(crate) fn start(
        &mut self,
        state: &mut State,
        (quality, resolution): (StreamQuality, Resolution),
        pick: Pick,
        remembered: Option<&std::path::Path>,
    ) {
        if self.share.is_some() {
            return;
        }
        state.quality = quality;
        Chosen::write(remembered, state);
        let outgoing = Outgoing {
            source: self.source.clone(),
            started: self.started,
        };
        let wanted = Quality {
            bounds: resolution.bounds(),
            fps: quality.fps,
        };
        match CallShare::start(wanted, pick, outgoing) {
            Ok((share, frames, events)) => {
                self.share = Some((share, events));
                state.error = None;
                state.sharing = Some(Shown {
                    phase: SharePhase::Choosing,
                    resolution,
                    source_size: None,
                    source_title: None,
                    gpu_encoding_fallback: false,
                    frames: Arc::new(frames),
                    viewers: vec![],
                });
            }
            Err(error) => state.error = Some(failed(&format!("{error:#}"))),
        }
    }

    /// What the share tells the call next, or never without one.
    pub(crate) async fn next(&mut self) -> Event {
        match &mut self.share {
            Some((_, events)) => events.recv().await.unwrap_or(Event::Ended(None)),
            None => std::future::pending().await,
        }
    }

    /// Publishes the share at the size its pictures come at, or ends it.
    pub(crate) async fn on(&mut self, call: &impl Publishes, state: &mut State, event: Event) {
        let (sent, source) = match event {
            Event::Size { sent, source } => (sent, source),
            Event::NotSwitched(error) => {
                state.error = Some(failed(&error));
                return;
            }
            Event::Ended(error) => {
                self.stop(state).await;
                state.error = error.as_deref().map(failed);
                return;
            }
        };
        if let Some(shown) = &mut state.sharing {
            shown.source_size = Some(source);
            if shown.phase == SharePhase::Choosing {
                shown.phase = SharePhase::Starting;
            }
        }
        if let Err(error) = self.publish(call, sent, state.quality.fps).await {
            tracing::warn!(
                error = format!("{error:#}"),
                "could not publish the screen share"
            );
            self.stop(state).await;
            state.error =
                Some("Could not share your screen. Check your connection and try again.".into());
            return;
        }
        if let Some(shown) = &mut state.sharing {
            shown.phase = SharePhase::Live;
        }
    }

    /// Publishes the share's one layer, `size` large, in place of one of
    /// another size.
    async fn publish(
        &mut self,
        call: &impl Publishes,
        size: (u32, u32),
        fps: u32,
    ) -> anyhow::Result<()> {
        let published = lock(&self.source).as_ref().map(|source| source.size());
        if published == Some(size) {
            return Ok(());
        }
        if let Some(track) = self.track.take() {
            tracing::debug!(?size, "the share's size changed; publishing it anew");
            let _ = track.unpublish().await;
        }
        let source = Layered::new(vec![layer(size, fps)]);
        self.sources
            .set(MediaStreamKind::ScreenShare, source.clone());
        *lock(&self.source) = Some(source);
        let (width, height) = size;
        let options = PublishOptions::screen_share(VideoSourceConfig { width, height });
        self.track = Some(call.publish_track(options).await?);
        Ok(())
    }

    /// Changes the share's size or rate: false for one it can't have,
    /// which changes nothing.
    pub(super) fn quality(
        &self,
        state: &mut State,
        command: &Command,
        remembered: Option<&std::path::Path>,
    ) -> bool {
        let (Some((share, _)), Some(shown)) = (&self.share, &mut state.sharing) else {
            return true;
        };
        if shown.phase != SharePhase::Live {
            return true;
        }
        let (resolution, fps) = match *command {
            Command::StreamResolution(resolution)
                if resolution == Resolution::Source
                    || shown
                        .source_size
                        .is_none_or(|(_, height)| resolution.bounds().1 <= height) =>
            {
                state.quality.resolution = resolution;
                (resolution, state.quality.fps)
            }
            Command::StreamFps(fps) if StreamQuality::FRAME_RATES.contains(&fps) => {
                (shown.resolution, fps)
            }
            _ => return false,
        };
        shown.resolution = resolution;
        state.quality.fps = fps;
        share.set_quality(Quality {
            bounds: resolution.bounds(),
            fps,
        });
        Chosen::write(remembered, state);
        true
    }

    /// Asks the portal's dialog for what to share in place of what is,
    /// once live.
    pub(super) fn switch(&self, state: &State) {
        let live = state
            .sharing
            .as_ref()
            .is_some_and(|shown| shown.phase != SharePhase::Choosing);
        if let Some((share, _)) = &self.share
            && live
        {
            share.switch();
        }
    }

    /// Ends the share and takes it out of the call.
    pub(crate) async fn stop(&mut self, state: &mut State) {
        self.share = None;
        *lock(&self.source) = None;
        if let Some(track) = self.track.take() {
            let _ = track.unpublish().await;
        }
        self.sources.remove(MediaStreamKind::ScreenShare);
        state.sharing = None;
    }

    /// Marks this account's tile live while its share is.
    pub(super) fn show(state: &mut State) {
        let live = state
            .sharing
            .as_ref()
            .is_some_and(|shown| shown.phase == SharePhase::Live);
        if let Some(local) = state.participants.iter_mut().find(|person| person.local) {
            local.streaming = live;
        }
    }
}

/// The share's one layer, `size` large: LiveKit's bitrate for a screen that
/// tall, for `fps`.
fn layer((width, height): (u32, u32), fps: u32) -> VideoLayer {
    let at_30 = BITRATES
        .iter()
        .find(|&&(rows, _)| height >= rows)
        .map_or(BITRATES[2].1, |&(_, bitrate)| bitrate);
    let max_bitrate = (u64::from(at_30) * u64::from(fps.clamp(5, 60)) / 30) as u32;
    VideoLayer {
        width,
        height,
        max_bitrate: max_bitrate.max(300_000),
    }
}

fn failed(error: &str) -> String {
    said(
        error,
        "Could not share your screen.",
        "Could not share your screen.",
    )
}

/// Where the share's thread sends its frames: the published layer, while
/// someone watches.
struct Outgoing {
    source: Arc<Mutex<Option<Arc<Layered>>>>,
    started: Instant,
}

impl Destination for Outgoing {
    fn wanted(&mut self, size: (u32, u32)) -> Option<Wanted> {
        let source = lock(&self.source).clone()?;
        if source.size() != size || source.paused(0) || source.sender().is_none() {
            return None;
        }
        let (_, kbps) = source.aimed().next()?;
        Some(Wanted {
            keyframe: source.take_keyframe(0),
            kbps,
        })
    }

    fn send(&mut self, data: &[u8], keyframe: bool, captured: Instant) {
        let Some(source) = lock(&self.source).clone() else {
            return;
        };
        let sent = source.sender().map(|frames| {
            frames.try_send(EncodedFrame {
                codec: VideoCodec::H264,
                data: Arc::from(data),
                keyframe,
                layer: 0,
                capture_time: captured.saturating_duration_since(self.started),
            })
        });
        // A frame that didn't go leaves its viewers needing a keyframe.
        if !matches!(sent, Some(Ok(()))) {
            source.want_keyframe(0);
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_has_livekits_bitrate_for_its_size() {
        assert_eq!(layer((1920, 1080), 30).max_bitrate, 5_000_000);
        assert_eq!(layer((1920, 1080), 15).max_bitrate, 2_500_000);
        assert_eq!(layer((1280, 720), 30).max_bitrate, 2_000_000);
        assert_eq!(layer((640, 360), 5).max_bitrate, 300_000);
    }
}
