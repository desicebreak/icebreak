//! NVENC reading NV12 textures on the Direct3D 11 device a screen is captured
//! with (`native/hwenc_d3d11.c`): a GPU share on Windows, whose pictures never
//! reach the processor.

use std::{
    ffi::{CStr, c_char, c_int, c_long, c_uchar, c_uint, c_ulong, c_void},
    sync::Arc,
};

use anyhow::{Result, bail};

use super::{
    Effort, Encoder, Frame, Pool, Raw, icebreak_hwenc_drain, icebreak_hwenc_error,
    icebreak_hwenc_free, icebreak_hwenc_set_bitrate,
};
use icebreak_discord_voice_net::rtp::Codec;

unsafe extern "C" {
    fn icebreak_hwenc_d3d11_new(
        codec: c_uint,
        device: *mut c_void,
        width: c_uint,
        height: c_uint,
        fps: c_uint,
        kbps: c_uint,
        high_quality: c_uint,
        report: *mut c_char,
        report_size: usize,
    ) -> *mut Raw;
    fn icebreak_hwenc_d3d11_encode(
        encoder: *mut Raw,
        texture: *mut c_void,
        keyframe: c_int,
        is_key: *mut c_int,
    ) -> c_long;
}

/// The encoder has no pictures in memory to take: only textures.
#[allow(clippy::too_many_arguments, reason = "the encoders' common signature")]
unsafe extern "C" fn no_planes(
    _: *mut Raw,
    _: *const c_uchar,
    _: c_int,
    _: *const c_uchar,
    _: c_int,
    _: *const c_uchar,
    _: c_int,
    _: std::ffi::c_longlong,
    _: c_ulong,
    _: c_int,
    _: *mut c_int,
) -> c_long {
    -1
}

impl Encoder {
    /// NVENC for `width` by `height` textures of `device`, an
    /// `ID3D11Device`. The encoder keeps its own reference to the device.
    ///
    /// # Safety
    ///
    /// `device` is a live `ID3D11Device` with multithread protection, and each
    /// texture given to [`Encoder::encode_texture`] is its own.
    #[allow(clippy::too_many_arguments, reason = "the C function's parameters")]
    pub(crate) unsafe fn on_device(
        codec: Codec,
        device: *mut c_void,
        width: u32,
        height: u32,
        fps: u32,
        kbps: u32,
        effort: Effort,
    ) -> Result<Self> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            bail!("{codec:?} textures need an even size, not {width}x{height}");
        }
        let id = match codec {
            Codec::H264 => 0,
            Codec::H265 => 1,
            Codec::Av1 => 2,
            Codec::Vp8 | Codec::Vp9 => bail!("NVENC has no {codec:?}"),
        };
        let mut report: [c_char; 320] = [0; 320];
        // SAFETY: the caller's device; the report is writable.
        let raw = unsafe {
            icebreak_hwenc_d3d11_new(
                id,
                device,
                width,
                height,
                fps,
                kbps,
                c_uint::from(effort == Effort::High),
                report.as_mut_ptr(),
                report.len(),
            )
        };
        // SAFETY: the C side always NUL-terminates this buffer.
        let report = unsafe { CStr::from_ptr(report.as_ptr()) }.to_string_lossy();
        if raw.is_null() {
            bail!("NVENC didn't open for {codec:?} on the capture's card: {report}");
        }
        let pixels = (width * height) as usize;
        Ok(Self {
            raw,
            codec,
            effort,
            engine: report.into_owned(),
            encode: no_planes,
            drain: icebreak_hwenc_drain,
            set_bitrate: icebreak_hwenc_set_bitrate,
            free: icebreak_hwenc_free,
            kbps,
            width,
            height,
            fps,
            planes: Vec::new(),
            out: Arc::new(Pool::new(pixels * 2 + 4096)),
        })
    }

    /// Encodes an NV12 `ID3D11Texture2D` of the encoder's size, like
    /// [`Self::encode`].
    ///
    /// # Safety
    ///
    /// The encoder was opened by [`Encoder::on_device`], and `texture` is an
    /// NV12 texture of its size on that device.
    pub(crate) unsafe fn encode_texture(
        &mut self,
        texture: *mut c_void,
        keyframe: bool,
    ) -> Result<Option<Frame>> {
        let mut is_key: c_int = 0;
        // SAFETY: the caller's texture, on the encoder's device.
        let written = unsafe {
            icebreak_hwenc_d3d11_encode(self.raw, texture, c_int::from(keyframe), &mut is_key)
        };
        match written {
            ..0 => {
                let mut report = [0; 256];
                // SAFETY: the buffer is writable, and the native encoder's
                // error belongs to the encode call above on this thread.
                unsafe {
                    icebreak_hwenc_error(written as c_int, report.as_mut_ptr(), report.len());
                }
                // SAFETY: the native formatter always NUL-terminates this.
                let detail = unsafe { CStr::from_ptr(report.as_ptr()) }.to_string_lossy();
                bail!("{:?} encoding failed ({written}): {detail}", self.codec);
            }
            0 => self.collect(None),
            _ => self.collect(Some((written as usize, is_key != 0))),
        }
    }
}
