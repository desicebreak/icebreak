//! The engine's tracks as matrix-rust-rtc's track handles.

use async_trait::async_trait;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use icebreak_livekit::{LocalAudioTrack, RemoteAudioTrack};
use matrix_rtc_media::{
    AudioFrame, LocalTrackHandle, MediaStreamKind, ReceiveStats, RemoteTrackHandle, TransportError,
};
use tokio::sync::broadcast::error::RecvError;

pub(super) struct RustLocalTrack {
    kind: MediaStreamKind,
    track: LocalAudioTrack,
}

impl RustLocalTrack {
    pub(super) fn new(kind: MediaStreamKind, track: LocalAudioTrack) -> Self {
        Self { kind, track }
    }
}

#[async_trait]
impl LocalTrackHandle for RustLocalTrack {
    fn kind(&self) -> MediaStreamKind {
        self.kind
    }

    fn set_muted(&self, muted: bool) -> Result<(), TransportError> {
        self.track.set_muted(muted);
        Ok(())
    }

    async fn unpublish(&self) -> Result<(), TransportError> {
        self.track
            .unpublish()
            .await
            .map_err(|error| TransportError::Closed(error.to_string()))
    }

    async fn capture_audio(&self, frame: AudioFrame) -> Result<(), TransportError> {
        let channels = u16::try_from(frame.num_channels)
            .map_err(|_| TransportError::Unsupported(format!("{} channels", frame.num_channels)))?;
        self.track
            .capture(&frame.data, frame.sample_rate, channels)
            .await
            .map_err(|error| TransportError::Closed(error.to_string()))
    }
}

pub(super) struct RustRemoteTrack {
    kind: MediaStreamKind,
    track: RemoteAudioTrack,
}

impl RustRemoteTrack {
    pub(super) fn new(kind: MediaStreamKind, track: RemoteAudioTrack) -> Self {
        Self { kind, track }
    }
}

#[async_trait]
impl RemoteTrackHandle for RustRemoteTrack {
    fn kind(&self) -> MediaStreamKind {
        self.kind
    }

    fn audio_frames(&self) -> Option<BoxStream<'static, AudioFrame>> {
        let frames = futures_util::stream::unfold(self.track.frames(), |mut frames| async move {
            loop {
                match frames.recv().await {
                    Ok(frame) => {
                        let channels = u32::from(frame.channels.max(1));
                        // The trait's frames own their samples: one copy per
                        // listener, out of the engine's shared buffer.
                        let audio = AudioFrame {
                            samples_per_channel: frame.samples.len() as u32 / channels,
                            data: frame.samples.to_vec(),
                            sample_rate: frame.sample_rate,
                            num_channels: channels,
                        };
                        return Some((audio, frames));
                    }
                    // A slow listener skips what it missed, as live audio must.
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return None,
                }
            }
        });
        Some(frames.boxed())
    }

    async fn receive_stats(&self) -> Option<ReceiveStats> {
        Some(ReceiveStats {
            packets_received: self.track.packets_received(),
            ..ReceiveStats::default()
        })
    }
}
