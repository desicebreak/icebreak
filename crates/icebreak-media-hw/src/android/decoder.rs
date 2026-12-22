//! One `MediaCodec` video decoder rendering into an `AImageReader`. It stays
//! on the thread that made it.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use ndk::media::{
    media_codec::{
        DequeuedInputBufferResult, DequeuedOutputBufferInfoResult, MediaCodec, MediaCodecDirection,
    },
    media_format::MediaFormat,
};

use super::{Choice, HardwareBufferFrame, mime, picture::Images, probe};
use crate::{
    Decoded, GpuFrame, HwDecoder, VideoCodec,
    android_color::{Described, max_cll},
    frame::Orientation,
};

/// `AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM`.
const END_OF_STREAM: u32 = 4;
/// How long [`HwDecoder::decode`] waits for a stream's picture to come out.
const STREAM_WAIT: Duration = Duration::from_millis(10);
/// How long a decoder may take no frame before it has failed.
const STUCK: Duration = Duration::from_secs(1);

/// What a decoder is opened with.
#[derive(Clone, Debug)]
pub struct VideoSetup {
    pub codec: VideoCodec,
    /// The video's size, or a guess: the decoder takes the bitstream's.
    pub width: u32,
    pub height: u32,
    /// What a container keeps apart from the frames, as `csd-0`, `csd-1`.
    pub config: Vec<Vec<u8>>,
    /// The largest frame to come, where known.
    pub largest: Option<usize>,
    /// The colours a container says.
    pub color: Described,
    /// A watched stream: pictures come out as soon as they can, and in
    /// [`Described::watched`]'s colours.
    pub live: bool,
    pub choice: Choice,
}

/// What [`VideoDecoder::output`] found.
#[derive(Debug)]
pub enum Output {
    /// Nothing came out yet.
    Nothing,
    /// A picture, at its time in microseconds.
    Picture(HardwareBufferFrame, i64),
    /// A frame that was decoded and not wanted.
    Skipped(i64),
    /// Every frame is out.
    End,
}

pub struct VideoDecoder {
    // Dropped first: it renders into `images`.
    codec: MediaCodec,
    images: Images,
    kind: VideoCodec,
    engine: String,
    color: Described,
    live: bool,
    /// The count of access units, as a stream's frames' times.
    units: u64,
}

impl VideoDecoder {
    pub fn new(setup: &VideoSetup) -> Result<Self> {
        let (width, height) = (setup.width.max(16), setup.height.max(16));
        let images = Images::new(width, height)?;
        let (codec, engine) = probe::create(setup.codec, setup.choice)?;
        let mut format = MediaFormat::new();
        format.set_str("mime", mime(setup.codec));
        format.set_i32("width", i32::try_from(width)?);
        format.set_i32("height", i32::try_from(height)?);
        for (index, config) in setup.config.iter().enumerate() {
            format.set_buffer(&format!("csd-{index}"), config);
        }
        if let Some(largest) = setup.largest {
            format.set_i32("max-input-size", i32::try_from(largest)?);
        }
        for (key, value) in [
            ("color-standard", setup.color.standard),
            ("color-transfer", setup.color.transfer),
            ("color-range", setup.color.range),
        ] {
            if let Some(value) = value {
                format.set_i32(key, value);
            }
        }
        if setup.live {
            // Android 11 and later's; earlier ones pass it over.
            format.set_i32("low-latency", 1);
            format.set_i32("priority", 0);
        }
        let window = images.window()?;
        codec
            .configure(&format, Some(&window), MediaCodecDirection::Decoder)
            .with_context(|| format!("{engine} did not take the video"))?;
        codec
            .start()
            .with_context(|| format!("{engine} did not start"))?;
        Ok(Self {
            codec,
            images,
            kind: setup.codec,
            engine,
            color: setup.color,
            live: setup.live,
            units: 0,
        })
    }

