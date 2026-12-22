//! Watched streams' decoder: FFmpeg's, through Direct3D 11 (decode.c).

use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr::{self, NonNull},
};

use anyhow::{Context, Result, bail, ensure};
use windows::{Win32::Graphics::Direct3D11::ID3D11Texture2D, core::Interface};

use super::Device;
use crate::{
    Decoded, GpuFrame, HwDecoder, VideoCodec, color::Color, frame::Orientation, signal::Signal,
};

unsafe extern "C" {
    fn ice_d3d11_open(out: *mut *mut c_void, device: *mut c_void, name: *const c_char) -> c_int;
    fn ice_d3d11_close(decoder: *mut c_void);
    fn ice_d3d11_release(frame: *mut c_void);
    fn ice_d3d11_refused(decoder: *const c_void) -> *const c_char;
    fn ice_d3d11_decode(
        decoder: *mut c_void,
        bytes: *const u8,
        len: c_int,
        out: *mut *mut c_void,
        texture: *mut *mut c_void,
        slice: *mut u32,
        dims: *mut u32,
        signal: *mut Signal,
    ) -> c_int;
}

/// FFmpeg's `AVERROR(ENOTSUP)` on Windows.
const UNSUPPORTED: c_int = -129;

/// This GPU doesn't decode this stream's kind of video.
#[derive(Debug)]
pub struct Unsupported(String);

impl std::fmt::Display for Unsupported {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "this GPU doesn't decode {} in hardware", self.0)
    }
}

impl std::error::Error for Unsupported {}

/// A picture in the decoder's texture array, which the decoder leaves alone
/// while this lives.
pub struct D3d11Frame {
    frame: NonNull<c_void>,
    pub(super) texture: ID3D11Texture2D,
    pub(super) slice: u32,
    pub width: u32,
    pub height: u32,
    pub ten_bit: bool,
    pub color: Color,
    pub orientation: Orientation,
}

impl Drop for D3d11Frame {
    fn drop(&mut self) {
        // SAFETY: the frame decode.c handed out, released once.
        unsafe { ice_d3d11_release(self.frame.as_ptr()) };
    }
}

impl std::fmt::Debug for D3d11Frame {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("D3d11Frame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("ten_bit", &self.ten_bit)
            .field("color", &self.color)
            .finish_non_exhaustive()
    }
}

pub struct D3d11Decoder {
    decoder: NonNull<c_void>,
    codec: VideoCodec,
    engine: String,
    /// The last picture's colours.
    color: Option<Color>,
}

impl D3d11Decoder {
    pub fn new(device: &Device, codec: VideoCodec) -> Result<Self> {
        let name: &CStr = match codec {
            VideoCodec::H264 => c"h264",
            VideoCodec::H265 => c"hevc",
            VideoCodec::Av1 => c"av1",
            VideoCodec::Vp9 | VideoCodec::Vp8 => bail!("{codec:?} doesn't decode on the GPU here"),
        };
        let mut decoder = ptr::null_mut();
        // SAFETY: a live device, which decode.c takes a reference of.
        let opened = unsafe { ice_d3d11_open(&mut decoder, device.device.as_raw(), name.as_ptr()) };
        ensure!(opened >= 0, "no {codec:?} decoder ({opened})");
        Ok(Self {
            decoder: NonNull::new(decoder).context("no decoder")?,
            codec,
            engine: format!("D3D11VA ({})", device.name()),
            color: None,
        })
    }

    /// Why the last [`HwDecoder::decode`] was refused.
    fn refused(&self) -> String {
        // SAFETY: a live decoder; the name is one of FFmpeg's own.
        let format = unsafe { ice_d3d11_refused(self.decoder.as_ptr()) };
        let codec = format!("{:?}", self.codec);
        if format.is_null() {
            return codec;
        }
        // SAFETY: a static C string.
        format!(
            "{codec} {}",
            unsafe { CStr::from_ptr(format) }.to_string_lossy()
        )
    }
}

impl HwDecoder for D3d11Decoder {
    fn codec(&self) -> VideoCodec {
        self.codec
    }

    fn engine(&self) -> &str {
        &self.engine
    }

    fn decode(&mut self, unit: &[u8], orientation: Orientation) -> Result<Option<Decoded>> {
        let len = c_int::try_from(unit.len()).context("a frame too large")?;
        let (mut frame, mut texture) = (ptr::null_mut(), ptr::null_mut());
        let (mut slice, mut size) = (0, [0u32; 2]);
        let mut signal = Signal::default();
        // SAFETY: a live decoder, the unit's bytes, and places for the answer.
        let made = unsafe {
            ice_d3d11_decode(
                self.decoder.as_ptr(),
                unit.as_ptr(),
                len,
                &mut frame,
                &mut texture,
                &mut slice,
                size.as_mut_ptr(),
                &mut signal,
            )
        };
        if made == UNSUPPORTED {
            return Err(Unsupported(self.refused()).into());
        }
        ensure!(made >= 0, "the GPU didn't decode a frame ({made})");
        let Some(frame) = NonNull::new(frame) else {
            return Ok(None);
        };
        // SAFETY: the frame's texture, alive while the frame is.
        let texture = unsafe { ID3D11Texture2D::from_raw_borrowed(&texture) }.cloned();
        let Some(texture) = texture else {
            // SAFETY: handed out just now.
            unsafe { ice_d3d11_release(frame.as_ptr()) };
            bail!("a decoded picture without a texture");
        };
        let color = signal.color(self.color);
        self.color = Some(color);
        // 4:2:0 textures have even sides: an odd picture loses its last
        // row or column.
        let (width, height) = (size[0] & !1, size[1] & !1);
        Ok(Some(Decoded {
            width,
            height,
            frame: GpuFrame::D3d11(D3d11Frame {
                frame,
                texture,
                slice,
                width,
                height,
                ten_bit: signal.ten_bit != 0,
                color,
                orientation,
            }),
        }))
    }
}

impl Drop for D3d11Decoder {
    fn drop(&mut self) {
        // SAFETY: opened in new, closed once.
        unsafe { ice_d3d11_close(self.decoder.as_ptr()) };
    }
}
