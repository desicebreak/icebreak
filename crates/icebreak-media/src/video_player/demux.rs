//! Reads a video file's tracks and packets on Android, where MediaCodec
//! decodes them: `re_mp4` reads MP4 and MOV, `matroska-demuxer` WebM. Both
//! read a file that is still downloading, since a read waits for its bytes;
//! `ndk` has no binding for Android's `MediaExtractor`. Apart from the
//! player, so every platform tests it.

use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};

use anyhow::{Result, bail};
use icebreak_media_hw::{VideoCodec, android_color::Described};

use crate::video::Source;

mod mkv;
mod mp4;

#[cfg(test)]
mod tests;

/// What a file holds: its first video track and its first sound track that a
/// phone's decoders take.
pub(super) struct Tracks {
    pub(super) duration_ms: Option<u64>,
    pub(super) video: Option<VideoTrack>,
    pub(super) audio: Option<AudioTrack>,
}

pub(super) struct VideoTrack {
    pub(super) codec: VideoCodec,
    /// The coded size, before the picture is turned.
    pub(super) width: u32,
    pub(super) height: u32,
    /// The decoder's `csd-N` buffers.
    pub(super) config: Vec<Vec<u8>>,
    /// The colours the container says; the decoder's own say more.
    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "android.rs reads it")
    )]
    pub(super) color: Described,
    /// Quarter turns clockwise that stand the picture upright.
    pub(super) turns: u8,
    /// The largest packet to come.
    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "android.rs reads it")
    )]
    pub(super) largest: usize,
}

pub(super) struct AudioTrack {
    /// The decoder's MIME type.
    pub(super) mime: &'static str,
    pub(super) rate: u32,
    pub(super) channels: u16,
    /// The decoder's `csd-N` buffers.
    pub(super) config: Vec<Vec<u8>>,
}

/// One compressed frame.
pub(super) struct Packet {
    pub(super) video: bool,
    /// When it shows or plays.
    pub(super) time_us: i64,
    /// As `MediaCodec` takes it: H264 and H265 with start codes.
    pub(super) data: Vec<u8>,
}

/// A file being read, giving the two tracks' packets in the file's order.
pub(super) trait Demux {
    fn next(&mut self) -> Result<Option<Packet>>;

    /// Moves to the video's last keyframe at or before `time_ms`, and the
    /// sound from about there.
    fn seek(&mut self, time_ms: u64) -> Result<()>;
}

/// The largest packet read: a file that says more is broken.
const LARGEST_PACKET: u64 = 32 << 20;

/// Opens an MP4, MOV or WebM.
pub(super) fn open(mut source: impl Source + 'static) -> Result<(Box<dyn Demux>, Tracks)> {
    let mut start = [0; 8];
    Stops(&mut source).read_exact(&mut start)?;
    source.seek(SeekFrom::Start(0))?;
    let size = source.size();
    let reader = BufReader::with_capacity(64 << 10, Stops(source));
    if start[4..] == *b"ftyp" {
        mp4::open(reader, size.unwrap_or(u64::MAX))
    } else if start.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        mkv::open(reader)
    } else {
        bail!("not an MP4, MOV or WebM file")
    }
}

/// Reads stop for good when interrupted, as a download's is when its player
/// moves or stops: the demuxers' `read_exact` would otherwise try again
/// until bytes that won't come.
struct Stops<R>(R);

impl<R: Read> Read for Stops<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buffer).map_err(|error| {
            if error.kind() == ErrorKind::Interrupted {
                std::io::Error::other(error)
            } else {
                error
            }
        })
    }
}

impl<R: Seek> Seek for Stops<R> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}

/// The start code Annex B puts before each NAL unit.
const START_CODE: [u8; 4] = [0, 0, 0, 1];

/// An access unit whose NAL units each follow their length in `length`
/// bytes, as MP4 keeps H264 and H265, with start codes in the lengths'
/// place, as `MediaCodec` takes it.
fn start_codes(mut unit: Vec<u8>, length: usize) -> Result<Vec<u8>> {
    // Four-byte lengths give way to start codes where they stand.
    let mut moved = (length != START_CODE.len()).then(|| Vec::with_capacity(unit.len() + 64));
    let mut at = 0;
    while at < unit.len() {
        let Some(prefix) = unit.get(at..at + length) else {
            bail!("a frame ends inside a length");
        };
        let size = prefix
            .iter()
            .fold(0usize, |size, &byte| size << 8 | usize::from(byte));
        let from = at + length;
        let Some(to) = from.checked_add(size).filter(|&to| to <= unit.len()) else {
            bail!("a frame's NAL unit runs past its end");
        };
        match &mut moved {
            Some(moved) => {
                moved.extend_from_slice(&START_CODE);
                moved.extend_from_slice(&unit[from..to]);
            }
            None => unit[at..from].copy_from_slice(&START_CODE),
        }
        at = to;
    }
    Ok(moved.unwrap_or(unit))
}
