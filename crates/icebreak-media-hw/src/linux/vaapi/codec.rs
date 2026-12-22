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
    ) -> c_int;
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
        let [w, h, cw, ch] = dims;
        let owner = Frame {
            raw: frame,
            _display: self.display.clone(),
        };
        // SAFETY: the AVFrame owns the surface until after this wrapper drops.
        let surface = unsafe { Surface::borrowed(self.display.clone(), id, (cw, ch), ()) };
        surface
            .sync()
            .context("synchronizing the decoded VA surface")?;
        Ok(Some(Picture {
            surface,
            shown: (w, h),
            changed: changed != 0,
            signal,
            _frame: owner,
        }))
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
        Ok(bytes
            .windows(4)
            .any(|s| s[..3] == [0, 0, 1] && s[3] & 31 == 5))
    }

    pub(super) fn rate(&mut self, kbps: u32) {
        if (1..=i32::MAX as u32 / 1000).contains(&kbps) {
            // SAFETY: the context is live and bits per second fit in an int.
            unsafe { ice_va_rate(self.raw, kbps as i32) }
        }
    }
}

#[cfg(test)]
impl Picture {
    pub(super) fn display(&self) -> &Rc<Display> {
        &self._frame._display
    }
}
