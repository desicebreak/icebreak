//! Decode Matrix cameras and shares on the GPU that Rune uses. VA-API
//! exports DMA-BUFs over a socket pair without copying pixels to the CPU.
//! Cameras allow software decoding for small tiles. Screen shares allow
//! software decoding only for VP8 on Linux.

use std::sync::atomic::{AtomicBool, Ordering};

use icebreak_discord_voice_net::rtp::{Codec, Orientation};
use icebreak_livekit::{EncodedFrame, RemoteVideoTrack, VideoCodec};
use icebreak_media::stream_worker::GpuWatch;
use icebreak_model::frames::Frames;
use tokio::sync::{
    Notify,
    broadcast::{Receiver, error::RecvError},
};

/// If the GPU lacks the codec, hand the first frame and the subscription
/// to the CPU decoder when allowed. Otherwise notify the window that the
/// track cannot be decoded.
pub(crate) fn show(
    track: &RemoteVideoTrack,
    frames: &Frames,
    (showing, undecodable): (&AtomicBool, &AtomicBool),
    shown: &Notify,
    (cpu_takes, cpu): (
        fn(Codec) -> bool,
        impl FnOnce(&RemoteVideoTrack, Receiver<EncodedFrame>, EncodedFrame),
    ),
) {
    let cannot = || {
        undecodable.store(true, Ordering::Relaxed);
        shown.notify_one();
    };
    let mut gpu = GpuWatch::for_window(frames);
    if gpu.is_none() {
        tracing::warn!("no GPU here decodes video");
    }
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
        let Some(gpu) = gpu.as_mut().filter(|gpu| gpu.takes(codec)) else {
            if cpu_takes(codec) {
                tracing::info!(?codec, "the CPU decodes a video no GPU here does");
                cpu(track, received, frame);
            } else {
                tracing::warn!(?codec, "nothing here decodes this video");
                cannot();
            }
            return;
        };
        if !started {
            if !frame.keyframe {
                track.request_keyframe();
                continue;
            }
            started = true;
        }
        let first = !showing.load(Ordering::Relaxed);
        let show = first || !gpu.unseen();
        match gpu.decode(codec, &frame.data, Orientation::default(), show) {
            Ok(Some((width, height))) => {
                if first {
                    tracing::info!(
                        width,
                        height,
                        engine = gpu.engine(),
                        "showing a received video"
                    );
                    showing.store(true, Ordering::Relaxed);
                    shown.notify_one();
                }
            }
            Ok(None) => {}
            Err(error) if GpuWatch::unsupported(&error) => {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "a received video doesn't decode here"
                );
                cannot();
                return;
            }
            Err(error) => {
                tracing::debug!(
                    error = format!("{error:#}"),
                    "a received video's frame didn't decode"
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
        VideoCodec::Vp8 => Codec::Vp8,
    }
}
