//! `WebM`, through `matroska-demuxer`: VP8, VP9 or AV1 pictures with Opus or
//! Vorbis sound, as the format has them, and AAC, MP3 or FLAC sound.

use std::io::{Read, Seek};

use anyhow::{Context, Result, bail};
use icebreak_media_hw::{
    VideoCodec,
    android_color::{
        Described, RANGE_FULL, RANGE_LIMITED, STANDARD_BT601_NTSC, STANDARD_BT601_PAL,
        STANDARD_BT709, STANDARD_BT2020, TRANSFER_HLG, TRANSFER_SDR, TRANSFER_ST2084,
    },
};
use matroska_demuxer::{
    Colour, Frame, MatrixCoefficients, MatroskaFile, Range, TrackEntry, TrackType,
    TransferCharacteristics,
};

use super::{AudioTrack, Demux, LARGEST_PACKET, Packet, Tracks, VideoTrack};

/// How far before a time to first look for the keyframe at or before it.
const LOOK_BACK_NS: u64 = 10_000_000_000;

struct File<R: Read + Seek> {
    file: MatroskaFile<R>,
    video: Option<u64>,
    audio: Option<u64>,
    /// Nanoseconds in one of the file's timestamps.
    scale: u64,
    frame: Frame,
}

pub(super) fn open<R: Read + Seek + 'static>(reader: R) -> Result<(Box<dyn Demux>, Tracks)> {
    let file = MatroskaFile::open(reader).context("could not read the WebM")?;
    let scale = file.info().timestamp_scale().get();
    // A track whose frames are packed some further way isn't read.
    let readable = |track: &&TrackEntry| track.content_encodings().is_none();
    let video = file
        .tracks()
        .iter()
        .filter(readable)
        .filter(|track| track.track_type() == TrackType::Video)
        .find_map(|track| Some((track.track_number().get(), video_track(track)?)));
    let audio = file
        .tracks()
        .iter()
        .filter(readable)
        .filter(|track| track.track_type() == TrackType::Audio)
        .find_map(|track| Some((track.track_number().get(), audio_track(track)?)));
    let duration_ms = file
        .info()
        .duration()
        .map(|units| (units * scale as f64 / 1e6) as u64);
    let (video_number, video) = video.unzip();
    let (audio_number, audio) = audio.unzip();
    let file = File {
        file,
        video: video_number,
        audio: audio_number,
        scale,
        frame: Frame::default(),
    };
    let tracks = Tracks {
        duration_ms,
        video,
        audio,
    };
    Ok((Box::new(file), tracks))
}

fn video_track(track: &TrackEntry) -> Option<VideoTrack> {
    let codec = match track.codec_id() {
        "V_VP8" => VideoCodec::Vp8,
        "V_VP9" => VideoCodec::Vp9,
        "V_AV1" => VideoCodec::Av1,
        _ => return None,
    };
    let video = track.video()?;
    let width = u32::try_from(video.pixel_width().get()).ok()?;
    let height = u32::try_from(video.pixel_height().get()).ok()?;
    // AV1's configuration record; VP8 and VP9 say all in their frames.
    let config = match codec {
        VideoCodec::Av1 => track
            .codec_private()
            .map(<[u8]>::to_vec)
            .into_iter()
            .collect(),
        _ => Vec::new(),
    };
    Some(VideoTrack {
        codec,
        width,
        height,
        config,
        color: video.colour().map(described).unwrap_or_default(),
        turns: 0,
        // No frame's size is said ahead; none is larger than a byte a pixel.
        largest: (width as usize)
            .saturating_mul(height as usize)
            .clamp(1 << 20, LARGEST_PACKET as usize),
    })
}

/// The container's colours, in `MediaFormat`'s numbers.
fn described(colour: &Colour) -> Described {
    Described {
        standard: colour
            .matrix_coefficients()
            .and_then(|matrix| match matrix {
                MatrixCoefficients::Bt709 => Some(STANDARD_BT709),
                MatrixCoefficients::Bt470bg => Some(STANDARD_BT601_PAL),
                MatrixCoefficients::Smpte170 => Some(STANDARD_BT601_NTSC),
                MatrixCoefficients::Bt2020Ncl | MatrixCoefficients::Bt2020Cl => {
                    Some(STANDARD_BT2020)
                }
                _ => None,
            }),
        transfer: colour
            .transfer_characteristics()
            .and_then(|transfer| match transfer {
                TransferCharacteristics::Bt709 | TransferCharacteristics::Smpte170 => {
                    Some(TRANSFER_SDR)
                }
                TransferCharacteristics::Bt2100 => Some(TRANSFER_ST2084),
                TransferCharacteristics::Hlg => Some(TRANSFER_HLG),
                _ => None,
            }),
        range: colour.range().and_then(|range| match range {
            Range::Broadcast => Some(RANGE_LIMITED),
            Range::Full => Some(RANGE_FULL),
            _ => None,
        }),
        peak_nits: colour
            .max_cll()
            .and_then(|nits| u16::try_from(nits).ok())
            .filter(|&nits| nits > 0),
    }
}

