//! The test recordings in `testing/fixtures`, split into the units a
//! decoder takes, for this crate's tests and the window's. See
//! `testing/fixtures/streams.md`.

use crate::VideoCodec;

/// The 320×180 recording of `codec`'s stream, read whole.
pub fn recording(codec: VideoCodec) -> Vec<u8> {
    read(match codec {
        VideoCodec::H264 => "stream-h264.h264",
        VideoCodec::H265 => "stream-h265.h265",
        VideoCodec::Av1 => "stream-av1.obu",
        VideoCodec::Vp9 => "stream-vp9.ivf",
        VideoCodec::Vp8 => "stream-vp8.ivf",
    })
}

/// A 320×180 10-bit or HDR recording, by its file's name: see
/// `testing/fixtures/streams.md`.
pub fn ten_bit_recording(name: &str) -> Vec<u8> {
    read(name)
}

/// A 320×128 H264 recording, the 320×180 one's lower part: NVIDIA's VA-API
/// driver tiles so short a picture's chroma in shorter blocks than its luma.
pub fn short_recording() -> Vec<u8> {
    read("stream-h264-short.h264")
}

fn read(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testing/fixtures")
            .join(name),
    )
    .unwrap()
}

/// `recording`'s frames, each as a decoder takes it.
pub fn units(codec: VideoCodec, recording: &[u8]) -> Vec<&[u8]> {
    match codec {
        VideoCodec::H264 => access_units(recording, 9),
        VideoCodec::H265 => access_units(recording, 35 << 1),
        VideoCodec::Vp9 | VideoCodec::Vp8 => ivf_frames(recording),
        _ => temporal_units(recording),
    }
}

/// The access units of an Annex B recording, split before each delimiter
/// NAL unit, whose header byte is `delimiter`.
fn access_units(file: &[u8], delimiter: u8) -> Vec<&[u8]> {
    let starts: Vec<usize> = (0..file.len().saturating_sub(4))
        .filter(|&at| file[at..at + 5] == [0, 0, 0, 1, delimiter])
        .collect();
    starts
        .iter()
        .zip(starts.iter().skip(1).chain([&file.len()]))
        .map(|(&start, &end)| &file[start..end])
        .collect()
}

/// The frames of an IVF recording: a 32-byte file header, then each frame
/// after a 12-byte header that starts with its size.
fn ivf_frames(file: &[u8]) -> Vec<&[u8]> {
    let (mut frames, mut at) = (vec![], 32);
    while let Some(header) = file.get(at..at + 12) {
        let size = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
        frames.push(&file[at + 12..at + 12 + size]);
        at += 12 + size;
    }
    frames
}

/// The temporal units of an AV1 recording of OBUs that each give their
/// size: each starts with a temporal delimiter (OBU type 2).
fn temporal_units(file: &[u8]) -> Vec<&[u8]> {
    let (mut units, mut start, mut at) = (vec![], 0, 0);
    while at < file.len() {
        let (mut size, mut used) = (0usize, 0);
        while file[at + 1 + used] & 0x80 != 0 {
            size |= usize::from(file[at + 1 + used] & 0x7f) << (7 * used);
            used += 1;
        }
        size |= usize::from(file[at + 1 + used]) << (7 * used);
        if at > start && (file[at] >> 3) & 0x0f == 2 {
            units.push(&file[start..at]);
            start = at;
        }
        at += 2 + used + size;
    }
    units.push(&file[start..]);
    units
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_recordings() {
        for codec in [
            VideoCodec::H264,
            VideoCodec::H265,
            VideoCodec::Av1,
            VideoCodec::Vp9,
        ] {
            assert!(units(codec, &recording(codec)).len() > 10, "{codec:?}");
        }
    }
}
