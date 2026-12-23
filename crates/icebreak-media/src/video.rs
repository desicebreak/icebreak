//! Video files, through native/video.c: MP4, MOV and WebM, with H264, VP8,
//! VP9, AV1 or HEVC (where `hevcdec` is available) pictures and AAC, Opus,
//! MP3, Vorbis or FLAC sound. Tenor and
//! Giphy GIFs reach Discord as MP4s, which Icebreak decodes into an animation as
//! it does a GIF's frames; [`crate::video_player`] plays the rest.

use std::{
    ffi::{c_int, c_uchar, c_uint, c_void},
    io::{Read, Seek, SeekFrom},
};

use anyhow::{Context, Result, bail};

pub use crate::decoders::fit;
#[cfg(target_os = "linux")]
mod packets;
#[cfg(target_os = "linux")]
pub(crate) use packets::Decodable;
#[cfg(any(target_os = "android", target_os = "ios", test))]
mod phone;
use icebreak_model::chat::{AnimationReader, Picture, Pixels};

#[repr(C)]
struct Raw {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Default)]
struct Info {
    width: c_int,
    height: c_int,
    duration_ms: i64,
    sample_rate: c_int,
    channels: c_int,
}

type ReadFn = unsafe extern "C" fn(*mut c_void, *mut u8, c_int) -> c_int;
type SeekFn = unsafe extern "C" fn(*mut c_void, i64, c_int) -> i64;

unsafe extern "C" {
    fn icebreak_video_open(
        source: *mut c_void,
        read: ReadFn,
        seek: SeekFn,
        threads: c_uint,
        sound: c_int,
        info: *mut Info,
    ) -> *mut Raw;
    fn icebreak_video_next(video: *mut Raw, time_ms: *mut i64, pictures: c_int) -> c_int;
    fn icebreak_video_picture(
        video: *mut Raw,
        rgba: *mut c_uchar,
        width: c_int,
        height: c_int,
    ) -> c_int;
    fn icebreak_video_sound(
        video: *const Raw,
        frames: *mut c_int,
        rate: *mut c_int,
        channels: *mut c_int,
    ) -> *const f32;
    fn icebreak_video_seek(video: *mut Raw, time_ms: i64) -> c_int;
    fn icebreak_video_free(video: *mut Raw);
}

/// FFmpeg's `AVSEEK_SIZE`: asks for the file's size rather than moving.
const SEEK_SIZE: c_int = 0x10000;

/// video.c's `SOUND_ONLY`: a file's sound, without pictures.
const SOUND_ONLY: c_int = 2;

/// video.c's `MAY_PACKET`: the caller can decode pictures' packets itself.
#[cfg(target_os = "linux")]
const MAY_PACKET: c_int = 4;

/// How much of a video becomes an animation; the rest is left out.
const ANIMATION_MS: u64 = 60_000;
/// The most pictures such an animation keeps: a minute at 60 a second.
const ANIMATION_FRAMES: usize = 3600;

/// Whether the bytes start as a video file does: an MP4 or MOV's `ftyp`
/// box, or WebM's EBML header.
pub fn is_video(data: &[u8]) -> bool {
    data.get(4..8) == Some(b"ftyp") || data.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
}

/// Where a video file is read from: memory, or a file still downloading.
pub trait Source: Read + Seek + Send {
    /// The file's whole size, once it's known.
    fn size(&mut self) -> Option<u64>;
}

impl<T: AsRef<[u8]> + Send> Source for std::io::Cursor<T> {
    fn size(&mut self) -> Option<u64> {
        Some(self.get_ref().as_ref().len() as u64)
    }
}

impl Source for AnimationReader {
    fn size(&mut self) -> Option<u64> {
        match self {
            Self::Memory(reader) => reader.size(),
            Self::Disk(reader) => reader.get_ref().metadata().ok().map(|kept| kept.len()),
            Self::Kept(reader) => reader.get_ref().length(),
        }
    }
}

unsafe extern "C" fn read_source(source: *mut c_void, buffer: *mut u8, size: c_int) -> c_int {
    // SAFETY: the source is the Video's, alive while FFmpeg reads; the
    // buffer holds `size` bytes.
    let (source, buffer) = unsafe {
        (
            &mut *source.cast::<Box<dyn Source + '_>>(),
            std::slice::from_raw_parts_mut(buffer, size.max(0) as usize),
        )
    };
    match source.read(buffer) {
        Ok(read) => read as c_int,
        Err(error) => {
            tracing::debug!(%error, "stopped reading a video");
            -1
        }
    }
}

