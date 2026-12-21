//! Encoding for Go Live and the camera on the CPU, through native/vp8.c with
//! the libvpx inside libwebrtc, and off Linux native/h264.c with x264
//! (vendor/x264-src) and native/hwenc.c with FFmpeg's hardware encoders
//! (vendor/ffmpeg-src) where the GPU has one. Linux encodes H264 on a GPU
//! only, through icebreak-media-hw. Frames arrive as RGBA or I420 and leave
//! as VP8 frames, H264 or H265 access units in Annex B form, or AV1 temporal
//! units of OBUs that give their sizes.

use std::{
    ffi::{c_int, c_long, c_longlong, c_uchar, c_uint, c_ulong},
    sync::Arc,
};

use anyhow::{Result, bail};
use icebreak_discord_voice_net::{
    pool::{Encoded, Pool},
    rtp::Codec,
};
use livekit::webrtc::{
    native::yuv_helper,
    video_frame::{I420Buffer, VideoBuffer},
};
// FFmpeg's and x264's libraries, which native/hwenc.c and native/h264.c
// call: linked only while named.
#[cfg(hwenc)]
use ffmpeg_src as _;
#[cfg(x264)]
use x264_src as _;

#[repr(C)]
struct Raw {
    _private: [u8; 0],
}

type Encode = unsafe extern "C" fn(
    *mut Raw,
    *const c_uchar,
    c_int,
    *const c_uchar,
    c_int,
    *const c_uchar,
    c_int,
    c_longlong,
    c_ulong,
    c_int,
    *mut c_int,
) -> c_long;
/// Copies the access unit the last encode produced into the buffer given,
/// which must hold it, and lets the encoder give up its copy.
type Drain = unsafe extern "C" fn(*mut Raw, *mut c_uchar, usize) -> c_long;
type SetBitrate = unsafe extern "C" fn(*mut Raw, c_uint) -> c_int;
type Free = unsafe extern "C" fn(*mut Raw);

unsafe extern "C" {
    fn icebreak_vp8_new(
        width: c_uint,
        height: c_uint,
        fps: c_uint,
        kbps: c_uint,
        threads: c_uint,
    ) -> *mut Raw;
    #[allow(clippy::too_many_arguments, reason = "the C function's parameters")]
    fn icebreak_vp8_encode(
        encoder: *mut Raw,
        y: *const c_uchar,
        y_stride: c_int,
        u: *const c_uchar,
        u_stride: c_int,
        v: *const c_uchar,
        v_stride: c_int,
        pts: c_longlong,
        duration: c_ulong,
        keyframe: c_int,
        is_key: *mut c_int,
    ) -> c_long;
    fn icebreak_vp8_drain(encoder: *mut Raw, out: *mut c_uchar, capacity: usize) -> c_long;
    fn icebreak_vp8_set_bitrate(encoder: *mut Raw, kbps: c_uint) -> c_int;
    fn icebreak_vp8_free(encoder: *mut Raw);
}

#[cfg(x264)]
unsafe extern "C" {
    fn icebreak_h264_new(
        width: c_uint,
        height: c_uint,
        fps: c_uint,
        kbps: c_uint,
        threads: c_uint,
        effort: c_uint,
    ) -> *mut Raw;
    #[allow(clippy::too_many_arguments, reason = "the C function's parameters")]
    fn icebreak_h264_encode(
        encoder: *mut Raw,
        y: *const c_uchar,
        y_stride: c_int,
        u: *const c_uchar,
        u_stride: c_int,
        v: *const c_uchar,
        v_stride: c_int,
        pts: c_longlong,
        duration: c_ulong,
        keyframe: c_int,
        is_key: *mut c_int,
    ) -> c_long;
    fn icebreak_h264_drain(encoder: *mut Raw, out: *mut c_uchar, capacity: usize) -> c_long;
    fn icebreak_h264_set_bitrate(encoder: *mut Raw, kbps: c_uint) -> c_int;
    fn icebreak_h264_free(encoder: *mut Raw);
}

