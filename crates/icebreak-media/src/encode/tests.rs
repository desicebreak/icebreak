use super::*;
#[cfg(x264)]
use crate::decode::Decoder;
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicUsize, Ordering as AtomicOrdering},
};

fn test_encoder(
    codec: Codec,
    effort: Effort,
    (width, height): (u32, u32),
    hardware: Option<Effort>,
) -> Result<Encoder> {
    assert!(Encoder::new(codec, 63, 36, 30, 500, effort, hardware).is_err());
    Encoder::new(codec, width, height, 30, 500, effort, hardware)
}

/// Four frames of moving colour, the third a forced keyframe, and the
/// engine that encoded them.
fn encode_four(mut encoder: Encoder) -> (Vec<(bool, Vec<u8>)>, String) {
    let (width, height) = encoder.size();
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    let mut frames = vec![];
    for frame in 0..4u64 {
        for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel.copy_from_slice(&[(index as u64 + frame * 8) as u8, 90, 200, 255]);
        }
        if frame == 1 {
            encoder.set_bitrate(250).unwrap();
            assert_eq!(encoder.bitrate(), 250);
        }
        let encoded = encoder
            .encode(&rgba, frame * 3000, frame == 2)
            .unwrap()
            .unwrap();
        frames.push((encoded.keyframe, encoded.data.to_vec()));
    }
    (frames, encoder.engine().to_owned())
}

#[test]
fn encodes_vp8_keyframes_and_deltas() {
    let encoder = test_encoder(Codec::Vp8, Effort::Light, (64, 36), None).unwrap();
    let (frames, _) = encode_four(encoder);
    for (keyframe, data) in &frames {
        // A keyframe's tag has bit 0 clear, and its size follows the start code.
        assert_eq!(*keyframe, data[0] & 1 == 0);
        if *keyframe {
            assert_eq!(&data[3..6], &[0x9d, 0x01, 0x2a]);
            let size = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]) & 0x3fff;
            assert_eq!((size(6), size(8)), (64, 36));
        }
    }
    let keys: Vec<bool> = frames.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys[..3], [true, false, true]);
}

/// Main profile H264 at `size` that decodes: parameter sets and an IDR
/// first, a forced IDR third. Returns the engine.
#[cfg(x264)]
fn check_h264(effort: Effort, size: (u32, u32), hardware: Option<Effort>) -> String {
    let encoder = test_encoder(Codec::H264, effort, size, hardware).unwrap();
    let (frames, engine) = encode_four(encoder);
    {
        let keys: Vec<bool> = frames.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys[..3], [true, false, true]);
        let units = |data| icebreak_discord_voice_net::rtp::nal_units(data);
        let types = |data| -> Vec<u8> { units(data).iter().map(|unit| unit[0] & 0x1f).collect() };
        let first = types(&frames[0].1);
        assert!(
            first.starts_with(&[7, 8]) && first.contains(&5),
            "parameter sets, then an IDR slice: {first:?}"
        );
        // The sequence parameter set's profile_idc: Main, as Discord's
        // client sends.
        assert_eq!(units(&frames[0].1)[0][1], 77);
        assert!(!types(&frames[1].1).contains(&5), "a delta frame");
        let mut decoder = Decoder::new(Codec::H264).unwrap();
        let mut shown = 0;
        for (_, data) in &frames {
            if let Some(picture) = decoder.decode(data).unwrap() {
                assert_eq!((picture.width, picture.height), size);
                shown += 1;
            }
        }
        assert!(
            shown >= 3,
            "{shown} pictures from {engine} at {effort:?} effort"
        );
    }
    engine
}

#[test]
#[cfg(x264)]
fn encodes_main_profile_h264_that_decodes() {
    for effort in [Effort::Light, Effort::High] {
        assert_eq!(check_h264(effort, (64, 36), None), "x264");
    }
}