unsafe extern "C" fn seek_source(source: *mut c_void, offset: i64, whence: c_int) -> i64 {
    // SAFETY: as in read_source.
    let source = unsafe { &mut *source.cast::<Box<dyn Source + '_>>() };
    let to = match whence {
        SEEK_SIZE => return source.size().map_or(-1, |size| size as i64),
        0 => SeekFrom::Start(offset.max(0) as u64),
        1 => SeekFrom::Current(offset),
        2 => match source.size() {
            Some(size) => SeekFrom::Start((size as i64 + offset).max(0) as u64),
            None => return -1,
        },
        _ => return -1,
    };
    source.seek(to).map_or(-1, |at| at as i64)
}

/// Decoded sound: interleaved samples, one a channel.
pub struct Sound<'a> {
    pub rate: u32,
    pub channels: usize,
    pub samples: &'a [f32],
}

/// What [`Video::decode`] decoded.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// A picture, which [`Video::picture`] writes out, showing at this time
    /// in milliseconds, when the file says.
    Picture(Option<u64>),
    /// Sound, which [`Video::sound`] gives, starting at this time.
    Sound(Option<u64>),
    /// A picture's packet, for the caller to decode, once it asked to.
    Packet,
    End,
}

/// A video file being decoded.
pub struct Video<'a> {
    raw: *mut Raw,
    /// A sound file on a phone, which rune-audio reads in FFmpeg's place;
    /// `raw` is null then.
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    phone: Option<Box<phone::Sound>>,
    /// Boxed twice so FFmpeg holds a thin pointer that stays put.
    _source: Option<Box<Box<dyn Source + 'a>>>,
    pub width: u32,
    pub height: u32,
    /// How long it plays, when the file says.
    pub duration_ms: Option<u64>,
    /// Its sound's sample rate and channels, when it has sound and Icebreak was
    /// asked for it.
    pub sound: Option<(u32, usize)>,
}

// SAFETY: the decoders keep no thread-local state; one thread uses a video at
// a time, and its source is Send.
unsafe impl Send for Video<'_> {}

impl<'a> Video<'a> {
    /// Opens the file's first video, when it has one Icebreak can decode, and
    /// with `sound`, its sound.
    pub fn open(source: impl Source + 'a, sound: bool) -> Option<Self> {
        let threads = std::thread::available_parallelism().map_or(1, |cores| cores.get().min(4));
        Self::open_with(source, sound, threads)
    }

    /// Opens only the sound of a file, which needn't have pictures, such as
    /// an MP3 or an Ogg file; [`Self::decode_sound`] decodes it.
    pub fn open_sound(source: impl Source + 'a) -> Option<Self> {
        Self::open_as(source, SOUND_ONLY, 1)
    }

    /// As [`Self::open`], decoding on up to `threads` threads.
    fn open_with(source: impl Source + 'a, sound: bool, threads: usize) -> Option<Self> {
        Self::open_as(source, c_int::from(sound), threads)
    }

