//! A/B against libopus: the libopus inside libwebrtc's archive, which
//! Discord voice encoded and decoded with before ropus, and which this
//! crate's tests still link (a dev-dependency on `webrtc-sys`). Both encode
//! the same spoken sentence with a call's settings, each decodes its own and
//! the other's packets, and each is measured against the sentence: the
//! signal-to-noise ratio of what comes out, and the bytes it spent. Run with
//! `--nocapture` to see the numbers.

use std::{ffi::c_int, ptr::NonNull};

use super::{Application, Decoder, Encoder};
use webrtc_sys as _;

#[repr(C)]
struct RawEncoder {
    _private: [u8; 0],
}

#[repr(C)]
struct RawDecoder {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn opus_encoder_create(
        rate: i32,
        channels: c_int,
        application: c_int,
        error: *mut c_int,
    ) -> *mut RawEncoder;
    fn opus_encoder_destroy(encoder: *mut RawEncoder);
    fn opus_encode_float(
        encoder: *mut RawEncoder,
        pcm: *const f32,
        frame_size: c_int,
        data: *mut u8,
        max_data_bytes: i32,
    ) -> i32;
    fn opus_encoder_ctl(encoder: *mut RawEncoder, request: c_int, ...) -> c_int;
    fn opus_decoder_create(rate: i32, channels: c_int, error: *mut c_int) -> *mut RawDecoder;
    fn opus_decoder_destroy(decoder: *mut RawDecoder);
    fn opus_decode(
        decoder: *mut RawDecoder,
        data: *const u8,
        len: i32,
        pcm: *mut i16,
        frame_size: c_int,
        decode_fec: c_int,
    ) -> c_int;
}

/// libopus, configured as `Encoder::new` configured it.
struct LibEncoder(NonNull<RawEncoder>, usize);

impl LibEncoder {
    fn new(channels: u16, application: Application, bitrate: i32, constant: bool) -> Self {
        let mut error = 0;
        let voip = application == Application::Voice;
        let code = if voip { 2048 } else { 2049 };
        // SAFETY: valid arguments; `error` is written before returning.
        let raw = unsafe { opus_encoder_create(48_000, c_int::from(channels), code, &mut error) };
        let raw = NonNull::new(raw).filter(|_| error == 0).expect("libopus");
        // SAFETY: each request takes one int, as libopus's macros pass it.
        unsafe {
            assert_eq!(opus_encoder_ctl(raw.as_ptr(), 4002, bitrate), 0);
            assert_eq!(
                opus_encoder_ctl(raw.as_ptr(), 4006, c_int::from(!constant)),
                0
            );
            if voip {
                assert_eq!(opus_encoder_ctl(raw.as_ptr(), 4012, 1), 0);
                assert_eq!(opus_encoder_ctl(raw.as_ptr(), 4014, 5), 0);
            }
        }
        Self(raw, usize::from(channels))
    }

    fn encode(&mut self, pcm: &[f32], out: &mut [u8]) -> usize {
        // SAFETY: `pcm` holds a frame per channel and `out` its length.
        let length = unsafe {
            opus_encode_float(
                self.0.as_ptr(),
                pcm.as_ptr(),
                (pcm.len() / self.1) as c_int,
                out.as_mut_ptr(),
                out.len() as i32,
            )
        };
        assert!(length > 0, "libopus encodes ({length})");
        length as usize
    }
}

impl Drop for LibEncoder {
    fn drop(&mut self) {
        // SAFETY: made by opus_encoder_create, destroyed once.
        unsafe { opus_encoder_destroy(self.0.as_ptr()) };
    }
}

struct LibDecoder(NonNull<RawDecoder>, usize);

impl LibDecoder {
    fn new(channels: u16) -> Self {
        let mut error = 0;
        // SAFETY: valid arguments; `error` is written before returning.
        let raw = unsafe { opus_decoder_create(48_000, c_int::from(channels), &mut error) };
        Self(
            NonNull::new(raw).filter(|_| error == 0).expect("libopus"),
            usize::from(channels),
        )
    }

