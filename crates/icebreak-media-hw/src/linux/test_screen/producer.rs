//! A PipeWire video source in this process that shares the test picture
//! as a compositor shares a screen: it offers its DMA-BUF in two modifiers,
//! fixates the one it has once the capture has seen both, and queues a
//! picture thirty times a second.

use std::{
    os::fd::{FromRawFd, IntoRawFd},
    sync::{Arc, mpsc},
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
        pod::{ChoiceValue, Object, Pod, Property, PropertyFlags, Value},
        sys as spa_sys,
        utils::{Choice, ChoiceEnum, ChoiceFlags, Direction, Id, Rectangle, SpaTypes},
    },
    stream::{StreamFlags, StreamRc, StreamState},
};

use crate::{
    frame::{DRM_FORMAT_MOD_LINEAR, DmabufBuffer},
    linux::screencast::{Offer, test_pods},
};

/// A running source; dropping it stops it.
pub struct Producer {
    /// Its PipeWire node, for a capture to connect to.
    pub node: u32,
    quit: pw::channel::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Producer {
    /// Shares `buffer`, a picture of any size and RGB format.
    pub fn start(buffer: Arc<DmabufBuffer>) -> Result<Self> {
        Self::run(buffer, None, 32)
    }

    /// Shares `buffer` with never more than two buffers to draw into.
    pub fn with_two(buffer: Arc<DmabufBuffer>) -> Result<Self> {
        Self::run(buffer, None, 2)
    }

    /// Shares `buffer`, saying its `(transfer, primaries)`, in SPA's
    /// numbers, and insisting on a capture that understands them.
    pub fn saying(buffer: Arc<DmabufBuffer>, colours: Option<(u32, u32)>) -> Result<Self> {
        Self::run(buffer, colours, 32)
    }

    fn run(buffer: Arc<DmabufBuffer>, colours: Option<(u32, u32)>, most: i32) -> Result<Self> {
        crate::linux::screencast::load()?;
        let (node, nodes) = mpsc::channel();
        let (quit, quits) = pw::channel::channel();
        let thread = std::thread::spawn(move || produce(buffer, colours, most, node, quits));
        let node = nodes
            .recv_timeout(Duration::from_secs(5))
            .context("the test screen got no PipeWire node")?;
        Ok(Self {
            node,
            quit,
            thread: Some(thread),
        })
    }
}

impl Drop for Producer {
    fn drop(&mut self) {
        let _ = self.quit.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Whether a PipeWire daemon listens for this user.
pub fn pipewire_runs() -> bool {
    let dir =
        std::env::var_os("PIPEWIRE_RUNTIME_DIR").or_else(|| std::env::var_os("XDG_RUNTIME_DIR"));
    dir.is_some_and(|dir| std::path::Path::new(&dir).join("pipewire-0").exists())
}

/// The producer's format: the picture's fourcc, `(width, height)` and
/// colours, and `modifiers` to fixate from, or the one it fixated.
fn format(
    fourcc: u32,
    modifiers: &[u64],
    (width, height): (u32, u32),
    colours: Option<(u32, u32)>,
) -> Vec<u8> {
    let Some(Value::Object(Object {
        type_,
        id,
        mut properties,
    })) = test_pods::enum_format(fourcc, Some(modifiers))
    else {
        unreachable!()
    };
    for property in &mut properties {
        if property.key == FormatProperties::VideoSize.as_raw() {
            property.value = Value::Rectangle(Rectangle { width, height });
        }
    }
    if let Some((transfer, primaries)) = colours {
        let said = |key: FormatProperties, value| Property {
            key: key.as_raw(),
            flags: PropertyFlags::MANDATORY,
            value: Value::Id(Id(value)),
        };
        properties.push(said(FormatProperties::VideoTransferFunction, transfer));
        properties.push(said(FormatProperties::VideoColorPrimaries, primaries));
    }
    test_pods::serialize(&Value::Object(Object {
        type_,
        id,
        properties,
    }))
}

/// The producer's buffers: DMA-BUFs of one block, `stride` wide and `height`
/// rows tall, two of them unless the capture asks for more, and never more
/// than `most`, as xdg-desktop-portal-wlr offers them.
fn producer_buffers(stride: u32, height: u32, most: i32) -> Vec<u8> {
    let int = |key, value: u32| Property {
        key,
        flags: PropertyFlags::empty(),
        value: Value::Int(value as i32),
    };
    test_pods::serialize(&Value::Object(Object {
        type_: SpaTypes::ObjectParamBuffers.as_raw(),
        id: ParamType::Buffers.as_raw(),
        properties: vec![
            Property {
                key: spa_sys::SPA_PARAM_BUFFERS_buffers,
                flags: PropertyFlags::empty(),
                value: Value::Choice(ChoiceValue::Int(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Range {
                        default: 2,
                        min: 2,
                        max: most,
                    },
                ))),
            },
            int(spa_sys::SPA_PARAM_BUFFERS_blocks, 1),
            int(spa_sys::SPA_PARAM_BUFFERS_size, stride * height),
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
fn produce(
    buffer: Arc<DmabufBuffer>,
    colours: Option<(u32, u32)>,
    most: i32,
    node: mpsc::Sender<u32>,
    quit: pw::channel::Receiver<()>,
) {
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
    let (modifier, stride) = (buffer.modifier(), buffer.planes[0].stride);
    let size = (buffer.width, buffer.height);
    let fourcc = buffer.fourcc;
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
                formats: vec![(fourcc, vec![modifier])],
                camera: None,
            };
            // A compositor fixates the modifier it allocates in, then
            // gives DMA-BUFs.
            let reply = if matches!(offer.chosen(param), Some(test_pods::Chosen::Unfixed)) {
                format(fourcc, &[modifier], size, colours)
            } else {
                producer_buffers(stride, size.1, most)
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
    let offered = format(fourcc, &[modifier, DRM_FORMAT_MOD_LINEAR], size, colours);
    stream
        .connect(
            Direction::Output,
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