    /// Opens what `sound` asks for, as video.c's `icebreak_video_open` takes it.
    fn open_as(source: impl Source + 'a, sound: c_int, threads: usize) -> Option<Self> {
        // Android's and iOS's libraries have no FFmpeg to read a sound with.
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if sound == SOUND_ONLY {
            return Self::open_phone_sound(source);
        }
        let mut source: Box<Box<dyn Source + 'a>> = Box::new(Box::new(source));
        let mut info = Info::default();
        // SAFETY: the source stays boxed in the video for as long as FFmpeg reads it.
        let raw = unsafe {
            icebreak_video_open(
                (&mut *source as *mut Box<dyn Source + 'a>).cast(),
                read_source,
                seek_source,
                threads as c_uint,
                sound,
                &mut info,
            )
        };
        if raw.is_null() {
            return None;
        }
        Some(Self {
            raw,
            _source: Some(source),
            #[cfg(any(target_os = "android", target_os = "ios", test))]
            phone: None,
            width: info.width as u32,
            height: info.height as u32,
            duration_ms: u64::try_from(info.duration_ms).ok(),
            sound: (info.sample_rate > 0 && info.channels > 0)
                .then_some((info.sample_rate as u32, info.channels as usize)),
        })
    }

    /// [`Self::open_sound`] as a phone does it.
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    fn open_phone_sound(mut source: impl Source + 'a) -> Option<Self> {
        let phone = phone::Sound::open(&mut source)
            .inspect_err(|error| tracing::debug!(error = format!("{error:#}"), "no sound"))
            .ok()?;
        Some(Self {
            raw: std::ptr::null_mut(),
            _source: None,
            width: 0,
            height: 0,
            duration_ms: Some(phone.duration_ms()),
            sound: Some((phone.rate, phone.channels)),
            phone: Some(Box::new(phone)),
        })
    }

    /// Decodes up to the next picture or sound, in the order the file has them.
    pub fn decode(&mut self) -> Result<Next> {
        self.next(true)?
            .context("the video decoder stopped before returning a picture, sound or end of file")
    }

    /// Decodes up to the next sound, reading past pictures and keeping them
    /// for [`Self::decode`]: in a file, sound can trail the pictures it plays
    /// with by a second. None at the end of the sound, or when no more
    /// pictures can be kept.
    pub fn decode_sound(&mut self) -> Result<Option<Option<u64>>> {
        match self.next(false)? {
            Some(Next::Sound(time)) => Ok(Some(time)),
            None | Some(Next::End) => Ok(None),
            Some(Next::Picture(_) | Next::Packet) => {
                bail!("the video decoder returned a picture in audio-only mode")
            }
        }
    }

    fn next(&mut self, pictures: bool) -> Result<Option<Next>> {
        #[cfg(any(target_os = "android", target_os = "ios", test))]
        if let Some(phone) = &mut self.phone {
            return Ok(Some(match phone.next() {
                Some(time) => Next::Sound(Some(time)),
                None => Next::End,
            }));
        }
        let mut time_ms = -1;
        // SAFETY: the native decoder owns the live handle in `raw`. It
        // writes the timestamp through `time_ms` only during this call.
        let got = unsafe { icebreak_video_next(self.raw, &mut time_ms, c_int::from(pictures)) };
        let time = u64::try_from(time_ms).ok();
        match got {
            1 => Ok(Some(Next::Picture(time))),
            2 => Ok(Some(Next::Sound(time))),
            0 => Ok(Some(Next::End)),
            3 => Ok(None),
            4 => Ok(Some(Next::Packet)),
            -2 => bail!("the video's pictures are in a format Icebreak doesn't show"),
            _ => bail!("could not decode the video ({got})"),
        }
    }

    /// Writes the picture [`Self::decode`] gave last into `rgba` at `width` by
    /// `height`.
    pub fn picture(&mut self, rgba: &mut [u8], width: u32, height: u32) -> Result<()> {
        let needed = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if width == 0 || height == 0 || needed.is_none_or(|needed| needed > rgba.len()) {
            bail!(
                "a {width}×{height} picture doesn't fit {} bytes",
                rgba.len()
            );
        }
        let width = c_int::try_from(width).context("picture width exceeds the decoder's range")?;
        let height =
            c_int::try_from(height).context("picture height exceeds the decoder's range")?;
        // SAFETY: the native converter receives a live decoder and an output
        // slice large enough for all `height` rows of `width * 4` bytes.
        let done = unsafe { icebreak_video_picture(self.raw, rgba.as_mut_ptr(), width, height) };
        if done < 0 {
            bail!("could not convert the video's picture");
        }
        Ok(())
    }

    /// The sound [`Self::decode`] gave last. Its rate and channels can
    /// differ from what the file said when it opened.
    pub fn sound(&self) -> Sound<'_> {
        #[cfg(any(target_os = "android", target_os = "ios", test))]
        if let Some(phone) = &self.phone {
            return Sound {
                rate: phone.rate,
                channels: phone.channels,
                samples: phone.chunk(),
            };
        }
        let (mut frames, mut rate, mut channels) = (0, 0, 0);
        // SAFETY: the samples stay in the video until the next call on it,
        // which borrowing self forbids meanwhile, and hold `frames` of
        // `channels` each.
        unsafe {
            let samples = icebreak_video_sound(self.raw, &mut frames, &mut rate, &mut channels);
            if samples.is_null() || frames <= 0 || rate <= 0 || channels <= 0 {
                return Sound {
                    rate: 0,
                    channels: 0,
                    samples: &[],
                };
            }
            Sound {
                rate: rate as u32,
                channels: channels as usize,
                samples: std::slice::from_raw_parts(samples, frames as usize * channels as usize),
            }
        }
    }