#[cfg(hwenc)]
unsafe extern "C" {
    fn icebreak_hwenc_new(
        codec: c_uint,
        width: c_uint,
        height: c_uint,
        fps: c_uint,
        kbps: c_uint,
        high_quality: c_uint,
        report: *mut std::ffi::c_char,
        report_size: usize,
    ) -> *mut Raw;
    #[allow(clippy::too_many_arguments, reason = "the C function's parameters")]
    fn icebreak_hwenc_encode(
        encoder: *mut Raw,
        y: *const c_uchar,
        y_stride: c_int,
        u: *const c_uchar,
        u_stride: c_int,
        v: *const c_uchar,
        v_stride: c_int,
        pts: c_longlong,
        duration: c_ulong,
        keyframe: c_int,
        is_key: *mut c_int,
    ) -> c_long;
    fn icebreak_hwenc_error(code: c_int, report: *mut std::ffi::c_char, size: usize);
    fn icebreak_hwenc_drain(encoder: *mut Raw, out: *mut c_uchar, capacity: usize) -> c_long;
    fn icebreak_hwenc_set_bitrate(encoder: *mut Raw, kbps: c_uint) -> c_int;
    fn icebreak_hwenc_free(encoder: *mut Raw);
}

/// RTP's video clock.
pub const CLOCK: u64 = 90_000;

/// How much work an encoder puts into each frame. VP8 has one preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    #[default]
    Light,
    High,
}

pub struct Encoder {
    raw: *mut Raw,
    codec: Codec,
    effort: Effort,
    /// Which encoder runs: "libvpx", "x264", or FFmpeg's name for a
    /// hardware one, such as "h264_nvenc".
    engine: String,
    encode: Encode,
    drain: Drain,
    set_bitrate: SetBitrate,
    free: Free,
    /// The bitrate aimed for, in kbit/s.
    kbps: u32,
    width: u32,
    height: u32,
    fps: u32,
    /// The frame as I420, for [`Self::encode`]: a full-size luma plane, then
    /// two quarter-size chroma planes. Empty until it's first needed: the
    /// screen and the camera arrive as I420.
    planes: Vec<u8>,
    /// The buffers encoded frames are copied into, reused as frames are sent.
    out: Arc<Pool>,
}

// SAFETY: no library keeps thread-local state past a call; one thread uses
// the encoder at a time.
unsafe impl Send for Encoder {}

/// One encoded frame, with the buffer it was encoded into: the bytes stay its
/// own as long as it lives, and the buffer goes back to the encoder's pool
/// when it's dropped.
pub struct Frame {
    pub data: Encoded,
    pub keyframe: bool,
}

/// An opened encoder's handle and functions, and its name.
type Opened = (*mut Raw, Encode, Drain, SetBitrate, Free, String);

