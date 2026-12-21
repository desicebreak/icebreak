//! A PipeWire camera in this process, for tests and measurements on
//! machines without one: a node that films the test picture in YUY2,
//! NV12 or I420, in shared memory, thirty times a second, as the session manager's
//! node for a webcam does.

use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::Duration,
};

use anyhow::{Context as _, Result};
use pipewire::{
    self as pw,
    context::ContextRc,
    main_loop::MainLoopRc,
    properties::properties,
    spa::{
        param::{ParamType, format::FormatProperties},
        pod::{Object, Pod, Property, PropertyFlags, Value},
        sys as spa_sys,
        utils::{Direction, Rectangle, SpaTypes},
    },
    stream::{StreamFlags, StreamRc, StreamState},
};

use crate::linux::screencast::test_pods;

/// A running camera; dropping it unplugs it.
pub struct TestCamera {
    /// Its node's name, as [`crate::linux::screencast::cameras`] lists it.
    pub id: String,
    pub node: u32,
    quit: pw::channel::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

/// What the camera films: the picture's bytes and its rows' length.
struct Film {
    bytes: Vec<u8>,
    stride: u32,
}

impl TestCamera {
    /// Films the test picture at `size` in `fourcc`: YUYV, NV12 or YUV420.
    pub fn start(fourcc: u32, size: (u32, u32)) -> Result<Self> {
        crate::linux::screencast::load()?;
        static MADE: AtomicU32 = AtomicU32::new(0);
        let id = format!(
            "icebreak-test-camera-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        );
        let (node, nodes) = mpsc::channel();
        let (quit, quits) = pw::channel::channel();
        let thread = std::thread::spawn({
            let id = id.clone();
            move || film(&id, fourcc, size, node, quits)
        });
        let node = nodes
            .recv_timeout(Duration::from_secs(5))
            .context("the test camera got no PipeWire node")?;
        Ok(Self {
            id,
            node,
            quit,
            thread: Some(thread),
        })
    }
}

impl Drop for TestCamera {
    fn drop(&mut self) {
        let _ = self.quit.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The camera's one format: `fourcc` at `size` in shared memory.
fn format(fourcc: u32, (width, height): (u32, u32)) -> Vec<u8> {
    let Some(Value::Object(mut object)) = test_pods::enum_format(fourcc, None) else {
        unreachable!("a format PipeWire names")
    };
    for property in &mut object.properties {
        if property.key == FormatProperties::VideoSize.as_raw() {
            property.value = Value::Rectangle(Rectangle { width, height });
        }
    }
    test_pods::serialize(&Value::Object(object))
}

/// Four buffers of shared memory, one block of `size` bytes each.
fn buffers(size: u32, stride: u32) -> Vec<u8> {
    let int = |key, value: u32| Property {
        key,
        flags: PropertyFlags::empty(),
        value: Value::Int(value as i32),
    };
    test_pods::serialize(&Value::Object(Object {
        type_: SpaTypes::ObjectParamBuffers.as_raw(),
        id: ParamType::Buffers.as_raw(),
        properties: vec![
            int(spa_sys::SPA_PARAM_BUFFERS_buffers, 4),
            int(spa_sys::SPA_PARAM_BUFFERS_blocks, 1),
            int(spa_sys::SPA_PARAM_BUFFERS_size, size),
            int(spa_sys::SPA_PARAM_BUFFERS_stride, stride),
            int(
                spa_sys::SPA_PARAM_BUFFERS_dataType,
                (1 << spa_sys::SPA_DATA_MemFd) | (1 << spa_sys::SPA_DATA_MemPtr),
            ),
        ],
    }))
}

/// Films until `quit` says; sends its node id once it has one.
fn film(
    id: &str,
    fourcc: u32,
    size: (u32, u32),
    node: mpsc::Sender<u32>,
    quit: pw::channel::Receiver<()>,
) {
    pw::init();
    let main_loop = MainLoopRc::new(None).unwrap();
    let context = ContextRc::new(&main_loop, None).unwrap();
    let core = context.connect_rc(None).unwrap();
    let stream = StreamRc::new(
        core,
        "Icebreak test camera",
        properties! {
            *pw::keys::MEDIA_CLASS => "Video/Source",
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_ROLE => "Camera",
            *pw::keys::NODE_NAME => id,
            *pw::keys::NODE_DESCRIPTION => "Icebreak test camera",
        },
    )
    .unwrap();
    let (bytes, stride) = super::filmed(fourcc, size.0, size.1);
    let total = bytes.len() as u32;
    let _listener = stream
        .add_local_listener_with_user_data(Film { bytes, stride })
        .state_changed(move |stream, _, _, now| {
            if matches!(now, StreamState::Paused | StreamState::Streaming) {
                let _ = node.send(stream.node_id());
            }
        })
        .param_changed(move |stream, _, id, param| {
            if param.is_none() || id != ParamType::Format.as_raw() {
                return;
            }
            let reply = buffers(total, stride);
            stream
                .update_params(&mut [Pod::from_bytes(&reply).unwrap()])
                .unwrap();
        })
        .process(|stream, film| {
            // SAFETY: dequeued, filled within its mapped size and queued
            // straight back.
            unsafe {
                let pw_buffer = stream.dequeue_raw_buffer();
                if pw_buffer.is_null() {
                    return;
                }
                let data = &mut *(*(*pw_buffer).buffer).datas;
                let size = film.bytes.len().min(data.maxsize as usize);
                if !data.data.is_null() {
                    std::ptr::copy_nonoverlapping(film.bytes.as_ptr(), data.data.cast(), size);
                }
                let chunk = &mut *data.chunk;
                chunk.offset = 0;
                chunk.stride = film.stride as i32;
                chunk.size = size as u32;
                chunk.flags = 0;
                stream.queue_raw_buffer(pw_buffer);
            }
        })
        .register()
        .unwrap();
    let offered = format(fourcc, size);
    stream
        .connect(
            Direction::Output,
            None,
            StreamFlags::DRIVER | StreamFlags::MAP_BUFFERS,
            &mut [Pod::from_bytes(&offered).unwrap()],
        )
        .unwrap();
    let timer = main_loop.loop_().add_timer(move |_| {
        let _ = stream.trigger_process();
    });
    timer
        .update_timer(
            Some(Duration::from_millis(1)),
            Some(Duration::from_millis(33)),
        )
        .into_sync_result()
        .unwrap();
    let _quit = quit.attach(main_loop.loop_(), {
        let main_loop = main_loop.clone();
        move |()| main_loop.quit()
    });
    main_loop.run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        frame::{DRM_FORMAT_NV12, DRM_FORMAT_YUV420, DRM_FORMAT_YUYV},
        linux::{
            screencast::{Offer, Picture, Stream, cameras},
            test_screen::{HEIGHT, WIDTH, filmed, pipewire_runs},
        },
    };

    /// A camera PipeWire lists is filmed in shared memory, byte for byte,
    /// in the format it films.
    #[test]
    fn films_a_pipewire_camera() {
        if !pipewire_runs() {
            eprintln!("no PipeWire: nothing filmed");
            return;
        }
        for fourcc in [DRM_FORMAT_YUYV, DRM_FORMAT_NV12, DRM_FORMAT_YUV420] {
            let camera = TestCamera::start(fourcc, (WIDTH, HEIGHT)).unwrap();
            let listed = cameras().unwrap();
            let found = listed.iter().find(|listed| listed.id == camera.id);
            let found = found.unwrap_or_else(|| panic!("{} not in {listed:?}", camera.id));
            assert_eq!(found.name, "Icebreak test camera");
            let offer = Offer {
                formats: vec![
                    (DRM_FORMAT_NV12, vec![]),
                    (DRM_FORMAT_YUYV, vec![]),
                    (DRM_FORMAT_YUV420, vec![]),
                ],
                camera: Some((1280, 720, 30)),
            };
            let stream = Stream::connect(None, found.node, offer).unwrap();
            let Some(Picture::Memory(frame)) = stream.take(Duration::from_secs(5)) else {
                panic!("{fourcc:#x}: no picture in shared memory");
            };
            assert_eq!(
                (frame.fourcc, frame.width, frame.height),
                (fourcc, WIDTH, HEIGHT)
            );
            let (bytes, stride) = filmed(fourcc, WIDTH, HEIGHT);
            assert_eq!(frame.stride, stride);
            assert!(
                frame.bytes() == bytes.as_slice(),
                "{fourcc:#x}: the bytes filmed"
            );
        }
    }
}