    /// Moves to the last keyframe at or before `time_ms`; what comes before
    /// that time is for the caller to skip.
    pub fn seek(&mut self, time_ms: u64) -> Result<()> {
        #[cfg(any(target_os = "android", target_os = "ios", test))]
        if let Some(phone) = &mut self.phone {
            phone.seek(time_ms);
            return Ok(());
        }
        // SAFETY: raw is a live video.
        if unsafe { icebreak_video_seek(self.raw, time_ms as i64) } < 0 {
            bail!("could not move to {time_ms} ms in the video");
        }
        Ok(())
    }
}

impl Drop for Video<'_> {
    fn drop(&mut self) {
        // A sound file on a phone holds no FFmpeg video.
        if !self.raw.is_null() {
            // SAFETY: raw came from icebreak_video_open and is freed once,
            // before its source.
            unsafe { icebreak_video_free(self.raw) };
        }
    }
}

/// A video as an animation that fits `width` by `height`, as a GIF is:
/// silent, looping, at most a minute of it. Each picture shows until the
/// next one's time, and the last until the video's end, as a GIF's often
/// lingers; any without a time, and a last the file gives no end, as long as
/// the one before. A video that fails partway shows what came before.
pub fn decode_animation(data: &[u8], width: u32, height: u32) -> Option<Picture> {
    decode_kept_animation(data, width, height, None)
}

/// [`decode_animation`], reading the frames from `kept` when it's `data`'s
/// file, rather than from a copy of `data`.
pub(crate) fn decode_kept_animation(
    data: &[u8],
    width: u32,
    height: u32,
    kept: Option<&std::path::Path>,
) -> Option<Picture> {
    let mut video = Video::open(std::io::Cursor::new(data), false)?;
    let (width, height) = fit(video.width, video.height, width, height);
    let mut first = None;
    let mut delays = Vec::new();
    let (mut start, mut delay) = (None::<u64>, 100);
    let mut ended = false;
    loop {
        let time = match video.decode() {
            Ok(Next::Picture(time)) => time,
            Ok(Next::Sound(_) | Next::Packet) => continue,
            Ok(Next::End) => {
                ended = true;
                break;
            }
            Err(error) => {
                tracing::debug!(%error, "could not decode a video's picture");
                break;
            }
        };
        if first.is_none() {
            let mut rgba = vec![0; width as usize * height as usize * 4];
            video.picture(&mut rgba, width, height).ok()?;
            first = Some(rgba);
        }
        let shows = match start {
            None => time.unwrap_or(0),
            Some(before) => {
                let time = time.unwrap_or(before + u64::from(delay));
                if time > before {
                    delay = (time - before).min(10_000) as u32;
                }
                delays.push(delay);
                time.max(before)
            }
        };
        start = Some(shows);
        // Pictures whose times don't move on would otherwise run to the end
        // of the file.
        if shows >= ANIMATION_MS || delays.len() >= ANIMATION_FRAMES {
            break;
        }
    }
    let last = start?;
    delays.push(match video.duration_ms {
        Some(end) if ended && end > last => (end - last).min(10_000) as u32,
        _ => delay,
    });
    let rgba = first?;
    let animation =
        (delays.len() > 1).then(|| crate::decoders::video_animation(data, kept, delays));
    Some(Picture {
        width,
        height,
        rgba: Pixels::new(width, height, rgba),
        animation,
    })
}

/// A video animation's pictures from the first, at `width` by `height`, each
/// decoded as it's taken. One thread decodes them: they're small, and come
/// one at a time.
pub(crate) fn frames(
    file: AnimationReader,
    width: u32,
    height: u32,
) -> Box<dyn Iterator<Item = Vec<u8>>> {
    let Some(mut video) = Video::open_with(file, false, 1) else {
        return Box::new(std::iter::empty());
    };
    Box::new(std::iter::from_fn(move || {
        loop {
            match video.decode().ok()? {
                Next::Picture(_) => {
                    let mut rgba = vec![0; width as usize * height as usize * 4];
                    video.picture(&mut rgba, width, height).ok()?;
                    return Some(rgba);
                }
                Next::Sound(_) | Next::Packet => {}
                Next::End => return None,
            }
        }
    }))
}

#[cfg(test)]
mod tests;
