//! FFmpeg owns the VA surfaces. Every codec and returned frame holds
//! the shared display open until FFmpeg has released its references.
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
    rc::Rc,
};

use anyhow::{Context, Result, ensure};
use libva::{Display, Surface};

use super::Unsupported;
use crate::signal::Signal;

unsafe extern "C" {
    fn ice_va_open(
        out: *mut *mut c_void,
        display: *mut c_void,
        name: *const c_char,
        width: c_int,
        height: c_int,
        fps: c_int,
        kbps: c_int,
        parameters: *const c_void,
    ) -> c_int;
    fn ice_va_send(codec: *mut c_void, packet: *const c_void) -> c_int;
    fn ice_va_receive(
        codec: *mut c_void,
        frame: *mut *mut c_void,
        surface: *mut u32,
        dims: *mut u32,
        changed: *mut c_int,
        signal: *mut Signal,
        pts: *mut i64,
    ) -> c_int;
    fn ice_va_flush(codec: *mut c_void);
    fn ice_va_close(codec: *mut c_void);
    fn ice_va_release(frame: *mut c_void);
    fn ice_va_decode(
        codec: *mut c_void,
        bytes: *const u8,
        len: c_int,
        frame: *mut *mut c_void,
        surface: *mut u32,
        dims: *mut u32,
        changed: *mut c_int,
        signal: *mut Signal,
    ) -> c_int;
    fn ice_va_refused(codec: *const c_void) -> *const c_char;
    fn ice_va_input(codec: *mut c_void, surface: *mut u32) -> c_int;
    fn ice_va_encode(codec: *mut c_void, key: c_int, bytes: *mut *const u8) -> c_int;
    fn ice_va_rate(codec: *mut c_void, kbps: c_int);
}

pub(super) struct Codec {
    raw: *mut c_void,
    display: Rc<Display>,
}

impl Drop for Codec {
    fn drop(&mut self) {
        // SAFETY: this is the unique owner of the context returned by open.
        unsafe { ice_va_close(self.raw) }
    }
}

pub(super) struct Picture {
    pub surface: Surface<()>,
    pub shown: (u32, u32),
    pub changed: bool,
    /// What the stream says of the picture's colours.
    pub signal: Signal,
    _frame: Frame,
}

/// What a file's decoder gives next.
pub(super) enum Received {
    /// A picture, with its time in the packets' units.
    Picture(Picture, i64),
    /// It wants a packet first.
    NeedsPacket,
    /// Every picture is out, after [`Codec::send`] with none.
    Drained,
}

struct Frame {
    raw: *mut c_void,
    _display: Rc<Display>,
}

impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: decode transferred one owned AVFrame to this guard.
        unsafe { ice_va_release(self.raw) }
    }
}

fn check(result: c_int, operation: &str) -> Result<c_int> {
    ensure!(result >= 0, "FFmpeg VA-API {operation} failed ({result})");
    Ok(result)
}

impl Codec {
    pub(super) fn open(
        display: Rc<Display>,
        name: &CStr,
        (w, h): (u32, u32),
        fps: u32,
        kbps: u32,
    ) -> Result<Self> {
        // SAFETY: a stream's decoder and an encoder take no parameters.
        unsafe { Self::open_with(display, name, (w, h), fps, kbps, ptr::null()) }
    }

    /// A video file's decoder, set up by its `parameters`, which gives every
    /// picture in display order with its time.
    ///
    /// # Safety
    ///
    /// `parameters` must point to a live `AVCodecParameters`, of the FFmpeg
    /// this crate links.
    pub(super) unsafe fn open_file(
        display: Rc<Display>,
        name: &CStr,
        parameters: *const c_void,
    ) -> Result<Self> {
        ensure!(!parameters.is_null(), "a video without parameters");
        // SAFETY: the caller's.
        unsafe { Self::open_with(display, name, (0, 0), 0, 0, parameters) }
    }

    /// # Safety
    ///
    /// `parameters` is null or a live `AVCodecParameters`.
    unsafe fn open_with(
        display: Rc<Display>,
        name: &CStr,
        (w, h): (u32, u32),
        fps: u32,
        kbps: u32,
        parameters: *const c_void,
    ) -> Result<Self> {
        let mut raw = ptr::null_mut();
        ensure!(
            w <= 32768 && h <= 32768 && kbps <= i32::MAX as u32 / 1000,
            "invalid encoder configuration"
        );
        let fps = i32::try_from(fps)?;
        // SAFETY: the display is retained here. The C string and output
        // pointer are valid throughout the call.
        let result = unsafe {
            ice_va_open(
                &mut raw,
                display.handle(),
                name.as_ptr(),
                w as i32,
                h as i32,
                fps,
                kbps as i32,
                parameters,
            )
        };
        check(result, "open").with_context(|| format!("opening {name:?}"))?;
        Ok(Self { raw, display })
    }

    pub(super) fn decode(&mut self, data: &[u8]) -> Result<Option<Picture>> {
        let mut frame = ptr::null_mut();
        let mut id = 0;
        let mut dims = [0; 4];
        let mut changed = 0;
        let mut signal = Signal::default();
        let len = i32::try_from(data.len())?;
        // SAFETY: the shim copies exactly len bytes and writes four dimensions,
        // one value to each of the other output pointers and `signal`, laid
        // out as its struct, on success.
        let result = unsafe {
            ice_va_decode(
                self.raw,
                data.as_ptr(),
                len,
                &mut frame,
                &mut id,
                dims.as_mut_ptr(),
                &mut changed,
                &mut signal,
            )
        };
        if result < 0 {
            self.check_refused()?;
        }
        if check(result, "decode")? == 0 {
            return Ok(None);
        }
        self.picture(frame, id, dims, changed, signal).map(Some)
    }