    /// Gives the decoder one access unit; false, taking nothing, while it has
    /// no room after `wait`.
    pub fn input(&mut self, unit: &[u8], time_us: i64, wait: Duration) -> Result<bool> {
        let DequeuedInputBufferResult::Buffer(mut buffer) =
            self.codec.dequeue_input_buffer(wait)?
        else {
            return Ok(false);
        };
        let room = buffer.buffer_mut();
        ensure!(
            unit.len() <= room.len(),
            "a frame of {} bytes is larger than the decoder takes",
            unit.len()
        );
        for (to, &from) in room.iter_mut().zip(unit) {
            to.write(from);
        }
        self.codec.queue_input_buffer(
            buffer,
            0,
            unit.len(),
            u64::try_from(time_us).unwrap_or(0),
            0,
        )?;
        Ok(true)
    }

    /// Says no more frames come, so those held back come out; false while
    /// there's no room to say it.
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

    /// The next frame out, waiting `wait` for one; rendered into a picture if
    /// `keep` wants the one at its time.
    pub fn output(
        &mut self,
        wait: Duration,
        orientation: Orientation,
        keep: impl FnOnce(i64) -> bool,
    ) -> Result<Output> {
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.codec.dequeue_output_buffer(left)? {
                DequeuedOutputBufferInfoResult::Buffer(buffer) => {
                    let info = *buffer.info();
                    let time = info.presentation_time_us();
                    if info.flags() & END_OF_STREAM != 0 && info.size() == 0 {
                        self.codec.release_output_buffer(buffer, false)?;
                        return Ok(Output::End);
                    }
                    if !keep(time) {
                        self.codec.release_output_buffer(buffer, false)?;
                        return Ok(Output::Skipped(time));
                    }
                    self.images.make_room()?;
                    self.codec.release_output_buffer(buffer, true)?;
                    let (described, live) = (self.color, self.live);
                    let picture = self.images.take(
                        |ten_bit, height| {
                            if live {
                                described.watched(ten_bit, height)
                            } else {
                                described.color(height)
                            }
                        },
                        orientation,
                    )?;
                    return Ok(Output::Picture(picture, time));
                }
                DequeuedOutputBufferInfoResult::OutputFormatChanged => self.read_format(),
                DequeuedOutputBufferInfoResult::OutputBuffersChanged => {}
                DequeuedOutputBufferInfoResult::TryAgainLater => return Ok(Output::Nothing),
            }
        }
    }

    /// Takes the colours from what the decoder now says it puts out.
    fn read_format(&mut self) {
        let format = self.codec.output_format();
        let said = Described {
            standard: format.i32("color-standard"),
            transfer: format.i32("color-transfer"),
            range: format.i32("color-range"),
            peak_nits: format.buffer("hdr-static-info").and_then(max_cll),
        };
        self.color = self.color.updated(said);
        tracing::debug!(format = %format, "the decoder's output format");
    }

    /// Forgets the frames in the decoder, for a seek: the next one given
    /// must be a keyframe.
    pub fn flush(&mut self) -> Result<()> {
        self.codec.flush().context("the decoder did not flush")
    }
}

impl HwDecoder for VideoDecoder {
    fn codec(&self) -> VideoCodec {
        self.kind
    }

    fn engine(&self) -> &str {
        &self.engine
    }

    fn decode(&mut self, unit: &[u8], orientation: Orientation) -> Result<Option<Decoded>> {
        self.units += 1;
        let time = i64::try_from(self.units)?;
        // The newest picture ready: the older ones are passed over.
        let mut newest = None;
        // Room for the unit comes as frames come out.
        let deadline = Instant::now() + STUCK;
        while !self.input(unit, time, STREAM_WAIT)? {
            ensure!(
                Instant::now() < deadline,
                "the decoder takes no more frames"
            );
            if let Output::Picture(picture, _) =
                self.output(Duration::ZERO, orientation, |_| true)?
            {
                newest = Some(picture);
            }
        }
        // What's ready, waiting a moment for this unit's.
        let deadline = Instant::now() + STREAM_WAIT;
        loop {
            let wait = if newest.is_some() {
                Duration::ZERO
            } else {
                deadline.saturating_duration_since(Instant::now())
            };
            match self.output(wait, orientation, |_| true)? {
                Output::Picture(picture, _) => newest = Some(picture),
                Output::Skipped(_) => {}
                Output::Nothing | Output::End => break,
            }
        }
        Ok(newest.map(|picture| {
            let (width, height) = (picture.crop[2], picture.crop[3]);
            Decoded {
                frame: GpuFrame::HardwareBuffer(picture),
                width,
                height,
            }
        }))
    }
}