/// Without x264, as on Linux, H264 encodes only on a GPU.
#[test]
#[cfg(not(x264))]
fn h264_needs_a_gpu() {
    let Err(error) = Encoder::new(Codec::H264, 64, 36, 30, 500, Effort::Light, None) else {
        panic!("H264 encoded on the CPU");
    };
    assert!(format!("{error:#}").contains("GPU"), "{error:#}");
}

/// H265 on the GPU, where it has an encoder for it: parameter sets and
/// an IDR first, a delta, then a forced IDR. Icebreak can't decode H265,
/// so this reads the units' types.
#[test]
fn encodes_h265_on_the_gpu() {
    assert!(Encoder::new(Codec::H265, 320, 180, 30, 500, Effort::Light, None).is_err());
    let Ok(encoder) = test_encoder(Codec::H265, Effort::Light, (320, 180), Some(Effort::High))
    else {
        eprintln!("no GPU encoder for H265 here");
        return;
    };
    let (frames, engine) = encode_four(encoder);
    eprintln!("encoded with {engine}");
    let types = |data| -> Vec<u8> {
        icebreak_discord_voice_net::rtp::nal_units(data)
            .iter()
            .map(|unit| (unit[0] >> 1) & 0x3f)
            .collect()
    };
    let idr = |types: &[u8]| types.iter().any(|kind| matches!(kind, 19 | 20));
    let first = types(&frames[0].1);
    assert!(
        first.starts_with(&[32, 33, 34]) && idr(&first),
        "VPS, SPS, PPS, IDR: {first:?}"
    );
    assert!(!idr(&types(&frames[1].1)), "a delta frame");
    assert!(idr(&types(&frames[2].1)), "the forced keyframe");
    let keys: Vec<bool> = frames.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys[..3], [true, false, true]);
}

/// AV1 on the GPU, where it has an encoder for it: a sequence header
/// before the first frame and the forced keyframe, not the delta, and
/// OBUs that packetize whole.
#[test]
fn encodes_av1_on_the_gpu() {
    assert!(Encoder::new(Codec::Av1, 320, 180, 30, 500, Effort::Light, None).is_err());
    let Ok(encoder) = test_encoder(Codec::Av1, Effort::Light, (320, 180), Some(Effort::High))
    else {
        eprintln!("no GPU encoder for AV1 here");
        return;
    };
    let (frames, engine) = encode_four(encoder);
    eprintln!("encoded with {engine}");
    let sequence = |data| {
        icebreak_discord_voice_net::rtp::obu_elements(data)
            .expect("OBUs within the frame")
            .first()
            .is_some_and(|element| (element[0] >> 3) & 0x0f == 1)
    };
    let keys: Vec<bool> = frames.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys[..3], [true, false, true]);
    assert!(sequence(&frames[0].1) && sequence(&frames[2].1));
    assert!(!sequence(&frames[1].1), "a delta frame");
}

/// The GPU's encoder where this machine has one, x264 where it hasn't:
/// the same stream either way.
#[test]
#[cfg(x264)]
fn encodes_h264_on_the_gpu_or_falls_back() {
    for preset in [Effort::Light, Effort::High] {
        let engine = check_h264(Effort::Light, (320, 180), Some(preset));
        eprintln!("encoded with {engine} at {preset:?} GPU effort");
    }
}

/// Three frames alive at once keep the bytes they were encoded with while
/// the encoder encodes on: each owns its buffer, rather than viewing one
/// the encoder overwrites.
#[test]
fn frames_keep_their_bytes_past_more_encodes() {
    let mut encoder = Encoder::new(Codec::Vp8, 64, 36, 30, 500, Effort::Light, None).unwrap();
    let mut rgba = vec![0u8; 64 * 36 * 4];
    let paint = |rgba: &mut [u8], frame: u64| {
        for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel.copy_from_slice(&[(index as u64 + frame * 8) as u8, 90, 200, 255]);
        }
    };
    let mut held = vec![];
    for frame in 0..3u64 {
        paint(&mut rgba, frame);
        held.push(
            encoder
                .encode(&rgba, frame * 3000, frame == 0)
                .unwrap()
                .unwrap(),
        );
    }
    let encoded: Vec<Vec<u8>> = held.iter().map(|frame| frame.data.to_vec()).collect();
    for frame in 3..12u64 {
        paint(&mut rgba, frame);
        let _ = encoder.encode(&rgba, frame * 3000, false).unwrap();
    }
    for (frame, encoded) in held.iter().zip(&encoded) {
        assert_eq!(&*frame.data, encoded, "bytes changed under a live frame");
    }
}

