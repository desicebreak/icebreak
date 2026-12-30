//! One `MediaCodec` video encoder that takes its pictures through a surface
//! the system draws on, so no pixel reaches the CPU. It stays on the thread
//! that made it; what draws on its surface may be anywhere.

use std::time::Duration;

use anyhow::{Context, Result};
use ndk::{
    media::{
        media_codec::{DequeuedOutputBufferInfoResult, MediaCodec, MediaCodecDirection},
        media_format::MediaFormat,
    },
    native_window::NativeWindow,
};

use super::{Choice, mime, probe};
use crate::VideoCodec;

/// `AMEDIACODEC_BUFFER_FLAG_KEY_FRAME` and `_CODEC_CONFIG`.
const KEY_FRAME: u32 = 1;
const CODEC_CONFIG: u32 = 2;
/// `COLOR_FormatSurface`.
const FROM_SURFACE: i32 = 0x7f00_0789;
/// Seconds between keyframes nobody asked for: a viewer asks for those it
/// needs, and each other one costs a still screen's bandwidth for nothing.
const KEYFRAMES_EVERY: i32 = 3600;
/// How long a picture stays the newest before it's encoded again, a few times
/// over, so that a screen that stopped moving sharpens.
const REPEAT_AFTER: Duration = Duration::from_millis(100);

/// What an encoder is opened with.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceSetup {
    pub codec: VideoCodec,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub kbps: u32,
    pub choice: Choice,
}

pub struct SurfaceEncoder {
    codec: MediaCodec,
    surface: NativeWindow,
    engine: String,
    /// The stream's parameter sets, which come once, before the first frame,
    /// and go before every keyframe, for the viewer who joins on it.
    config: Vec<u8>,
}

impl SurfaceEncoder {
    pub fn new(setup: &SurfaceSetup) -> Result<Self> {
        // At a constant bitrate where the encoder has one: a burst would only
        // wait at the uplink.
        Self::open(setup, true).or_else(|_| Self::open(setup, false))
    }

    fn open(setup: &SurfaceSetup, constant: bool) -> Result<Self> {
        let (codec, engine) = probe::create_encoder(setup.codec, setup.choice)?;
        let mut format = MediaFormat::new();
        format.set_str("mime", mime(setup.codec));
        for (key, value) in [
            ("width", setup.width),
            ("height", setup.height),
            ("bitrate", setup.kbps.saturating_mul(1000)),
            ("frame-rate", setup.fps),
        ] {
            format.set_i32(key, i32::try_from(value)?);
        }
        for (key, value) in [
            ("color-format", FROM_SURFACE),
            ("i-frame-interval", KEYFRAMES_EVERY),
            // A frame out for each one in, and none held back.
            ("latency", 1),
            ("max-bframes", 0),
            // Realtime.
            ("priority", 0),
            // BT.709, limited, SDR.
            ("color-standard", 1),
            ("color-range", 2),
            ("color-transfer", 3),
        ] {
            format.set_i32(key, value);
        }
        if constant {
            format.set_i32("bitrate-mode", 2);
        }
        // A screen that draws faster than the stream leaves the pictures
        // between out. Android 10 and later's; earlier ones encode them all.
        format.set_f32("max-fps-to-encoder", setup.fps as f32);
        format.set_i64(
            "repeat-previous-frame-after",
            i64::try_from(REPEAT_AFTER.as_micros())?,
        );
        codec
            .configure(&format, None, MediaCodecDirection::Encoder)
            .with_context(|| format!("{engine} did not take the video"))?;
        let surface = codec
            .create_input_surface()
            .with_context(|| format!("{engine} gave no surface"))?;
        codec
            .start()
            .with_context(|| format!("{engine} did not start"))?;
        Ok(Self {
            codec,
            surface,
            engine,
            config: vec![],
        })
    }

    /// Where the pictures to encode are drawn.
    pub fn surface(&self) -> &NativeWindow {
        &self.surface
    }

    pub fn engine(&self) -> &str {
        &self.engine
    }

    pub fn set_bitrate(&self, kbps: u32) -> Result<()> {
        let bits = i32::try_from(kbps.saturating_mul(1000)).unwrap_or(i32::MAX);
        self.set("video-bitrate", bits)
    }

    /// Makes the next picture drawn a keyframe.
    pub fn ask_keyframe(&self) -> Result<()> {
        self.set("request-sync", 0)
    }

    /// Encodes nothing drawn while `paused`: what's drawn then is lost, so
    /// the newest picture has to be drawn again after.
    pub fn pause(&self, paused: bool) -> Result<()> {
        self.set("drop-input-frames", i32::from(paused))
    }

    fn set(&self, key: &str, value: i32) -> Result<()> {
        let mut parameters = MediaFormat::new();
        parameters.set_i32(key, value);
        self.codec
            .set_parameters(parameters)
            .with_context(|| format!("{} did not take {key}", self.engine))
    }

    /// Hands `take` the next frame, waiting `wait` for one, in the parts that
    /// make it up and whether it's a keyframe. None if none came.
    pub fn next<T>(
        &mut self,
        wait: Duration,
        take: impl FnOnce([&[u8]; 2], bool) -> T,
    ) -> Result<Option<T>> {
        loop {
            match self.codec.dequeue_output_buffer(wait)? {
                DequeuedOutputBufferInfoResult::Buffer(buffer) => {
                    let info = *buffer.info();
                    let from = usize::try_from(info.offset())?;
                    let bytes = buffer
                        .buffer()
                        .get(from..from + usize::try_from(info.size())?)
                        .context("a frame past its buffer's end")?;
                    if info.flags() & CODEC_CONFIG != 0 {
                        self.config = bytes.to_vec();
                        self.codec.release_output_buffer(buffer, false)?;
                        continue;
                    }
                    if bytes.is_empty() {
                        self.codec.release_output_buffer(buffer, false)?;
                        continue;
                    }
                    let keyframe = info.flags() & KEY_FRAME != 0;
                    // Some encoders put them there themselves.
                    let leads = keyframe && !bytes.starts_with(&self.config);
                    let config: &[u8] = if leads { &self.config } else { &[] };
                    let taken = take([config, bytes], keyframe);
                    self.codec.release_output_buffer(buffer, false)?;
                    return Ok(Some(taken));
                }
                DequeuedOutputBufferInfoResult::OutputFormatChanged
                | DequeuedOutputBufferInfoResult::OutputBuffersChanged => {}
                DequeuedOutputBufferInfoResult::TryAgainLater => return Ok(None),
            }
        }
    }
}

impl Drop for SurfaceEncoder {
    /// Stopped before it's released. A stop waits for the work under way and
    /// then lets go of the surface; a release alone lets go of it first, and
    /// now and then crashes the app inside Android
    /// (`HGraphicBufferSourceWrapper::onInputBufferEmptied`).
    fn drop(&mut self) {
        if let Err(error) = self.codec.stop() {
            tracing::debug!(%error, engine = self.engine, "an encoder did not stop");
        }
    }
}