    fn decode(&mut self, packet: Option<&[u8]>, pcm: &mut [i16], fec: bool) -> usize {
        let (data, length) = packet.map_or((std::ptr::null(), 0), |packet| {
            (packet.as_ptr(), packet.len() as i32)
        });
        // SAFETY: `pcm` holds this many samples per channel.
        let samples = unsafe {
            opus_decode(
                self.0.as_ptr(),
                data,
                length,
                pcm.as_mut_ptr(),
                (pcm.len() / self.1) as c_int,
                c_int::from(fec),
            )
        };
        assert!(samples > 0, "libopus decodes ({samples})");
        samples as usize
    }
}

impl Drop for LibDecoder {
    fn drop(&mut self) {
        // SAFETY: made by opus_decoder_create, destroyed once.
        unsafe { opus_decoder_destroy(self.0.as_ptr()) };
    }
}

const FRAME: usize = 960;
/// Opus's delay at 48 kHz, its encoder's lookahead: 2.5 ms plus 4 ms.
const DELAY: usize = 312;

/// The sentence, at full scale.
fn speech() -> Vec<f32> {
    include_bytes!("../../../../testing/fixtures/speech/speech-near.s16")
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32768.0)
        .collect()
}

/// The ratio of `reference`'s energy to that of what `decoded` differs from
/// it by, in dB, with `decoded` `DELAY` samples behind. Stereo is averaged
/// to mono first.
fn snr(reference: &[f32], decoded: &[i16], channels: usize) -> f64 {
    let mono: Vec<f64> = decoded
        .chunks(channels)
        .map(|frame| frame.iter().map(|sample| f64::from(*sample)).sum::<f64>() / channels as f64)
        .collect();
    let (mut signal, mut noise) = (0.0f64, 0.0f64);
    for (at, original) in reference.iter().enumerate() {
        let Some(out) = mono.get(at + DELAY) else {
            break;
        };
        let original = f64::from(*original) * 32768.0;
        signal += original * original;
        noise += (original - out) * (original - out);
    }
    10.0 * (signal / noise.max(1e-9)).log10()
}

/// The same between two decodings, `a` taken as the reference.
fn agreement(a: &[i16], b: &[i16]) -> f64 {
    let (mut signal, mut noise) = (0.0f64, 0.0f64);
    for (a, b) in a.iter().zip(b) {
        let (a, b) = (f64::from(*a), f64::from(*b));
        signal += a * a;
        noise += (a - b) * (a - b);
    }
    10.0 * (signal / noise.max(1e-9)).log10()
}

struct Run {
    /// Each encoder's packets, decoded by ropus and by libopus.
    ropus_by_ropus: Vec<i16>,
    ropus_by_lib: Vec<i16>,
    lib_by_lib: Vec<i16>,
    lib_by_ropus: Vec<i16>,
    ropus_bytes: usize,
    lib_bytes: usize,
}