impl Encoder {
    /// An encoder for `width` by `height` frames, which must be even. With
    /// a hardware preset, H264 goes to the GPU's encoder where there is one, and to
    /// x264 otherwise. H265 and AV1 have only the GPU's.
    ///
    /// A GPU encoder is closed before the next opens. NVIDIA's driver, 595.104
    /// at least, keeps a thread that reads the process's first encoder every
    /// ten seconds, and goes on reading it once it's closed while a later one
    /// is open: the process then dies of a segmentation fault.
    pub fn new(
        codec: Codec,
        width: u32,
        height: u32,
        fps: u32,
        kbps: u32,
        effort: Effort,
        hardware: Option<Effort>,
    ) -> Result<Self> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            bail!("{codec:?} frames need an even size, not {width}x{height}");
        }
        let opened =
            match hardware.and_then(|gpu| open_hardware(codec, width, height, fps, kbps, gpu)) {
                Some(opened) => opened,
                None => open_software(codec, width, height, fps, kbps, effort)?,
            };
        let (raw, encode, drain, set_bitrate, free, engine) = opened;
        let pixels = (width * height) as usize;
        Ok(Self {
            raw,
            codec,
            effort,
            engine,
            encode,
            drain,
            set_bitrate,
            free,
            kbps,
            width,
            height,
            fps,
            planes: Vec::new(),
            // Starts lean; a keyframe of noise is the most the pool can grow to.
            out: Arc::new(Pool::new(pixels * 2 + 4096)),
        })
    }

    /// Which encoder runs: "libvpx", "x264", or FFmpeg's name for a
    /// hardware one, such as "h264_nvenc".
    pub fn engine(&self) -> &str {
        &self.engine
    }

    /// Whether the GPU encodes.
    pub(crate) fn hardware(&self) -> bool {
        !matches!(self.engine.as_str(), "libvpx" | "x264")
    }

    /// Puts `opened` in place of the encoder running now.
    fn replace(&mut self, opened: Opened) {
        // SAFETY: raw came from its codec's constructor and is freed once.
        unsafe { (self.free)(self.raw) };
        (
            self.raw,
            self.encode,
            self.drain,
            self.set_bitrate,
            self.free,
            self.engine,
        ) = opened;
    }

    pub fn codec(&self) -> Codec {
        self.codec
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The bitrate aimed for, in kbit/s.
    pub fn bitrate(&self) -> u32 {
        self.kbps
    }

    /// Aims for `kbps` from the next frame on, without a keyframe.
    pub fn set_bitrate(&mut self, kbps: u32) -> Result<()> {
        // SAFETY: raw came from this codec's constructor and is still live.
        if unsafe { (self.set_bitrate)(self.raw, kbps) } != 0 {
            bail!("the {:?} encoder refused {kbps} kbit/s", self.codec);
        }
        self.kbps = kbps;
        Ok(())
    }

    /// Encodes RGBA pixels of the encoder's size, shown at `pts` in
    /// [`CLOCK`] units. None when the encoder skipped the frame.
    pub fn encode(&mut self, rgba: &[u8], pts: u64, keyframe: bool) -> Result<Option<Frame>> {
        let (width, height) = (self.width, self.height);
        let pixels = (width * height) as usize;
        if rgba.len() < pixels * 4 {
            bail!("a frame smaller than the encoder's");
        }
        let mut planes = std::mem::take(&mut self.planes);
        planes.resize(pixels + pixels / 2, 0);
        let (y, chroma) = planes.split_at_mut(pixels);
        let (u, v) = chroma.split_at_mut(pixels / 4);
        // libyuv names formats by their order in a little-endian word: its
        // ABGR is R, G, B, A in memory.
        yuv_helper::abgr_to_i420(
            rgba,
            width * 4,
            y,
            width,
            u,
            width / 2,
            v,
            width / 2,
            width as i32,
            height as i32,
        );
        let encoded =
            self.encode_planes([(y, width), (u, width / 2), (v, width / 2)], pts, keyframe);
        self.planes = planes;
        self.collect(encoded?)
    }

    /// Encodes an I420 picture of the encoder's size, like [`Self::encode`].
    pub fn encode_i420(
        &mut self,
        picture: &I420Buffer,
        pts: u64,
        keyframe: bool,
    ) -> Result<Option<Frame>> {
        if (picture.width(), picture.height()) != (self.width, self.height) {
            bail!("a picture of another size than the encoder's");
        }
        let (y, u, v) = picture.data();
        let (y_stride, u_stride, v_stride) = picture.strides();
        let encoded =
            self.encode_planes([(y, y_stride), (u, u_stride), (v, v_stride)], pts, keyframe);
        self.collect(encoded?)
    }

    /// Encodes a camera's picture, at least the encoder's size: its top left
    /// corner, when it's larger, as a picture an odd size loses a row or a
    /// column. On Linux a camera encodes on a GPU (`camera::gpu`).
    #[cfg(not(target_os = "linux"))]
    pub fn encode_picture(
        &mut self,
        picture: &icebreak_model::picture::I420<'_>,
        pts: u64,
        keyframe: bool,
    ) -> Result<Option<Frame>> {
        if picture.width < self.width || picture.height < self.height {
            bail!("a picture smaller than the encoder's");
        }
        let [y_stride, u_stride, v_stride] = picture.strides;
        let encoded = self.encode_planes(
            [
                (picture.y, y_stride),
                (picture.u, u_stride),
                (picture.v, v_stride),
            ],
            pts,
            keyframe,
        );
        self.collect(encoded?)
    }

    /// Encodes three planes, each with its stride: the size the encoder
    /// produced, which it keeps until [`Self::collect`] copies it out, and
    /// whether it's a keyframe, or None when the frame was skipped.
    /// When a hardware H264 encoder fails, x264 takes over from this frame,
    /// with a keyframe; H265 and AV1 have nothing to take over.
    fn encode_planes(
        &mut self,
        planes: [(&[u8], u32); 3],
        pts: u64,
        keyframe: bool,
    ) -> Result<Option<(usize, bool)>> {
        match self.encode_once(planes, pts, keyframe) {
            Err(error) if self.hardware() && self.codec == Codec::H264 => {
                tracing::warn!(engine = self.engine, %error, "the GPU's encoder failed; encoding with x264");
                let (codec, width, height, fps) = (self.codec, self.width, self.height, self.fps);
                let opened = open_software(codec, width, height, fps, self.kbps, self.effort)?;
                self.replace(opened);
                self.encode_once(planes, pts, true)
            }
            encoded => encoded,
        }
    }

    fn encode_once(
        &mut self,
        [(y, y_stride), (u, u_stride), (v, v_stride)]: [(&[u8], u32); 3],
        pts: u64,
        keyframe: bool,
    ) -> Result<Option<(usize, bool)>> {
        let mut is_key: c_int = 0;
        // SAFETY: the planes hold a picture of this encoder's size at these
        // strides, and stay put during the call.
        let written = unsafe {
            (self.encode)(
                self.raw,
                y.as_ptr(),
                y_stride as c_int,
                u.as_ptr(),
                u_stride as c_int,
                v.as_ptr(),
                v_stride as c_int,
                pts as c_longlong,
                (CLOCK / u64::from(self.fps)) as c_ulong,
                c_int::from(keyframe),
                &mut is_key,
            )
        };
        match written {
            #[cfg(hwenc)]
            ..0 if self.hardware() => {
                let mut report = [0; 256];
                // SAFETY: the buffer is writable, and the native encoder's
                // error belongs to the encode call above on this thread.
                unsafe {
                    icebreak_hwenc_error(written as c_int, report.as_mut_ptr(), report.len());
                }
                // SAFETY: the native formatter always NUL-terminates this buffer.
                let detail = unsafe { std::ffi::CStr::from_ptr(report.as_ptr()) }.to_string_lossy();
                bail!("{:?} encoding failed ({written}): {detail}", self.codec);
            }
            ..0 => bail!("{:?} encoding failed ({written})", self.codec),
            0 => Ok(None),
            _ => Ok(Some((written as usize, is_key != 0))),
        }
    }

    /// Copies the access unit `size` bytes long that the encoder has put
    /// aside into a buffer from the encoder's pool. A unit larger than the
    /// buffers grows them, doubling until one holds it, and the picture is not
    /// encoded again: the encoder already moved on from it, so a second
    /// encode would reference a frame the receiver never got. This is the one
    /// copy of a frame's bytes between the encoder and the packetizer.
    fn collect(&mut self, encoded: Option<(usize, bool)>) -> Result<Option<Frame>> {
        let Some((size, keyframe)) = encoded else {
            return Ok(None);
        };
        while self.out.capacity() < size {
            if !self.out.grow() {
                bail!(
                    "the {:?} frame doesn't fit {} bytes",
                    self.codec,
                    self.out.capacity()
                );
            }
        }
        let mut out = self.out.checkout();
        let spare = out.spare();
        // SAFETY: the buffer is at least the unit's size, which the pool was
        // grown to above, and both stay put during the call.
        let copied = unsafe { (self.drain)(self.raw, spare.as_mut_ptr(), spare.len()) };
        if copied <= 0 {
            bail!("the {:?} encoder lost the frame it produced", self.codec);
        }
        debug_assert_eq!(copied as usize, size, "the encoder gave back another frame");
        out.finish(copied as usize);
        Ok(Some(Frame {
            data: out,
            keyframe,
        }))
    }

    /// How many buffers the encoder's pool has allocated: the tests hold it
    /// to the pool's bound.
    #[cfg(test)]
    fn created(&self) -> usize {
        self.out.created()
    }
}

