//! Capturing through PipeWire, as from a compositor: a stream in this
//! process shares a VA-API surface as a DMA-BUF, fixating the modifier as a
//! compositor does, and the capture takes it, imports it and encodes it.
//! Runs where a PipeWire daemon does, and says so where none does.

use std::{
    os::fd::{AsRawFd, FromRawFd, IntoRawFd},
    sync::{Arc, mpsc},
    time::Duration,
};

use pipewire::{
    self as pw,
    context::ContextRc,
    main_loop::MainLoopRc,
    properties::properties,
    spa::{
        param::ParamType,
        pod::{Object, Pod, Property, PropertyFlags, Value},
        sys as spa_sys,
        utils::{Direction as Flow, Rectangle, SpaTypes},
    },
    stream::{StreamFlags, StreamRc, StreamState},
};

use super::{encode::*, *};
use crate::{
    GpuFrame, HwEncoder,
    frame::{DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_XRGB8888, DmabufBuffer},
    linux::screencast::{Offer, Picture, Stream, test_pods},
};

/// Whether a PipeWire daemon listens for this user.
fn pipewire_runs() -> bool {
    let dir =
        std::env::var_os("PIPEWIRE_RUNTIME_DIR").or_else(|| std::env::var_os("XDG_RUNTIME_DIR"));
    dir.is_some_and(|dir| std::path::Path::new(&dir).join("pipewire-0").exists())
}

/// The producer's format: the picture's size, and `modifiers` to fixate
/// from, or the one it fixated.
fn format(modifiers: &[u64]) -> Vec<u8> {
    let Some(Value::Object(Object {
        type_,
        id,
        mut properties,
    })) = test_pods::enum_format(DRM_FORMAT_XRGB8888, Some(modifiers))
    else {
        unreachable!()
    };
    for property in &mut properties {
        if property.key == pw::spa::param::format::FormatProperties::VideoSize.as_raw() {
            property.value = Value::Rectangle(Rectangle {
                width: WIDTH,
                height: HEIGHT,
            });
        }
    }
    test_pods::serialize(&Value::Object(Object {
        type_,
        id,
        properties,
    }))
}

/// The producer's buffers: four DMA-BUFs of one block, `stride` wide.
fn producer_buffers(stride: u32) -> Vec<u8> {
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
            int(spa_sys::SPA_PARAM_BUFFERS_size, stride * HEIGHT),
            int(spa_sys::SPA_PARAM_BUFFERS_stride, stride),
            int(
                spa_sys::SPA_PARAM_BUFFERS_dataType,
                1 << spa_sys::SPA_DATA_DmaBuf,
            ),
        ],
    }))
}

