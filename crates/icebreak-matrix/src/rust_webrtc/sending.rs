//! Publishing the program's camera or screen share: the encoded frames of
//! the [`EncodedVideoSource`] in [`VideoSources`] go to `icebreak-livekit`'s
//! video track, and what the track's receivers ask (a keyframe, which
//! layers anyone watches) goes back to the source.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use icebreak_livekit::{
    LocalVideoTrack, Room, TrackSource, VideoCodec as SentCodec, VideoLayer as SentLayer,
    VideoPublishOptions, VideoRequest, VideoRequests,
};
use matrix_rtc_media::{LocalTrackHandle, MediaStreamKind, PublishOptions, TransportError};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::video::{EncodedFrame, EncodedVideoSource, VideoCodec, VideoLayer, VideoSources};

/// Frames on their way from the encoder to the track: a few, so a stalled
/// network drops pictures rather than queueing them.
const FRAMES_WAITING: usize = 8;

/// Publishes the source [`VideoSources`] holds for `options.kind`.
pub(super) async fn publish(
    room: &Room,
    sources: &VideoSources,
    options: &PublishOptions,
) -> Result<Arc<dyn LocalTrackHandle>, TransportError> {
    let (name, kind) = match options.kind {
        MediaStreamKind::Camera => ("camera", TrackSource::Camera),
        _ => ("screen_share", TrackSource::ScreenShare),
    };
    let source = sources
        .get(options.kind)
        .ok_or_else(|| TransportError::Unsupported(format!("no {:?} to send", options.kind)))?;
    let codec = match source.codec() {
        VideoCodec::H264 => SentCodec::H264,
        VideoCodec::H265 => SentCodec::H265,
        VideoCodec::Av1 => SentCodec::Av1,
        VideoCodec::Vp9 => return Err(TransportError::Unsupported("sending VP9".to_owned())),
    };
    let layers = source
        .layers()
        .iter()
        .map(
            |&VideoLayer {
                 width,
                 height,
                 max_bitrate,
             }| SentLayer {
                width,
                height,
                max_bitrate,
            },
        )
        .collect();
    let (track, requests) = room
        .publish_video(VideoPublishOptions {
            name: name.to_owned(),
            source: kind,
            codec,
            layers,
            muted: options.muted,
        })
        .await
        .map_err(|error| TransportError::Closed(error.to_string()))?;
    let (frames, received) = mpsc::channel(FRAMES_WAITING);
    source.start(frames);
    let pump = tokio::spawn(pump(track.clone(), Arc::clone(&source), received, requests));
    Ok(Arc::new(RustLocalVideo {
        kind: options.kind,
        track,
        source,
        pump,
    }))
}

/// Moves the source's frames into the track, and the track's requests to
/// the source, until either ends.
async fn pump(
    track: LocalVideoTrack,
    source: Arc<dyn EncodedVideoSource>,
    mut frames: mpsc::Receiver<EncodedFrame>,
    mut requests: VideoRequests,
) {
    let ceilings: Vec<u32> = track
        .layers()
        .iter()
        .map(|layer| layer.max_bitrate)
        .collect();
    loop {
        tokio::select! {
            frame = frames.recv() => {
                let Some(frame) = frame else { break };
                let at = rtp_time(frame.capture_time);
                if track.send(usize::from(frame.layer), frame.data, at).is_err() {
                    break;
                }
            }
            request = requests.recv() => match request {
                Some(VideoRequest::Keyframe { layer }) => {
                    source.request_keyframe(u8::try_from(layer).unwrap_or(u8::MAX));
                }
                Some(VideoRequest::Layers(wanted)) => {
                    for (layer, (&wanted, &ceiling)) in wanted.iter().zip(&ceilings).enumerate() {
                        let layer = u8::try_from(layer).unwrap_or(u8::MAX);
                        source.set_layer_bitrate(layer, wanted.then_some(ceiling));
                    }
                }
                None => break,
            },
        }
    }
}

/// A capture time as RTP time: 90 kHz, wrapping as RTP's does.
fn rtp_time(capture_time: Duration) -> u32 {
    (capture_time.as_micros() * 90 / 1000) as u32
}

/// A published camera or screen share.
struct RustLocalVideo {
    kind: MediaStreamKind,
    track: LocalVideoTrack,
    source: Arc<dyn EncodedVideoSource>,
    pump: JoinHandle<()>,
}

#[async_trait]
impl LocalTrackHandle for RustLocalVideo {
    fn kind(&self) -> MediaStreamKind {
        self.kind
    }

    fn set_muted(&self, muted: bool) -> Result<(), TransportError> {
        self.track.set_muted(muted);
        Ok(())
    }

    async fn unpublish(&self) -> Result<(), TransportError> {
        self.pump.abort();
        self.source.stop();
        self.track
            .unpublish()
            .await
            .map_err(|error| TransportError::Closed(error.to_string()))
    }
}

impl Drop for RustLocalVideo {
    fn drop(&mut self) {
        self.pump.abort();
        self.source.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_times_count_ninety_kilohertz() {
        assert_eq!(rtp_time(Duration::from_millis(1000)), 90_000);
        assert_eq!(rtp_time(Duration::from_micros(33_333)), 2999);
    }
}