/// libvpx for VP8, x264 for H264.
fn open_software(
    codec: Codec,
    width: u32,
    height: u32,
    fps: u32,
    kbps: u32,
    effort: Effort,
) -> Result<Opened> {
    let threads = std::thread::available_parallelism().map_or(1, |cores| cores.get().min(4)) as u32;
    // Null means the library refused the configuration.
    let opened: Opened = match codec {
        Codec::Vp8 => (
            // SAFETY: plain values.
            unsafe { icebreak_vp8_new(width, height, fps, kbps, threads) },
            icebreak_vp8_encode,
            icebreak_vp8_drain,
            icebreak_vp8_set_bitrate,
            icebreak_vp8_free,
            "libvpx".into(),
        ),
        #[cfg(x264)]
        Codec::H264 => (
            // SAFETY: plain values.
            unsafe { icebreak_h264_new(width, height, fps, kbps, threads, effort as c_uint) },
            icebreak_h264_encode,
            icebreak_h264_drain,
            icebreak_h264_set_bitrate,
            icebreak_h264_free,
            "x264".into(),
        ),
        #[cfg(not(x264))]
        Codec::H264 => {
            let _ = effort;
            bail!("H264 encodes only on a GPU on Linux, through icebreak-media-hw")
        }
        Codec::H265 | Codec::Av1 => bail!(
            "{} encodes only on a GPU, and this one has no encoder for it",
            codec.name()
        ),
        Codec::Vp9 => bail!("Icebreak doesn't send VP9"),
    };
    if opened.0.is_null() {
        bail!("could not start the {codec:?} encoder");
    }
    Ok(opened)
}