/// A frame's buffer goes back to the pool when the frame is dropped, and
/// the frames after it take that buffer rather than allocating.
#[test]
fn the_pool_takes_its_buffers_back() {
    let pool = Arc::new(Pool::new(1024));
    let held: Vec<Encoded> = (0..3).map(|_| pool.checkout()).collect();
    assert_eq!(pool.created(), 3);
    drop(held);
    let again: Vec<Encoded> = (0..3).map(|_| pool.checkout()).collect();
    assert_eq!(
        pool.created(),
        3,
        "the pool allocated a buffer while three were idle"
    );
    drop(again);
}

/// Growing doubles towards the cap a frame of the encoder's size can
/// need, and stops there; a buffer of the size it left is dropped when
/// it comes back.
#[test]
fn the_pool_grows_up_to_its_max() {
    let pool = Arc::new(Pool::new(1536 * 1024));
    assert_eq!(pool.capacity(), 512 * 1024);
    let old = pool.checkout();
    assert!(pool.grow());
    assert_eq!(pool.capacity(), 1024 * 1024);
    assert!(pool.grow());
    assert_eq!(pool.capacity(), 1536 * 1024, "clamped to the frame's cap");
    assert!(!pool.grow(), "already as large as a frame can need");
    drop(old);
    let mut grown = pool.checkout();
    assert_eq!(grown.spare().len(), 1536 * 1024);
    assert_eq!(
        pool.created(),
        2,
        "the buffer of the size it outgrew was dropped"
    );
}

/// A frame too big for the lean buffer grows the pool's buffer, is copied
/// into it from the encoder's own copy, and leaves the pool at the size
/// that held it. The shim is a stand-in, since no real encoder here makes a
/// 700 KiB frame on demand: it answers the size it produced, as
/// native/h264.c and native/hwenc.c now do, and hands that frame over once.
#[test]
fn a_frame_too_big_for_the_lean_buffer_grows_the_pool() {
    const BULKY: usize = 700 * 1024;
    // What each encoder call did: a picture this size is one submission and
    // one copy, so a submitted count above the pictures encoded is a frame
    // encoded twice.
    static SUBMITTED: AtomicUsize = AtomicUsize::new(0);
    static DRAINED: AtomicUsize = AtomicUsize::new(0);

    // Produces a frame bigger than the pool's opening buffer, and keeps it
    // the way a real shim does: the size says how big it is, not whether it
    // fits.
    unsafe extern "C" fn produces_bulky(
        _encoder: *mut Raw,
        _y: *const c_uchar,
        _y_stride: c_int,
        _u: *const c_uchar,
        _u_stride: c_int,
        _v: *const c_uchar,
        _v_stride: c_int,
        _pts: c_longlong,
        _duration: c_ulong,
        _keyframe: c_int,
        is_key: *mut c_int,
    ) -> c_long {
        SUBMITTED.fetch_add(1, AtomicOrdering::Relaxed);
        // SAFETY: the caller gives a place for the flag.
        unsafe { *is_key = 1 };
        BULKY as c_long
    }

    // Hands the frame it kept to a buffer that holds it.
    unsafe extern "C" fn drains_bulky(
        _encoder: *mut Raw,
        out: *mut c_uchar,
        capacity: usize,
    ) -> c_long {
        if capacity < BULKY {
            return -1;
        }
        // SAFETY: the caller gives a buffer of `capacity` bytes, at least
        // BULKY here.
        unsafe { std::ptr::write_bytes(out, 0xab, BULKY) };
        DRAINED.fetch_add(1, AtomicOrdering::Relaxed);
        BULKY as c_long
    }

    let mut encoder = Encoder::new(Codec::Vp8, 1280, 720, 30, 500, Effort::Light, None).unwrap();
    assert_eq!(encoder.out.capacity(), 512 * 1024);
    encoder.encode = produces_bulky;
    encoder.drain = drains_bulky;
    let rgba = vec![0u8; 1280 * 720 * 4];
    let frame = encoder.encode(&rgba, 0, true).unwrap().unwrap();
    assert_eq!(frame.data.len(), BULKY);
    assert!(frame.keyframe);
    assert!(frame.data.iter().all(|&byte| byte == 0xab));
    // The frame that outgrew the pool was produced once and copied once.
    assert_eq!(SUBMITTED.load(AtomicOrdering::Relaxed), 1);
    assert_eq!(DRAINED.load(AtomicOrdering::Relaxed), 1);
    assert_eq!(encoder.out.capacity(), 1024 * 1024);
    drop(frame);
    // The grown buffer came back, and is the one the next frame uses.
    let again = encoder.encode(&rgba, 3000, false).unwrap().unwrap();
    assert_eq!(again.data.len(), BULKY);
    // The buffer is taken at the size that holds the frame, so the pool never
    // made one of the size it outgrew: one buffer, not two.
    assert_eq!(encoder.created(), 1);
    assert_eq!(
        SUBMITTED.load(AtomicOrdering::Relaxed),
        2,
        "two pictures were encoded, whatever the pool had to do"
    );
}

