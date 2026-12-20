//! WebRTC's audio processing, in sonora's Rust port: echo cancellation
//! (AEC3) with its high-pass filter, and gain control (AGC2's adaptive
//! digital controller), each configured as libwebrtc's `AudioProcessing`
//! was through LiveKit's `AudioProcessingModule`, with the defaults of the
//! libwebrtc Icebreak links (`webrtc-51ef663`): processing at up to 32 kHz,
//! and the speakers' stereo mixed to mono for the canceller.

use sonora::{
    AudioProcessing, Config, StreamConfig,
    config::{AdaptiveDigital, EchoCanceller, GainController2, HighPassFilter, Pipeline},
};

use super::{CHANNELS, SAMPLE_RATE};

/// 10 ms of one channel, the block the processing takes.
const BLOCK: usize = SAMPLE_RATE as usize / 100;

/// One processing module, over 16-bit samples, a 10 ms block at a time.
pub(super) struct Apm {
    inner: AudioProcessing,
    /// What a block was, while the module writes it back.
    copy: Vec<i16>,
}

impl Apm {
    fn new(config: Config, render_channels: u16) -> Self {
        let config = Config {
            pipeline: Pipeline {
                multi_channel_render: false,
                multi_channel_capture: false,
                ..Pipeline::default()
            },
            ..config
        };
        Self {
            inner: AudioProcessing::builder()
                .config(config)
                .capture_config(StreamConfig::new(SAMPLE_RATE, 1))
                .render_config(StreamConfig::new(SAMPLE_RATE, render_channels))
                .build(),
            copy: Vec::with_capacity(BLOCK * usize::from(CHANNELS)),
        }
    }

    /// Echo cancellation, and the high-pass filter that takes out rumble,
    /// for a mono microphone against what the speakers play in stereo.
    pub(super) fn echo() -> Self {
        Self::new(
            Config {
                echo_canceller: Some(EchoCanceller::default()),
                high_pass_filter: Some(HighPassFilter::default()),
                ..Config::default()
            },
            CHANNELS,
        )
    }

    /// Gain control alone, as LiveKit's module turned it on: AGC2's
    /// adaptive digital controller at its defaults and its limiter.
    pub(super) fn gain() -> Self {
        Self::new(
            Config {
                gain_controller2: Some(GainController2 {
                    adaptive_digital: Some(AdaptiveDigital::default()),
                    ..GainController2::default()
                }),
                ..Config::default()
            },
            1,
        )
    }

    /// How long a sound takes from the speakers to the microphone, so the
    /// canceller looks for its echo there.
    pub(super) fn set_stream_delay_ms(&mut self, delay: i32) {
        let _ = self.inner.set_stream_delay_ms(delay);
    }

    /// Processes mono microphone in place, in whole 10 ms blocks.
    pub(super) fn capture(&mut self, samples: &mut [i16]) {
        for block in samples.as_chunks_mut::<BLOCK>().0 {
            self.copy.clear();
            self.copy.extend_from_slice(block);
            if let Err(error) = self.inner.process_capture_i16(&self.copy, block) {
                tracing::debug!(?error, "audio processing skipped a block");
            }
        }
    }

    /// Notes what the speakers played, interleaved stereo, in whole 10 ms
    /// blocks, for the echo canceller.
    pub(super) fn render(&mut self, samples: &[i16]) {
        let width = BLOCK * usize::from(CHANNELS);
        for block in samples.chunks_exact(width) {
            self.copy.clear();
            self.copy.resize(width, 0);
            if let Err(error) = self.inner.process_render_i16(block, &mut self.copy) {
                tracing::debug!(?error, "audio processing skipped a played block");
            }
        }
    }
}

#[cfg(test)]
mod tests;
