//! This account's camera on the pure-Rust engine. Each picture goes to the
//! self-view, mirrored, and is encoded on the camera's thread into its
//! simulcast layers (`rust_simulcast`), which the transport publishes as
//! the camera track once the camera has opened, at the size its first
//! picture came at. Turning the camera off mutes the track and closes the
//! camera, rather than unpublishing it, as the libwebrtc engine and Element
//! do: turning it on again unmutes it. A camera of another size needs other
//! layers, which a published track can't change, so it's published anew:
//! the old layers take no pictures of the new size meanwhile.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Result, anyhow};
use icebreak_media::camera::{self, Camera};
use icebreak_model::picture::{Feed, I420};
use icebreak_model::voice::{CameraPhase, State};
use matrix_rtc_livekit::Call;
use matrix_rtc_media::{LocalTrackHandle, MediaStreamKind, PublishOptions, VideoSourceConfig};

use super::rust_simulcast::{Layered, Simulcast, camera_layers};
use crate::rust_webrtc::video::VideoSources;

/// Where the camera track goes: the call, or a test's room.
pub(crate) trait Publishes {
    fn publish_track(
        &self,
        options: PublishOptions,
    ) -> impl Future<Output = Result<Arc<dyn LocalTrackHandle>>> + Send;
}

impl Publishes for Call {
    async fn publish_track(&self, options: PublishOptions) -> Result<Arc<dyn LocalTrackHandle>> {
        Ok(self.publish(options).await?)
    }
}

pub(crate) struct Filming {
    /// What the self-view shows.
    pub feed: Feed,
    camera: Option<Camera>,
    /// What the camera's pictures are encoded into, once published.
    source: Arc<Mutex<Option<Arc<Layered>>>>,
    /// The size of the camera's last picture.
    size: Arc<Mutex<(u32, u32)>>,
    sources: VideoSources,
    /// The camera track, once published.
    track: Option<Arc<dyn LocalTrackHandle>>,
    /// The capture clock's start, the same across cameras.
    started: Instant,
}

impl Filming {
    /// A camera, which publishes from `sources` once it films.
    pub(crate) fn new(sources: &VideoSources) -> Self {
        Self {
            feed: Feed::new(),
            camera: None,
            source: Arc::default(),
            size: Arc::new(Mutex::new((camera::WIDTH, camera::HEIGHT))),
            sources: sources.clone(),
            track: None,
            started: Instant::now(),
        }
    }

    /// Opens the camera `id`, or the first, off the call's loop, once the
    /// one filming has closed: one camera at a time. It resolves with the
    /// camera once its first picture has come, for [`Self::opened`].
    pub fn open(&mut self, id: Option<&str>) -> impl Future<Output = Result<Camera>> + use<> {
        Camera::start(self.camera.take(), id.map(str::to_owned), self.sink())
    }

    /// Keeps the camera [`Self::open`] opened, and sends the track.
    pub async fn opened(&mut self, call: &impl Publishes, camera: Camera) -> Result<()> {
        self.camera = Some(camera);
        self.send(call).await
    }

    /// Sends the camera's track at the size of its last picture: published
    /// the first time, unmuted after, and published anew at another size.
    pub(crate) async fn send(&mut self, call: &impl Publishes) -> Result<()> {
        let (width, height) = *lock(&self.size);
        let published = lock(&self.source).as_ref().map(|source| source.size());
        if let Some(track) = &self.track {
            if published == Some((width, height)) {
                let _ = track.set_muted(false);
                return Ok(());
            }
            tracing::debug!(
                width,
                height,
                "the camera's size changed; publishing it anew"
            );
            let _ = track.unpublish().await;
            self.track = None;
        }
        let source = Layered::new(camera_layers(width, height));
        self.sources.set(MediaStreamKind::Camera, source.clone());
        *lock(&self.source) = Some(source);
        let track = call
            .publish_track(PublishOptions::camera(VideoSourceConfig { width, height }))
            .await
            .map_err(|_| {
                anyhow!("Could not send your camera. Check your connection and try again.")
            })?;
        self.track = Some(track);
        Ok(())
    }

    /// Closes the camera, mutes the track, and lets the self-view's buffers
    /// go.
    pub fn pause(&mut self) {
        if let Some(track) = &self.track {
            let _ = track.set_muted(true);
        }
        self.camera = None;
        self.feed.release();
    }

    /// Closes the camera and takes the track out of the call.
    pub async fn stop(mut self) {
        self.camera = None;
        if let Some(track) = self.track.take() {
            let _ = track.unpublish().await;
        }
        self.sources.remove(MediaStreamKind::Camera);
    }

    /// Shows the self-view in this account's tile while the camera is on.
    pub fn show(&self, state: &mut State) {
        let filming = state.camera_phase != CameraPhase::Off;
        if let Some(local) = state.participants.iter_mut().find(|person| person.local) {
            local.video = filming.then(|| self.feed.clone());
        }
    }

    /// Where a camera's pictures go: mirrored into the self-view, and
    /// encoded into the track's layers when they're the layers' size.
    pub(crate) fn sink(&self) -> camera::Sink {
        let mut view = self.feed.mirrored_sink();
        let (source, size, started) = (self.source.clone(), self.size.clone(), self.started);
        let mut layers: Option<Simulcast> = None;
        Box::new(move |picture: &I420<'_>| {
            view(picture);
            *lock(&size) = (picture.width, picture.height);
            let published = lock(&source).clone();
            let current = layers.as_ref().map(Simulcast::source);
            let same = match (&published, current) {
                (Some(published), Some(current)) => Arc::ptr_eq(published, current),
                (published, current) => published.is_none() && current.is_none(),
            };
            if !same {
                layers = published.map(|source| Simulcast::new(source, camera::FPS, started));
            }
            if let Some(layers) = &mut layers
                && layers.source().size() == (picture.width, picture.height)
            {
                layers.encode(picture);
            }
        })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
