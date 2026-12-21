//! Capturing through PipeWire, as from a compositor: the test screen's
//! PipeWire source shares a VA-API surface as a DMA-BUF, fixating the
//! modifier as a compositor does, and the capture takes it, imports it and
//! encodes it. Runs where a PipeWire daemon does, and says so where none
//! does.

use std::{os::fd::AsRawFd, time::Duration};

use super::{encode::assert_quarters, *};
use crate::{
    GpuFrame, HwEncoder,
    frame::DRM_FORMAT_XRGB8888,
    linux::{
        screencast::{Offer, Picture, Stream},
        test_screen::{self, HEIGHT, Producer, WIDTH},
    },
};

#[test]
fn captures_a_dmabuf_through_pipewire_and_encodes_it() {
    if !test_screen::pipewire_runs() {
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
    let (_source, buffer) = test_screen::picture(&display);
    let offer = Offer {
        formats: capture_formats(&display),
        camera: None,
    };
    assert!(
        offer.formats[0].1.contains(&buffer.modifier()),
        "VA-API exports in {:#x}, which it doesn't import",
        buffer.modifier()
    );
    let producer = Producer::start(buffer.clone()).unwrap();

    let capture = Stream::connect(None, producer.node, offer).unwrap();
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
            (frame.buffer.fourcc, frame.buffer.modifier()),
            (DRM_FORMAT_XRGB8888, buffer.modifier())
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
}
