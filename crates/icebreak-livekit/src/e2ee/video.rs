//! Video frames under LiveKit's frame cryptor. What stays in the clear
//! depends on the codec, so the SFU and the depacketizer can still read the
//! frame: H264 keeps everything up to and including the first slice's NAL
//! header and one byte more, and escapes its ciphertext as RBSP so no start
//! code appears in it; AV1 keeps nothing.

use super::{KeyRing, open};
use crate::video::VideoCodec;

/// H264's coded slices: an IDR picture's, and any other's.
const H264_SLICES: [u8; 2] = [5, 1];

/// Decrypts a video frame from `identity`. `None` when it isn't one this
/// side can decrypt. LiveKit's cryptor names no clear bytes for H265, so
/// encrypted H265 isn't decrypted.
pub(crate) fn decrypt_video(
    keys: &KeyRing,
    identity: &str,
    codec: VideoCodec,
    frame: &[u8],
) -> Option<Vec<u8>> {
    match codec {
        VideoCodec::H264 => open(keys, identity, frame, h264_clear_bytes(frame), true),
        VideoCodec::Av1 => open(keys, identity, frame, 0, false),
        VideoCodec::H265 => None,
    }
}

/// The first slice NAL unit's payload offset plus two, or nothing if the
/// frame has no slice.
fn h264_clear_bytes(frame: &[u8]) -> usize {
    nal_payloads(frame)
        .find(|&start| H264_SLICES.contains(&(frame[start] & 0x1F)))
        .map_or(0, |start| start + 2)
}

/// Where each NAL unit's payload starts: just past each `00 00 01`.
fn nal_payloads(frame: &[u8]) -> impl Iterator<Item = usize> + '_ {
    frame
        .windows(3)
        .enumerate()
        .filter(|(_, window)| *window == [0, 0, 1])
        .map(|(at, _)| at + 3)
        .filter(move |&start| start < frame.len())
}

/// Whether `data` holds an emulation prevention sequence, `00 00 03`.
pub(super) fn needs_unescaping(data: &[u8]) -> bool {
    data.windows(3).any(|window| window == [0, 0, 3])
}

/// `data` with each emulation prevention byte taken out.
pub(super) fn unescape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut at = 0;
    while at < data.len() {
        if data.len() - at >= 3 && data[at] == 0 && data[at + 1] == 0 && data[at + 2] == 3 {
            out.extend_from_slice(&[0, 0]);
            at += 3;
        } else {
            out.push(data[at]);
            at += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_h264_up_to_the_first_slice_header() {
        // SPS, PPS, then an IDR slice.
        let frame = [
            0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x68, 0xCE, 0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21,
        ];
        assert_eq!(h264_clear_bytes(&frame), 18);
        assert_eq!(h264_clear_bytes(&[0, 0, 1, 0x67, 0x42]), 0);
    }

    #[test]
    fn unescapes_rbsp() {
        assert!(needs_unescaping(&[1, 0, 0, 3, 1]));
        assert!(!needs_unescaping(&[1, 0, 0, 2, 1]));
        assert_eq!(unescape(&[1, 0, 0, 3, 1, 0, 0, 3]), [1, 0, 0, 1, 0, 0]);
    }
}