/// The GPU's encoder for `codec`, if it has one that opens.
#[cfg(hwenc)]
fn open_hardware(
    codec: Codec,
    width: u32,
    height: u32,
    fps: u32,
    kbps: u32,
    effort: Effort,
) -> Option<Opened> {
    let number = match codec {
        Codec::H264 => 0,
        Codec::H265 => 1,
        Codec::Av1 => 2,
        Codec::Vp8 | Codec::Vp9 => return None,
    };
    let mut report = [0u8; 512];
    // SAFETY: plain values and a buffer of the size given, which the shim
    // ends with a zero.
    let raw = unsafe {
        icebreak_hwenc_new(
            number,
            width,
            height,
            fps,
            kbps,
            c_uint::from(effort == Effort::High),
            report.as_mut_ptr().cast(),
            report.len(),
        )
    };
    let report = std::ffi::CStr::from_bytes_until_nul(&report).map_or_else(
        |_| String::new(),
        |text| text.to_string_lossy().into_owned(),
    );
    if raw.is_null() {
        tracing::info!(?codec, tried = report, "no GPU encoder opened");
        return None;
    }
    tracing::debug!(engine = report, ?codec, "encoding on the GPU");
    Some((
        raw,
        icebreak_hwenc_encode,
        icebreak_hwenc_drain,
        icebreak_hwenc_set_bitrate,
        icebreak_hwenc_free,
        report,
    ))
}

#[cfg(not(hwenc))]
fn open_hardware(_: Codec, _: u32, _: u32, _: u32, _: u32, _: Effort) -> Option<Opened> {
    None
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: raw came from this codec's constructor and is freed once.
        unsafe { (self.free)(self.raw) };
    }
}

#[cfg(test)]
mod tests;
