//! Cameras on Windows, through libwebrtc's capture module
//! (`native/camera.cc`) and DirectShow, which converts each frame into the
//! same two I420 buffers.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

use anyhow::{Context, Result, bail};

use super::{Sink, Size};
use icebreak_model::{
    picture::{I420, RawPicture},
    voice::Device,
};

#[repr(C)]
struct RawCamera {
    _private: [u8; 0],
}

type RawSink = extern "C" fn(user: *mut c_void, picture: *const RawPicture);

type RawEach = extern "C" fn(user: *mut c_void, name: *const c_char, id: *const c_char);

unsafe extern "C" {
    fn icebreak_camera_list(each: RawEach, user: *mut c_void);
    fn icebreak_camera_open(
        id: *const c_char,
        width: c_int,
        height: c_int,
        fps: c_int,
        frame: RawSink,
        user: *mut c_void,
    ) -> *mut RawCamera;
    fn icebreak_camera_close(camera: *mut RawCamera);
}

extern "C" fn listed(user: *mut c_void, name: *const c_char, id: *const c_char) {
    // SAFETY: `user` is the list being filled, and both strings are
    // terminated, for this call.
    let devices = unsafe { &mut *user.cast::<Vec<Device>>() };
    let text = |chars| {
        // SAFETY: both strings are terminated, as above.
        unsafe { CStr::from_ptr(chars) }
            .to_string_lossy()
            .into_owned()
    };
    devices.push(Device {
        id: text(id),
        name: text(name),
    });
}

/// Adds each camera, from one look at the devices: each look opens
/// every video device the system has.
pub(super) fn list(devices: &mut Vec<Device>) {
    // SAFETY: the list outlives the call, which calls back only during it.
    unsafe { icebreak_camera_list(listed, std::ptr::from_mut(devices).cast()) };
}

/// A camera filming through the module until dropped.
pub(super) struct Camera {
    raw: *mut RawCamera,
    /// Where the module sends pictures; it must outlive the camera.
    _sink: Box<Sink>,
}

// SAFETY: the camera is only opened and closed through this handle, from
// whichever thread holds it; pictures arrive on the module's own thread.
unsafe impl Send for Camera {}

extern "C" fn deliver(user: *mut c_void, picture: *const RawPicture) {
    // SAFETY: `user` is the camera's boxed sink, alive until the camera
    // closes, which waits for its thread; the planes last for this call.
    let sink = unsafe { &mut *user.cast::<Sink>() };
    // SAFETY: the picture and its planes last for this call, as above.
    if let Some(picture) = unsafe { picture.as_ref().and_then(|raw| I420::from_raw(raw)) } {
        sink(&picture);
    }
}

impl Camera {
    pub(super) fn open(id: &str, (width, height, fps): Size, sink: Sink) -> Result<Self> {
        let id = CString::new(id).context("not a camera id")?;
        let mut sink = Box::new(sink);
        let user = std::ptr::from_mut::<Sink>(sink.as_mut()).cast::<c_void>();
        // SAFETY: the id is terminated, and `user` stays boxed until the
        // camera closes.
        let raw = unsafe {
            icebreak_camera_open(
                id.as_ptr(),
                width as c_int,
                height as c_int,
                fps as c_int,
                deliver,
                user,
            )
        };
        if raw.is_null() {
            bail!("Could not start your camera. It may be in use by another app.");
        }
        Ok(Self { raw, _sink: sink })
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: opened by icebreak_camera_open and closed once; no picture
        // arrives after this returns, so the sink can go.
        unsafe { icebreak_camera_close(self.raw) };
    }
}
