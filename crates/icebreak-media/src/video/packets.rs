//! A video file whose pictures a GPU decodes: video.c demuxes, moves and
//! decodes the sound, and hands the pictures' packets to the caller
//! (native/video_packets.c).

use std::ffi::{c_int, c_void};

use anyhow::{Result, bail};
use icebreak_media_hw::{VideoCodec, frame::Orientation};

use super::{MAY_PACKET, Raw, Source, Video};

unsafe extern "C" {
    fn icebreak_video_gpu(video: *const Raw, codec: *mut c_int, depth: *mut c_int) -> c_int;
    fn icebreak_video_hardware(video: *mut Raw, now: c_int);
    fn icebreak_video_software(video: *mut Raw) -> c_int;
    fn icebreak_video_pictures(video: *mut Raw, on: c_int);
    fn icebreak_video_parameters(video: *const Raw) -> *const c_void;
    fn icebreak_video_packet(video: *const Raw) -> *const c_void;
    fn icebreak_video_time(video: *const Raw, pts: i64) -> i64;
    fn icebreak_video_since_key(video: *const Raw) -> c_int;
    fn icebreak_video_turns(video: *const Raw, turns: *mut c_int, flip: *mut c_int);
}

/// What a GPU would need to decode a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Decodable {
    pub(crate) codec: VideoCodec,
    /// The pictures' bits a sample, 0 before the CPU has decoded one.
    pub(crate) depth: u8,
}

impl<'a> Video<'a> {
    /// As [`Self::open`], opening a video in a codec nothing here decodes on
    /// the CPU too, for a caller that takes its packets ([`Next::Packet`]).
    ///
    /// [`Next::Packet`]: super::Next::Packet
    pub(crate) fn open_for_gpu(source: impl Source + 'a, sound: bool) -> Option<Self> {
        let threads = std::thread::available_parallelism().map_or(1, |cores| cores.get().min(4));
        Self::open_as(source, c_int::from(sound) | MAY_PACKET, threads)
    }

    /// What a GPU needs to decode the video, if it may at all: not one with
    /// transparency, or whose pictures aren't 4:2:0 at 8 or 10 bits.
    pub(crate) fn gpu(&self) -> Option<Decodable> {
        let (mut codec, mut depth) = (0, 0);
        // SAFETY: a live video, and two values written.
        if unsafe { icebreak_video_gpu(self.raw, &mut codec, &mut depth) } == 0 {
            return None;
        }
        let codec = match codec {
            0 => VideoCodec::H264,
            1 => VideoCodec::H265,
            2 => VideoCodec::Av1,
            3 => VideoCodec::Vp9,
            4 => VideoCodec::Vp8,
            _ => return None,
        };
        Some(Decodable {
            codec,
            depth: u8::try_from(depth).ok()?,
        })
    }

    /// Hands the caller the pictures' packets from the next keyframe on,
    /// after the CPU's pictures before it, or with `now` from the next
    /// packet, for a move that follows.
    pub(crate) fn hardware(&mut self, now: bool) {
        // SAFETY: a live video.
        unsafe { icebreak_video_hardware(self.raw, c_int::from(now)) }
    }

    /// Has the CPU decode again, from a move that follows. Fails for a
    /// codec nothing here decodes.
    pub(crate) fn software(&mut self) -> Result<()> {
        // SAFETY: a live video.
        if unsafe { icebreak_video_software(self.raw) } < 0 {
            bail!("nothing decodes this video on the CPU");
        }
        Ok(())
    }

    /// Reads pictures' packets, or leaves them out while nothing shows them.
    pub(crate) fn show_pictures(&mut self, show: bool) {
        // SAFETY: a live video.
        unsafe { icebreak_video_pictures(self.raw, c_int::from(show)) }
    }

    /// The video's `AVCodecParameters`, which live as long as it does.
    pub(crate) fn parameters(&self) -> *const c_void {
        // SAFETY: a live video.
        unsafe { icebreak_video_parameters(self.raw) }
    }

    /// The `AVPacket` of the last [`Next::Packet`], until the next call that
    /// reads.
    ///
    /// [`Next::Packet`]: super::Next::Packet
    pub(crate) fn packet(&self) -> *const c_void {
        // SAFETY: a live video.
        unsafe { icebreak_video_packet(self.raw) }
    }

    /// A picture's time in the video's units, in milliseconds.
    pub(crate) fn time(&self, pts: i64) -> Option<u64> {
        // SAFETY: a live video.
        u64::try_from(unsafe { icebreak_video_time(self.raw, pts) }).ok()
    }

    /// How many pictures' packets from the last keyframe on were read.
    pub(crate) fn since_key(&self) -> u32 {
        // SAFETY: a live video.
        u32::try_from(unsafe { icebreak_video_since_key(self.raw) }).unwrap_or(0)
    }

    /// How the file says to turn its pictures.
    pub(crate) fn orientation(&self) -> Orientation {
        let (mut turns, mut flip) = (0, 0);
        // SAFETY: a live video, and two values written.
        unsafe { icebreak_video_turns(self.raw, &mut turns, &mut flip) }
        Orientation {
            turns: u8::try_from(turns).unwrap_or(0),
            flip: flip != 0,
        }
    }
}
