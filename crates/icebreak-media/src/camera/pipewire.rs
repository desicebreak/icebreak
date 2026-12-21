//! Cameras on Linux, through PipeWire: the session manager's node for each
//! V4L2 or libcamera device, filmed in shared memory on a thread of the
//! camera's own. Each picture goes on as the camera filmed it, YUY2, NV12
//! or I420, to an encoder that uploads and converts it on the GPU; one that
//! wants I420 on the CPU, as LiveKit's does, gets it through libyuv.

use std::{ffi::c_int, sync::atomic::Ordering, time::Duration};

use anyhow::{Context as _, Result};
use icebreak_media_hw::{
    frame::{DRM_FORMAT_NV12, DRM_FORMAT_YUV420, DRM_FORMAT_YUYV, Shared},
    linux::screencast::{self, Offer, Picture, Stream},
};
use icebreak_model::{picture::I420, voice::Device};

use super::{Camera, MakeRawSink, RawSink, Sink, Size};

/// What a camera is asked to film in, most wanted first: what webcams
/// film without compressing, all of which the GPU's encoders take.
const FORMATS: [u32; 3] = [DRM_FORMAT_NV12, DRM_FORMAT_YUYV, DRM_FORMAT_YUV420];

/// How long the camera's thread waits for a picture before it looks
/// whether it's told to stop.
const POLL: Duration = Duration::from_millis(100);

unsafe extern "C" {
    // libyuv's, in libwebrtc's archive.
    #[link_name = "YUY2ToI420"]
    fn yuy2_to_i420(
        yuy2: *const u8,
        yuy2_stride: c_int,
        y: *mut u8,
        y_stride: c_int,
        u: *mut u8,
        u_stride: c_int,
        v: *mut u8,
        v_stride: c_int,
        width: c_int,
        height: c_int,
    ) -> c_int;
    #[link_name = "NV12ToI420"]
    fn nv12_to_i420(
        y_in: *const u8,
        y_in_stride: c_int,
        uv: *const u8,
        uv_stride: c_int,
        y: *mut u8,
        y_stride: c_int,
        u: *mut u8,
        u_stride: c_int,
        v: *mut u8,
        v_stride: c_int,
        width: c_int,
        height: c_int,
    ) -> c_int;
}

/// Adds each camera PipeWire has.
pub(super) fn list(devices: &mut Vec<Device>) {
    crate::pipewire::ready();
    match screencast::cameras() {
        Ok(cameras) => devices.extend(cameras.into_iter().map(|camera| Device {
            id: camera.id,
            name: camera.name,
        })),
        Err(error) => tracing::info!(error = format!("{error:#}"), "no cameras listed"),
    }
}

/// Connects to the camera `id`'s PipeWire node, asking for pictures at
/// most `size`, in shared memory: the stream, and the camera's name.
pub(crate) fn connect(id: &str, size: Size) -> Result<(Stream, String)> {
    crate::pipewire::ready();
    let cameras = screencast::cameras()?;
    let camera = cameras
        .iter()
        .find(|camera| camera.id == id)
        .context("That camera is gone. Connect it and try again.")?;
    let stream = Stream::connect(None, camera.node, offer(size))
        .context("Could not start your camera. It may be in use by another app.")?;
    Ok((stream, camera.name.clone()))
}

/// What a camera is asked for: [`FORMATS`] at most `size`.
pub(crate) fn offer(size: Size) -> Offer {
    Offer {
        formats: FORMATS.iter().map(|&fourcc| (fourcc, vec![])).collect(),
        camera: Some(size),
    }
}

/// Films the camera `id` at most `size` into the sink `make` makes on the
/// camera's thread, until dropped.
pub(super) fn film(id: &str, size: Size, make: MakeRawSink) -> Result<Camera> {
    let (stream, _) = connect(id, size)?;
    let camera = Camera::spawn(move |stop| {
        let mut sink = make();
        while !stop.load(Ordering::Relaxed) {
            match stream.take(POLL) {
                Some(Picture::Memory(frame)) => sink(&Shared {
                    fourcc: frame.fourcc,
                    width: frame.width,
                    height: frame.height,
                    stride: frame.stride,
                    bytes: frame.bytes(),
                }),
                // Asked for in shared memory only.
                Some(Picture::Dmabuf(_)) => {}
                None => {
                    if let Some(ended) = stream.ended() {
                        tracing::warn!(%ended, "the camera stopped");
                        return;
                    }
                }
            }
        }
    })?;
    Ok(camera)
}

/// A sink for pictures as a camera films them that hands `sink` each in
/// I420, converted by libyuv where it isn't.
pub(super) fn to_i420(mut sink: Sink) -> RawSink {
    let mut planes = Vec::new();
    Box::new(move |picture: &Shared<'_>| {
        let (width, height) = (picture.width, picture.height);
        let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
        let strides = [picture.stride, picture.stride / 2, picture.stride / 2];
        if picture.fourcc == DRM_FORMAT_YUV420 {
            let luma = (strides[0] * height) as usize;
            let chroma = (strides[1] * half_height) as usize;
            let Some(bytes) = picture.bytes.get(..luma + 2 * chroma) else {
                return;
            };
            let (y, rest) = bytes.split_at(luma);
            let (u, v) = rest.split_at(chroma);
            sink(&I420 {
                width,
                height,
                y,
                u,
                v,
                strides,
            });
            return;
        }
        let chroma = (half_width * half_height) as usize;
        planes.resize((width * height) as usize + 2 * chroma, 0);
        let (y, rest) = planes.split_at_mut((width * height) as usize);
        let (u, v) = rest.split_at_mut(chroma);
        let (to_y, to_u, to_v) = (y.as_mut_ptr(), u.as_mut_ptr(), v.as_mut_ptr());
        let (stride, size) = (picture.stride as c_int, (width as c_int, height as c_int));
        let wanted = match picture.fourcc {
            DRM_FORMAT_YUYV => (picture.stride * height) as usize,
            DRM_FORMAT_NV12 => (picture.stride * (height + half_height)) as usize,
            _ => return,
        };
        if picture.bytes.len() < wanted {
            return;
        }
        let from = picture.bytes.as_ptr();
        // SAFETY: the picture holds `wanted` bytes, its rows `stride` long,
        // and the planes are as large as `width` by `height` in I420 needs.
        let converted = unsafe {
            if picture.fourcc == DRM_FORMAT_YUYV {
                yuy2_to_i420(
                    from,
                    stride,
                    to_y,
                    width as c_int,
                    to_u,
                    half_width as c_int,
                    to_v,
                    half_width as c_int,
                    size.0,
                    size.1,
                )
            } else {
                nv12_to_i420(
                    from,
                    stride,
                    from.add((picture.stride * height) as usize),
                    stride,
                    to_y,
                    width as c_int,
                    to_u,
                    half_width as c_int,
                    to_v,
                    half_width as c_int,
                    size.0,
                    size.1,
                )
            }
        };
        if converted != 0 {
            return;
        }
        sink(&I420 {
            width,
            height,
            y,
            u,
            v,
            strides: [width, half_width, half_width],
        });
    })
}