/// Encodes the sentence with both, the mono microphone spread over
/// `channels` as a call sends it, every `lose`th packet lost (and rebuilt
/// from the next one's FEC) if any are.
fn run(channels: u16, application: Application, bitrate: i32, constant: bool, lose: usize) -> Run {
    let speech = speech();
    let width = usize::from(channels);
    let mut ours = Encoder::new(channels, application, bitrate).unwrap();
    ours.set_constant_bitrate(constant).unwrap();
    let mut theirs = LibEncoder::new(channels, application, bitrate, constant);
    let (mut packets, mut lib_packets) = (Vec::new(), Vec::new());
    let mut out = [0u8; 1500];
    let (mut ropus_bytes, mut lib_bytes) = (0, 0);
    // A frame of silence after, so the delay's worth at the end comes out.
    let frames = speech.len() / FRAME + 1;
    for index in 0..frames {
        let mut frame = vec![0.0f32; FRAME * width];
        for (at, chunk) in frame.chunks_mut(width).enumerate() {
            chunk.fill(speech.get(index * FRAME + at).copied().unwrap_or(0.0));
        }
        let length = ours.encode_float(&frame, &mut out).unwrap();
        ropus_bytes += length;
        packets.push(out[..length].to_vec());
        let length = theirs.encode(&frame, &mut out);
        lib_bytes += length;
        lib_packets.push(out[..length].to_vec());
    }
    let decode_ours = |packets: &[Vec<u8>]| {
        let mut decoder = Decoder::new(channels).unwrap();
        let mut pcm = vec![0i16; FRAME * width];
        let mut all = Vec::new();
        for (index, packet) in packets.iter().enumerate() {
            if lose > 0 && index % lose == lose - 1 && index + 1 < packets.len() {
                decoder.decode(&packets[index + 1], &mut pcm, true).unwrap();
            } else {
                decoder.decode(packet, &mut pcm, false).unwrap();
            }
            all.extend_from_slice(&pcm);
        }
        all
    };
    let decode_theirs = |packets: &[Vec<u8>]| {
        let mut decoder = LibDecoder::new(channels);
        let mut pcm = vec![0i16; FRAME * width];
        let mut all = Vec::new();
        for (index, packet) in packets.iter().enumerate() {
            if lose > 0 && index % lose == lose - 1 && index + 1 < packets.len() {
                decoder.decode(Some(&packets[index + 1]), &mut pcm, true);
            } else {
                decoder.decode(Some(packet), &mut pcm, false);
            }
            all.extend_from_slice(&pcm);
        }
        all
    };
    Run {
        ropus_by_ropus: decode_ours(&packets),
        ropus_by_lib: decode_theirs(&packets),
        lib_by_lib: decode_theirs(&lib_packets),
        lib_by_ropus: decode_ours(&lib_packets),
        ropus_bytes,
        lib_bytes,
    }
}

#[test]
fn ropus_sounds_as_libopus_does_at_a_calls_settings() {
    // A call's microphone: stereo, tuned for any sound, 128 kbit/s; at
    // Discord's default channel rate; constant; and a voice message's
    // mono voice with FEC, losing every tenth packet.
    let cases = [
        (
            "call, 128 kbit/s VBR",
            2,
            Application::Audio,
            128_000,
            false,
            0,
        ),
        (
            "call, 64 kbit/s VBR",
            2,
            Application::Audio,
            64_000,
            false,
            0,
        ),
        (
            "call, 64 kbit/s CBR",
            2,
            Application::Audio,
            64_000,
            true,
            0,
        ),
        (
            "voice, 32 kbit/s FEC",
            1,
            Application::Voice,
            32_000,
            false,
            0,
        ),
        (
            "voice, 32 kbit/s, 10% lost",
            1,
            Application::Voice,
            32_000,
            false,
            10,
        ),
    ];
    let speech = speech();
    for (name, channels, application, bitrate, constant, lose) in cases {
        let run = run(channels, application, bitrate, constant, lose);
        let width = usize::from(channels);
        let ours = snr(&speech, &run.ropus_by_ropus, width);
        let theirs = snr(&speech, &run.lib_by_lib, width);
        let crossed = snr(&speech, &run.ropus_by_lib, width);
        let back = snr(&speech, &run.lib_by_ropus, width);
        let decoders = agreement(&run.lib_by_lib, &run.lib_by_ropus);
        println!(
            "{name}: SNR ropus {ours:.2} dB, libopus {theirs:.2} dB; \
             ropus's packets by libopus {crossed:.2} dB, libopus's by ropus {back:.2} dB; \
             decoders agree to {decoders:.1} dB; bytes ropus {}, libopus {}",
            run.ropus_bytes, run.lib_bytes,
        );
        // ropus is libopus's fixed-point build, libwebrtc's the floating-
        // point one: the waveforms differ a little, the quality hardly.
        assert!(
            ours > theirs - 1.0,
            "{name}: {ours:.2} dB beside {theirs:.2}"
        );
        assert!(
            crossed > ours - 0.5,
            "{name}: libopus plays ropus's packets"
        );
        assert!(back > theirs - 0.5, "{name}: ropus plays libopus's packets");
        assert!(decoders > 25.0, "{name}: the two decoders agree");
        let (ours, theirs) = (run.ropus_bytes as f64, run.lib_bytes as f64);
        assert!(
            (ours / theirs - 1.0).abs() < 0.1,
            "{name}: ropus spends {ours} bytes, libopus {theirs}"
        );
    }
}
