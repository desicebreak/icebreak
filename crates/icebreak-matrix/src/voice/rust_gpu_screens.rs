//! A watched screen share decoded on the GPU the window draws on, on
//! Linux, as Discord's streams are (`icebreak_media::stream_worker::GpuWatch`):
//! VA-API decodes each frame into a DMA-BUF the window shows as it is, over
//! a socket pair the share's [`Frames`] keeps the window's end of. Nothing
//! is scaled or copied on the CPU.

use std::sync::atomic::{AtomicBool, Ordering};

use icebreak_discord_voice_net::rtp::{Codec, Orientation};
use icebreak_livekit::{RemoteVideoTrack, VideoCodec};
use icebreak_media::stream_worker::GpuWatch;
use icebreak_model::frames::Frames;
use tokio::sync::{Notify, broadcast::error::RecvError};

/// Decodes `track` on the GPU until its frames end. Where the window's GPU
/// decodes none of the codecs, or from a frame on that it can't decode,
/// nothing here does, as on Linux video decodes only on the GPU: the share
/// is `undecodable` and the window says so.
pub(crate) fn show(
    track: &RemoteVideoTrack,
    frames: &Frames,
    (showing, undecodable): (&AtomicBool, &AtomicBool),
    shown: &Notify,
) {
    let cannot = || {
        undecodable.store(true, Ordering::Relaxed);
        shown.notify_one();
    };
    let Some(mut gpu) = GpuWatch::for_window(frames) else {
        tracing::warn!("no GPU here decodes video: a screen share shows only its sound");
        cannot();
        return;
    };
    let mut received = track.frames();
    // Until a keyframe starts the picture.
    let mut started = false;
    loop {
        let frame = match received.blocking_recv() {
            Ok(frame) => frame,
            Err(RecvError::Lagged(_)) => {
                started = false;
                track.request_keyframe();
                continue;
            }
            Err(RecvError::Closed) => return,
        };
        let codec = codec(frame.codec);
        if !gpu.takes(codec) {
            tracing::warn!(?codec, "nothing here decodes a screen share's video");
            cannot();
            return;
        }
        if !started {
            if !frame.keyframe {
                track.request_keyframe();
                continue;
            }
            started = true;
        }
        let first = !showing.load(Ordering::Relaxed);
        match gpu.decode(
            codec,
            &frame.data,
            Orientation::default(),
            first || !gpu.unseen(),
        ) {
            Ok(Some((width, height))) => {
                if first {
                    tracing::info!(
                        width,
                        height,
                        engine = gpu.engine(),
                        "showing a screen share"
                    );
                    showing.store(true, Ordering::Relaxed);
                    shown.notify_one();
                }
            }
            Ok(None) => {}
            Err(error) => {
                tracing::debug!(
                    error = format!("{error:#}"),
                    "a screen share's frame didn't decode"
                );
                started = false;
                track.request_keyframe();
            }
        }
    }
}

fn codec(codec: VideoCodec) -> Codec {
    match codec {
        VideoCodec::H264 => Codec::H264,
        VideoCodec::H265 => Codec::H265,
        VideoCodec::Av1 => Codec::Av1,
    }
}
