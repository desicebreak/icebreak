//! 10-bit and HDR recordings decoded on each GPU into P010, and the kinds
//! no GPU here decodes refused.

use super::*;
use crate::{
    color::{Color, Gamut, Matrix, Range, Transfer},
    fixtures::ten_bit_recording,
    frame::{DRM_FORMAT_NV12, DRM_FORMAT_P010},
};

/// What a 10-bit HDR stream of BT.2020 in `transfer` says.
fn hdr(transfer: Transfer, peak_nits: Option<u16>) -> Color {
    Color {
        matrix: Matrix::Bt2020,
        transfer,
        gamut: Gamut::Bt2020,
        range: Range::Limited,
        peak_nits,
    }
}

/// The colours and format of the picture `decoder` makes of `unit`, and its
/// buffer's id.
fn picture(decoder: &mut VaapiDecoder, unit: &[u8]) -> (u32, Color, u64) {
    let decoded = decoder.decode(unit, Orientation::default());
    let decoded = decoded.unwrap_or_else(|error| panic!("{error:#}"));
    let decoded = decoded.expect("a picture from each unit");
    assert_eq!((decoded.width, decoded.height), (320, 180));
    let crate::GpuFrame::Dmabuf(frame) = decoded.frame;
    assert_eq!(frame.buffer.planes.len(), 2);
    for plane in &frame.buffer.planes {
        assert_ne!(plane.modifier, crate::frame::DRM_FORMAT_MOD_INVALID);
    }
    (frame.buffer.fourcc, frame.buffer.color, frame.buffer.id)
}

/// Decodes the recording `name` on each GPU that decodes 10-bit `codec`:
/// each picture P010 in `color`, and the last bit for bit FFmpeg's software
/// decode of it, whose hash is `last`.
fn decodes_ten_bit(codec: VideoCodec, name: &str, color: Color, last: u64) {
    let file = ten_bit_recording(name);
    let units = units(codec, &file);
    for (node, capabilities) in gpus() {
        if !capabilities.ten_bit.contains(&codec) {
            eprintln!("{} doesn't decode 10-bit {codec:?}", node.label());
            continue;
        }
        let mut decoder = VaapiDecoder::new(&node, codec, &[]).unwrap();
        let mut newest = 0;
        for unit in &units {
            let (fourcc, said, id) = picture(&mut decoder, unit);
            assert_eq!((fourcc, said), (DRM_FORMAT_P010, color), "{name}");
            newest = id;
        }
        let hash = hash_of(&decoder, newest, 180, Layout::P010);
        eprintln!("{}: {name}: {} pictures", decoder.engine(), units.len());
        assert_eq!(hash, last, "{name} on {}: {hash:#x}", node.label());
    }
}

#[test]
fn decodes_main10_pq_on_the_gpu() {
    decodes_ten_bit(
        VideoCodec::H265,
        "stream-h265-pq.h265",
        hdr(Transfer::Pq, Some(1000)),
        0x0c5f_adb6_fa0b_2b4b,
    );
}

#[test]
fn decodes_main10_hlg_on_the_gpu() {
    decodes_ten_bit(
        VideoCodec::H265,
        "stream-h265-hlg.h265",
        hdr(Transfer::Hlg, None),
        0x0bf5_d5b3_c86f_71ce,
    );
}

#[test]
fn decodes_ten_bit_av1_on_the_gpu() {
    decodes_ten_bit(
        VideoCodec::Av1,
        "stream-av1-pq.obu",
        hdr(Transfer::Pq, None),
        0x7916_1832_5867_00a5,
    );
}

/// VP9 says nothing of a transfer curve: 10-bit SDR.
#[test]
fn decodes_vp9_profile2_on_the_gpu() {
    let color = Color {
        matrix: Matrix::Bt709,
        transfer: Transfer::Bt709,
        gamut: Gamut::Bt709,
        range: Range::Limited,
        peak_nits: None,
    };
    decodes_ten_bit(
        VideoCodec::Vp9,
        "stream-vp9-10bit.ivf",
        color,
        0x7916_1832_5867_00a5,
    );
}

/// A stream that goes HDR keeps its decoder, in new buffers of its own
/// format and colours, and back.
#[test]
fn a_stream_changes_depth() {
    let plain = recording(VideoCodec::H265);
    let deep = ten_bit_recording("stream-h265-pq.h265");
    let (plain, deep) = (
        units(VideoCodec::H265, &plain),
        units(VideoCodec::H265, &deep),
    );
    for (node, capabilities) in gpus() {
        if !capabilities.ten_bit.contains(&VideoCodec::H265) {
            continue;
        }
        let mut decoder = VaapiDecoder::new(&node, VideoCodec::H265, &[]).unwrap();
        let eight = picture(&mut decoder, plain[0]);
        let ten = picture(&mut decoder, deep[0]);
        assert!(decoder.take_forgotten().contains(&eight.2));
        let back = picture(&mut decoder, plain[0]);
        assert!(decoder.take_forgotten().contains(&ten.2));
        assert_eq!((eight.0, eight.1), (DRM_FORMAT_NV12, Color::BT601));
        assert_eq!(
            (ten.0, ten.1),
            (DRM_FORMAT_P010, hdr(Transfer::Pq, Some(1000)))
        );
        assert_eq!((back.0, back.1), (DRM_FORMAT_NV12, Color::BT601));
    }
}

#[test]
fn h264_high10_fails_cleanly() {
    let file = ten_bit_recording("stream-h264-10bit.h264");
    let units = units(VideoCodec::H264, &file);
    let plain = recording(VideoCodec::H264);
    let plain = crate::fixtures::units(VideoCodec::H264, &plain);
    for (node, capabilities) in gpus() {
        if !capabilities.has(VideoCodec::H264, Direction::Decode) {
            continue;
        }
        let mut decoder = VaapiDecoder::new(&node, VideoCodec::H264, &[]).unwrap();
        let error = decoder
            .decode(units[0], Orientation::default())
            .map(|_| ())
            .expect_err("no driver here decodes High 10");
        assert!(
            error.downcast_ref::<super::super::Unsupported>().is_some(),
            "{error:#}"
        );
        eprintln!("{}: {error:#}", decoder.engine());
        // The GPU decodes 8-bit H264 as before.
        let mut decoder = VaapiDecoder::new(&node, VideoCodec::H264, &[]).unwrap();
        assert_eq!(picture_size(&mut decoder, plain[0]), (320, 180));
    }
}

fn picture_size(decoder: &mut VaapiDecoder, unit: &[u8]) -> (u32, u32) {
    let decoded = decoder.decode(unit, Orientation::default()).unwrap();
    let decoded = decoded.expect("a picture");
    (decoded.width, decoded.height)
}