/// Thirty frames in a row, with three alive at once, stay within the
/// pool's three buffers: the encoder allocates no more than the first
/// three.
#[test]
fn encoding_thirty_frames_reuses_three_buffers() {
    let mut encoder = Encoder::new(Codec::Vp8, 64, 36, 30, 500, Effort::Light, None).unwrap();
    let mut rgba = vec![0u8; 64 * 36 * 4];
    let mut held = VecDeque::new();
    for frame in 0..30u64 {
        // The next frame is encoded before an old one is dropped, so this
        // is three alive at once: what the pool has to cover.
        if held.len() == 3 {
            held.pop_front();
        }
        for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel.copy_from_slice(&[(index as u64 + frame * 8) as u8, 90, 200, 255]);
        }
        if let Some(frame) = encoder.encode(&rgba, frame * 3000, frame == 0).unwrap() {
            held.push_back(frame);
        }
    }
    assert_eq!(held.len(), 3);
    assert!(
        encoder.created() <= 3,
        "the encoder allocated {} buffers over 30 frames",
        encoder.created()
    );
}

/// A frame crosses to the sending thread, so the buffer it owns has to.
#[test]
fn encoded_frames_are_send() {
    fn send<T: Send>() {}
    send::<Encoded>();
    send::<Frame>();
}

/// The FFmpeg wrapper should neither delay a frame nor reset the stream
/// when the bandwidth estimate changes between requested keyframes.
#[cfg(all(x264, hwenc))]
#[test]
fn software_h264_tracks_bitrate_without_extra_keyframes() {
    for effort in [Effort::Light, Effort::High] {
        let mut encoder = test_encoder(Codec::H264, effort, (64, 36), None).unwrap();
        let mut pixels = vec![0; 64 * 36 * 4];
        for index in 0..20u8 {
            pixels.fill(30 + index);
            if index == 6 {
                encoder.set_bitrate(250).unwrap();
            }
            let frame = encoder
                .encode(&pixels, u64::from(index) * 3000, index == 10)
                .unwrap()
                .expect("one frame per input");
            assert_eq!(frame.keyframe, matches!(index, 0 | 10), "frame {index}");
        }
    }
}
