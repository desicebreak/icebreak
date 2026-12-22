//! One `MediaCodec` sound decoder, for a video file's track: the phone's own
//! AAC, Opus, MP3, Vorbis and FLAC. It stays on the thread that made it.

use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use ndk::media::{
    media_codec::{
        DequeuedInputBufferResult, DequeuedOutputBufferInfoResult, MediaCodec, MediaCodecDirection,
    },
    media_format::MediaFormat,
};

/// `AMEDIACODEC_BUFFER_FLAG_CODEC_CONFIG` and `_END_OF_STREAM`.
const CODEC_CONFIG: u32 = 2;
const END_OF_STREAM: u32 = 4;
/// `AudioFormat.ENCODING_PCM_16BIT`, the default, and `_FLOAT`.
const PCM_16: i32 = 2;
const PCM_FLOAT: i32 = 4;

/// What [`AudioDecoder::output`] found.
#[derive(Debug)]
pub enum AudioOutput {
    /// Nothing came out yet.
    Nothing,
    /// Interleaved samples at [`AudioDecoder::rate`], from this time in
    /// microseconds.
    Sound { time_us: i64, samples: Vec<f32> },
    /// All the sound is out.
    End,
}

pub struct AudioDecoder {
    codec: MediaCodec,
    rate: u32,
    channels: usize,
    encoding: i32,
}

impl AudioDecoder {
    /// A decoder of `mime`, with the track's `csd-N` buffers.
    pub fn new(mime: &str, rate: u32, channels: u16, config: &[Vec<u8>]) -> Result<Self> {
        let codec = MediaCodec::from_decoder_type(mime)
            .with_context(|| format!("the phone has no {mime} decoder"))?;
        let mut format = MediaFormat::new();
        format.set_str("mime", mime);
        format.set_i32("sample-rate", i32::try_from(rate)?);
        format.set_i32("channel-count", i32::from(channels));
        for (index, config) in config.iter().enumerate() {
            format.set_buffer(&format!("csd-{index}"), config);
        }
        codec
            .configure(&format, None, MediaCodecDirection::Decoder)
            .with_context(|| format!("the {mime} decoder did not take the sound"))?;
        codec
            .start()
            .with_context(|| format!("the {mime} decoder did not start"))?;
        Ok(Self {
            codec,
            rate,
            channels: usize::from(channels),
            encoding: PCM_16,
        })
    }

    /// The samples' rate and channels, as the decoder last said them.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Gives the decoder one frame; false, taking nothing, while it has no
    /// room.
    pub fn input(&mut self, frame: &[u8], time_us: i64) -> Result<bool> {
        let DequeuedInputBufferResult::Buffer(mut buffer) =
            self.codec.dequeue_input_buffer(Duration::ZERO)?
        else {
            return Ok(false);
        };
        let room = buffer.buffer_mut();
        ensure!(
            frame.len() <= room.len(),
            "a frame of sound is larger than the decoder takes"
        );
        for (to, &from) in room.iter_mut().zip(frame) {
            to.write(from);
        }
        self.codec.queue_input_buffer(
            buffer,
            0,
            frame.len(),
            u64::try_from(time_us).unwrap_or(0),
            0,
        )?;
        Ok(true)
    }

    /// Says no more frames come; false while there's no room to say it.
    pub fn end(&mut self) -> Result<bool> {
        let DequeuedInputBufferResult::Buffer(buffer) =
            self.codec.dequeue_input_buffer(Duration::ZERO)?
        else {
            return Ok(false);
        };
        self.codec
            .queue_input_buffer(buffer, 0, 0, 0, END_OF_STREAM)?;
        Ok(true)
    }

    /// The next sound out, waiting `wait` for it.
    pub fn output(&mut self, wait: Duration) -> Result<AudioOutput> {
        loop {
            match self.codec.dequeue_output_buffer(wait)? {
                DequeuedOutputBufferInfoResult::Buffer(buffer) => {
                    let info = *buffer.info();
                    let from = usize::try_from(info.offset())?;
                    let size = usize::try_from(info.size())?;
                    let samples = if info.flags() & CODEC_CONFIG != 0 || size == 0 {
                        Vec::new()
                    } else {
                        let bytes = buffer
                            .buffer()
                            .get(from..from + size)
                            .context("the decoder's sound runs past its buffer")?;
                        samples(bytes, self.encoding)?
                    };
                    self.codec.release_output_buffer(buffer, false)?;
                    if !samples.is_empty() {
                        return Ok(AudioOutput::Sound {
                            time_us: info.presentation_time_us(),
                            samples,
                        });
                    }
                    if info.flags() & END_OF_STREAM != 0 {
                        return Ok(AudioOutput::End);
                    }
                }
                DequeuedOutputBufferInfoResult::OutputFormatChanged => self.read_format(),
                DequeuedOutputBufferInfoResult::OutputBuffersChanged => {}
                DequeuedOutputBufferInfoResult::TryAgainLater => return Ok(AudioOutput::Nothing),
            }
        }
    }

    fn read_format(&mut self) {
        let format = self.codec.output_format();
        if let Some(rate) = format
            .i32("sample-rate")
            .and_then(|rate| u32::try_from(rate).ok())
        {
            self.rate = rate;
        }
        if let Some(channels) = format
            .i32("channel-count")
            .and_then(|channels| usize::try_from(channels).ok())
        {
            self.channels = channels;
        }
        self.encoding = format.i32("pcm-encoding").unwrap_or(PCM_16);
    }

    /// Forgets the sound in the decoder, for a seek.
    pub fn flush(&mut self) -> Result<()> {
        self.codec
            .flush()
            .context("the sound decoder did not flush")
    }
}

/// A decoder's PCM bytes as samples.
fn samples(bytes: &[u8], encoding: i32) -> Result<Vec<f32>> {
    Ok(match encoding {
        PCM_16 => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&sample| f32::from(i16::from_ne_bytes(sample)) / 32_768.0)
            .collect(),
        PCM_FLOAT => bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&sample| f32::from_ne_bytes(sample))
            .collect(),
        other => bail!("the decoder gives sound in a form not read here ({other})"),
    })
}