fn audio_track(track: &TrackEntry) -> Option<AudioTrack> {
    let audio = track.audio()?;
    let private = || track.codec_private().map(<[u8]>::to_vec);
    let (mime, config) = match track.codec_id() {
        "A_OPUS" => {
            // The header, then the samples to drop and to decode ahead of a
            // seek, in nanoseconds.
            let delay = track.codec_delay().unwrap_or(0);
            let roll = track.seek_pre_roll().unwrap_or(80_000_000);
            (
                "audio/opus",
                vec![
                    private()?,
                    delay.to_le_bytes().to_vec(),
                    roll.to_le_bytes().to_vec(),
                ],
            )
        }
        "A_VORBIS" => ("audio/vorbis", vorbis_headers(track.codec_private()?)?),
        "A_AAC" => ("audio/mp4a-latm", vec![private()?]),
        "A_MPEG/L3" => ("audio/mpeg", Vec::new()),
        "A_FLAC" => ("audio/flac", vec![private()?]),
        _ => return None,
    };
    Some(AudioTrack {
        mime,
        rate: audio.sampling_frequency() as u32,
        channels: u16::try_from(audio.channels().get()).ok()?,
        config,
    })
}

/// Matroska keeps Vorbis's three headers in one, laced as Xiph does: a count
/// of two, the first two's lengths, each as bytes of 255 and a last one below
/// it, then the headers. The decoder takes the first and the third.
fn vorbis_headers(private: &[u8]) -> Option<Vec<Vec<u8>>> {
    let (&2, mut rest) = private.split_first()? else {
        return None;
    };
    let mut lengths = [0usize; 2];
    for length in &mut lengths {
        loop {
            let (&byte, after) = rest.split_first()?;
            rest = after;
            *length += usize::from(byte);
            if byte != 255 {
                break;
            }
        }
    }
    let (identification, rest) = rest.split_at_checked(lengths[0])?;
    let (_comment, setup) = rest.split_at_checked(lengths[1])?;
    Some(vec![identification.to_vec(), setup.to_vec()])
}

impl<R: Read + Seek> File<R> {
    /// Reads the next frame into `frame`; false at the end.
    fn read(&mut self) -> Result<bool> {
        match self.file.next_frame(&mut self.frame) {
            Ok(more) => Ok(more),
            Err(error) => bail!("could not read the WebM: {error}"),
        }
    }
}

impl<R: Read + Seek> Demux for File<R> {
    fn next(&mut self) -> Result<Option<Packet>> {
        while self.read()? {
            let track = Some(self.frame.track);
            let video = track == self.video;
            if !video && track != self.audio {
                continue;
            }
            let ns = u128::from(self.frame.timestamp) * u128::from(self.scale);
            return Ok(Some(Packet {
                video,
                time_us: i64::try_from(ns / 1000)?,
                data: std::mem::take(&mut self.frame.data),
            }));
        }
        Ok(None)
    }

    fn seek(&mut self, time_ms: u64) -> Result<()> {
        let units = |ns: u64| ns / self.scale;
        let target = units(time_ms.saturating_mul(1_000_000));
        let mut back = units(LOOK_BACK_NS).max(1);
        // The demuxer moves to the first frame from a time, keyframe or not:
        // read on from a little earlier to find the last keyframe, and look
        // further back where there was none.
        let key = loop {
            let from = target.saturating_sub(back);
            self.file.seek(from).context("could not move in the WebM")?;
            if self.video.is_none() {
                return self.file.seek(target).context("could not move in the WebM");
            }
            let mut key = None;
            while self.read()? {
                if Some(self.frame.track) != self.video {
                    continue;
                }
                if self.frame.timestamp > target {
                    break;
                }
                if self.frame.is_keyframe == Some(true) {
                    key = Some(self.frame.timestamp);
                }
            }
            if key.is_some() || from == 0 {
                break key.unwrap_or(0);
            }
            back = back.saturating_mul(4);
        };
        self.file.seek(key).context("could not move in the WebM")
    }
}