/// Shares `buffer` as a PipeWire video source, thirty times a second,
/// until `quit` says; sends its node id once it has one.
fn produce(buffer: Arc<DmabufBuffer>, node: mpsc::Sender<u32>, quit: pw::channel::Receiver<()>) {
    pw::init();
    let main_loop = MainLoopRc::new(None).unwrap();
    let context = ContextRc::new(&main_loop, None).unwrap();
    let core = context.connect_rc(None).unwrap();
    let stream = StreamRc::new(
        core,
        "Icebreak test screen",
        properties! {
            *pw::keys::MEDIA_CLASS => "Video/Source",
            *pw::keys::MEDIA_TYPE => "Video",
        },
    )
    .unwrap();
    let (modifier, stride) = (buffer.modifier, buffer.planes[0].stride);
    let _listener = stream
        .add_local_listener_with_user_data(buffer)
        .state_changed(move |stream, _, _, now| {
            if matches!(now, StreamState::Paused | StreamState::Streaming) {
                let _ = node.send(stream.node_id());
            }
        })
        .param_changed(move |stream, _, id, param| {
            let Some(param) = param.filter(|_| id == ParamType::Format.as_raw()) else {
                return;
            };
            let offer = Offer {
                formats: vec![(DRM_FORMAT_XRGB8888, vec![modifier])],
            };
            // A compositor fixates the modifier it allocates in, then
            // gives DMA-BUFs.
            let reply = if matches!(offer.chosen(param), Some(test_pods::Chosen::Unfixed)) {
                format(&[modifier])
            } else {
                producer_buffers(stride)
            };
            stream
                .update_params(&mut [Pod::from_bytes(&reply).unwrap()])
                .unwrap();
        })
        .add_buffer(|_, buffer: &mut Arc<DmabufBuffer>, pw_buffer| {
            let plane = &buffer.planes[0];
            // SAFETY: the stream's new buffer, whose data the producer
            // fills in.
            unsafe {
                let data = &mut *(*(*pw_buffer).buffer).datas;
                data.type_ = spa_sys::SPA_DATA_DmaBuf;
                data.flags = spa_sys::SPA_DATA_FLAG_READABLE;
                data.fd = i64::from(plane.fd.try_clone().unwrap().into_raw_fd());
                data.mapoffset = 0;
                data.maxsize = plane.stride * buffer.height + plane.offset;
                data.data = std::ptr::null_mut();
            }
        })
        .remove_buffer(|_, _, pw_buffer| {
            // SAFETY: the file add_buffer gave it.
            unsafe {
                let data = &*(*(*pw_buffer).buffer).datas;
                drop(std::os::fd::OwnedFd::from_raw_fd(data.fd as i32));
            }
        })
        .process(|stream, buffer| {
            let plane = &buffer.planes[0];
            // SAFETY: dequeued, filled and queued straight back.
            unsafe {
                let pw_buffer = stream.dequeue_raw_buffer();
                if pw_buffer.is_null() {
                    return;
                }
                let data = &mut *(*(*pw_buffer).buffer).datas;
                let chunk = &mut *data.chunk;
                chunk.offset = plane.offset;
                chunk.stride = plane.stride as i32;
                chunk.size = plane.stride * buffer.height;
                chunk.flags = 0;
                stream.queue_raw_buffer(pw_buffer);
            }
        })
        .register()
        .unwrap();
    // Two modifiers, so the compositor's side fixates.
    let offered = format(&[modifier, DRM_FORMAT_MOD_LINEAR]);
    stream
        .connect(
            Flow::Output,
            None,
            StreamFlags::DRIVER | StreamFlags::ALLOC_BUFFERS,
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

#[test]
fn captures_a_dmabuf_through_pipewire_and_encodes_it() {
    if !pipewire_runs() {
        eprintln!("no PipeWire daemon: capture not tested");
        return;
    }
    let Some((node, _)) = gpus()
        .into_iter()
        .find(|(_, capabilities)| capabilities.has(VideoCodec::H264, Direction::Encode))
    else {
        eprintln!("no GPU encodes H264 in hardware");
        return;
    };
    let display = open(&node).unwrap();
    let (_source, buffer) = captured(&display);
    let offer = Offer {
        formats: capture_formats(&display),
    };
    assert!(
        offer.formats[0].1.contains(&buffer.modifier),
        "VA-API exports in {:#x}, which it doesn't import",
        buffer.modifier
    );
    let (node_id, nodes) = mpsc::channel();
    let (quit, quits) = pw::channel::channel();
    let producer = std::thread::spawn({
        let buffer = buffer.clone();
        move || produce(buffer, node_id, quits)
    });
    let target = nodes.recv_timeout(Duration::from_secs(5)).unwrap();

    let capture = Stream::connect(None, target, offer).unwrap();
    let mut encoder =
        VaapiEncoder::new(&node, VideoCodec::H264, (WIDTH, HEIGHT), 30, 2000).unwrap();
    let mut decoder = VaapiDecoder::new(&node, VideoCodec::H264, &[]).unwrap();
    let (mut out, mut newest) = (Vec::new(), None);
    for index in 0..3 {
        let picture = capture
            .take(Duration::from_secs(5))
            .unwrap_or_else(|| panic!("no picture came: {:?}", capture.ended()));
        let Picture::Dmabuf(frame) = picture else {
            panic!("shared memory, not a DMA-BUF");
        };
        assert_eq!(
            (frame.buffer.fourcc, frame.buffer.modifier),
            (DRM_FORMAT_XRGB8888, buffer.modifier)
        );
        assert_eq!(frame.buffer.planes[0].stride, buffer.planes[0].stride);
        assert_ne!(
            frame.buffer.planes[0].fd.as_raw_fd(),
            buffer.planes[0].fd.as_raw_fd()
        );
        let keyframe = encoder
            .encode(&GpuFrame::Dmabuf(frame), index == 0, &mut out)
            .unwrap();
        assert_eq!(keyframe, index == 0);
        if let Some(decoded) = decoder.decode(&out, Orientation::default()).unwrap() {
            let GpuFrame::Dmabuf(picture) = decoded.frame;
            newest = Some(picture);
        }
    }
    assert_eq!(capture.size(), Some((WIDTH, HEIGHT)));
    assert_quarters(
        &decoder,
        newest.expect("a picture decoded").buffer.id,
        (WIDTH, HEIGHT),
    );
    drop(capture);
    quit.send(()).unwrap();
    producer.join().unwrap();
}