    /// The next packet of a video file, or none to drain the decoder at its
    /// end.
    ///
    /// # Safety
    ///
    /// `packet` is null or a live `AVPacket` of the FFmpeg this crate links.
    pub(super) unsafe fn send(&mut self, packet: *const c_void) -> Result<()> {
        // SAFETY: the caller's; the shim keeps a reference of its own.
        let result = unsafe { ice_va_send(self.raw, packet) };
        if result < 0 {
            self.check_refused()?;
        }
        check(result, "decode")?;
        Ok(())
    }

    pub(super) fn receive(&mut self) -> Result<Received> {
        let mut frame = ptr::null_mut();
        let (mut id, mut dims, mut changed) = (0, [0; 4], 0);
        let mut signal = Signal::default();
        let mut pts = 0;
        // SAFETY: the shim writes one value to each output pointer, four
        // dimensions and `signal`, laid out as its struct, with a picture.
        let result = unsafe {
            ice_va_receive(
                self.raw,
                &mut frame,
                &mut id,
                dims.as_mut_ptr(),
                &mut changed,
                &mut signal,
                &mut pts,
            )
        };
        if result < 0 {
            self.check_refused()?;
        }
        Ok(match check(result, "decode")? {
            0 => Received::NeedsPacket,
            2 => Received::Drained,
            _ => Received::Picture(self.picture(frame, id, dims, changed, signal)?, pts),
        })
    }

    /// Forgets what the decoder holds, for a move.
    pub(super) fn flush(&mut self) {
        // SAFETY: the context is live.
        unsafe { ice_va_flush(self.raw) }
    }

    /// The decoded picture of the AVFrame the shim handed over.
    fn picture(
        &self,
        frame: *mut c_void,
        id: u32,
        [w, h, cw, ch]: [u32; 4],
        changed: c_int,
        signal: Signal,
    ) -> Result<Picture> {
        let owner = Frame {
            raw: frame,
            _display: self.display.clone(),
        };
        // SAFETY: the AVFrame owns the surface until after this wrapper drops.
        let surface = unsafe { Surface::borrowed(self.display.clone(), id, (cw, ch), ()) };
        surface
            .sync()
            .context("synchronizing the decoded VA surface")?;
        Ok(Picture {
            surface,
            shown: (w, h),
            changed: changed != 0,
            signal,
            _frame: owner,
        })
    }

    /// Fails with [`Unsupported`] if the last decode met a kind of video
    /// this GPU doesn't decode.
    fn check_refused(&self) -> Result<()> {
        // SAFETY: the context is live, and the name is one of FFmpeg's
        // static strings.
        let name = unsafe { ice_va_refused(self.raw) };
        if name.is_null() {
            return Ok(());
        }
        // SAFETY: not null, so a C string that outlives the program.
        let name = unsafe { CStr::from_ptr(name) };
        Err(anyhow::Error::new(Unsupported(format!(
            "this GPU doesn't decode this stream's {} video in hardware",
            name.to_string_lossy()
        ))))
    }

    // Only the converter may see this borrowed surface. The next input or
    // encode releases FFmpeg's reference, so keep it inside this method.
    pub(super) fn encode(
        &mut self,
        size: (u32, u32),
        key: bool,
        out: &mut Vec<u8>,
        fill: impl FnOnce(&Surface<()>) -> Result<()>,
    ) -> Result<bool> {
        let mut id = 0;
        // SAFETY: the live encoder retains the frame until encode or the next input.
        check(unsafe { ice_va_input(self.raw, &mut id) }, "allocate input")?;
        {
            // SAFETY: FFmpeg owns this surface on our display for this scope.
            let surface = unsafe { Surface::borrowed(self.display.clone(), id, size, ()) };
            fill(&surface)?;
        }
        let mut data = ptr::null();
        // SAFETY: input has been filled and data receives the encoder's packet.
        let len = unsafe { ice_va_encode(self.raw, i32::from(key), &mut data) };
        let len = check(len, "encode")? as usize;
        ensure!(len > 0 && !data.is_null(), "empty VA-API packet");
        // SAFETY: the packet is valid until the next call on this encoder.
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        out.clear();
        out.extend_from_slice(crate::VideoCodec::H264.unpadded(bytes));
        Ok(is_h264_idr(bytes))
    }

    pub(super) fn rate(&mut self, kbps: u32) {
        if (1..=i32::MAX as u32 / 1000).contains(&kbps) {
            // SAFETY: the context is live and bits per second fit in an int.
            unsafe { ice_va_rate(self.raw, kbps as i32) }
        }
    }
}

#[cfg(any(test, feature = "fixtures"))]
impl Picture {
    pub(super) fn display(&self) -> &Rc<Display> {
        &self._frame._display
    }
}

/// Reports whether an Annex B H.264 access unit contains an IDR slice,
/// stopping as soon as the first VCL NAL unit is seen instead of scanning
/// the entire encoded frame.
fn is_h264_idr(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == 0 && bytes[i + 1] == 0 && bytes[i + 2] == 1 {
            let nal_type = bytes[i + 3] & 31;
            if nal_type == 5 {
                return true;
            }
            if (1..=4).contains(&nal_type) {
                return false;
            }
            i += 4;
        } else if bytes[i + 2] > 1 {
            i += 3;
        } else {
            i += 1;
        }
    }
    false
}
