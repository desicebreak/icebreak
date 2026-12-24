//! Video frames under LiveKit's frame cryptor. What stays in the clear
//! depends on the codec, so the SFU and the depacketizer can still read the
//! frame: H264 keeps everything up to and including the first slice's NAL
//! header and one byte more, and escapes its ciphertext as RBSP so no start
//! code appears in it; AV1 keeps nothing; VP8 keeps its frame tag and, on a
//! keyframe, the start code, size and dimensions after it: ten bytes, or
//! three on any other frame.
//!
//! Receivers authenticate the clear part as their depacketizer hands it
//! over, which isn't byte for byte what an encoder wrote: each NAL unit
//! comes after a four-byte start code, access unit delimiters are gone,
//! and libwebrtc's has rewritten an SPS without a bitstream restriction
//! (`sps`). So the frame takes that form before it's encrypted, as
//! libwebrtc's encoders write it already.
//!
//! This side encrypts only H264: str0m's AV1 packetizer reads each frame's
//! OBU headers, which an encrypted AV1 frame keeps none of, and LiveKit's
//! cryptor names no clear bytes for H265.

use std::borrow::Cow;

use super::sps::{self, Bits};
use super::{EncryptionState, FrameEncryptor, IV_LENGTH, KeyRing, TRAILER, open_into};
use crate::video::VideoCodec;

/// H264's coded slices: an IDR picture's, and any other's.
const H264_SLICES: [u8; 2] = [5, 1];
/// H264's access unit delimiter, which packetizers drop.
const H264_DELIMITER: u8 = 9;
/// H264's sequence parameter set.
const H264_SPS: u8 = 7;
const START_CODE: [u8; 4] = [0, 0, 0, 1];
/// IVs to try for a frame: see [`FrameEncryptor::encrypt_video`].
const SEAL_ATTEMPTS: usize = 16;

/// Whether this side encrypts frames in `codec`.
pub(crate) fn encrypts(codec: VideoCodec) -> bool {
    codec == VideoCodec::H264
}

impl FrameEncryptor {
    /// Encrypts an H264 frame sent at RTP time `timestamp` into `sealed`, as
    /// LiveKit's cryptor does: in the clear up to the first slice's header and
    /// a byte more, and everything after escaped as RBSP. `MissingKey` while
    /// there's no key, `EncryptionFailed` for a codec this side doesn't
    /// encrypt or a frame without a slice: the frame is dropped, not sent in
    /// the clear.
    pub(crate) fn encrypt_video_into(
        &self,
        keys: &KeyRing,
        codec: VideoCodec,
        timestamp: u32,
        frame: &[u8],
        sealed: &mut Vec<u8>,
        escape_positions: &mut Vec<usize>,
    ) -> Result<(), EncryptionState> {
        if !encrypts(codec) {
            return Err(EncryptionState::EncryptionFailed);
        }
        let (frame, clear) =
            as_received_with_clear(frame).ok_or(EncryptionState::EncryptionFailed)?;
        if clear > frame.len() {
            return Err(EncryptionState::EncryptionFailed);
        }
        let index = keys.local_index();
        let key = keys.local_key(index).ok_or(EncryptionState::MissingKey)?;
        // An IV must leave the frame readable: receivers read the IV and
        // trailer at the frame's end before they unescape, so they must come
        // out of escaping as they went in, and no start code may straddle
        // the clear part's end. And libwebrtc's depacketizer reads the first
        // slice's first three header fields, which an x264 keyframe's
        // doesn't fit in the one clear byte: its PPS id must still read
        // right through the ciphertext, or libwebrtc drops the keyframe.
        // Receivers take any IV, so a random one is tried until all hold:
        // about two for a keyframe, one for anything else.
        let header = slice_header(&frame[clear - 1..]);
        let needed = frame.len() + super::TAG + TRAILER + frame.len() / 64;
        sealed.clear();
        if sealed.capacity() < needed {
            sealed.reserve(needed);
        }
        let mut readable = None;
        for attempt in 0..SEAL_ATTEMPTS {
            let iv = if attempt == 0 {
                self.iv(timestamp)
            } else {
                let mut iv = [0; IV_LENGTH];
                iv.copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[..IV_LENGTH]);
                iv
            };
            self.seal_into_with_key(&key, index, &frame, clear, iv, sealed)?;
            if !find_escape_positions(&sealed[clear..], escape_positions) {
                continue;
            }
            // Escaping never inserts 03 before index 2 of ciphertext, so
            // `sealed[clear - 2..clear + 2]` matches the escaped output.
            if sealed[clear - 2..(clear + 2).min(sealed.len())]
                .windows(3)
                .any(|window| window == [0, 0, 1])
            {
                continue;
            }
            let header_matches =
                preview_slice_header(sealed[clear - 1], &sealed[clear..]) == header;
            if !header_matches && readable.is_some() {
                continue;
            }
            escape_in_place(sealed, clear, escape_positions);
            if header_matches {
                return Ok(());
            }
            readable = Some(std::mem::take(sealed));
        }
        match readable {
            Some(buf) => {
                *sealed = buf;
                Ok(())
            }
            None => Err(EncryptionState::EncryptionFailed),
        }
    }

    #[cfg(test)]
    pub(crate) fn encrypt_video(
        &self,
        keys: &KeyRing,
        codec: VideoCodec,
        timestamp: u32,
        frame: &[u8],
    ) -> Result<Vec<u8>, EncryptionState> {
        let mut sealed = Vec::new();
        let mut escape_positions = Vec::new();
        self.encrypt_video_into(
            keys,
            codec,
            timestamp,
            frame,
            &mut sealed,
            &mut escape_positions,
        )?;
        Ok(sealed)
    }
}

/// Decrypts a video frame from `identity` in place into `out`, failing as
/// `decrypt_audio` does. LiveKit's cryptor names no clear bytes for H265, so
/// encrypted H265 isn't decrypted.
pub(crate) fn decrypt_video_into(
    keys: &KeyRing,
    identity: &str,
    codec: VideoCodec,
    keyframe: bool,
    frame: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), EncryptionState> {
    match codec {
        VideoCodec::H264 => open_into(keys, identity, frame, h264_clear_bytes(frame), true, out),
        VideoCodec::Av1 => open_into(keys, identity, frame, 0, false, out),
        VideoCodec::Vp8 => open_into(keys, identity, frame, vp8_clear_bytes(keyframe), false, out),
        VideoCodec::H265 => Err(EncryptionState::DecryptionFailed),
    }
}

#[cfg(test)]
pub(crate) fn decrypt_video(
    keys: &KeyRing,
    identity: &str,
    codec: VideoCodec,
    keyframe: bool,
    frame: &[u8],
) -> Result<Vec<u8>, EncryptionState> {
    let mut out = Vec::new();
    decrypt_video_into(keys, identity, codec, keyframe, frame, &mut out)?;
    Ok(out)
}

/// The bytes a VP8 frame keeps in the clear, as libwebrtc's cryptor does.
fn vp8_clear_bytes(keyframe: bool) -> usize {
    if keyframe { 10 } else { 3 }
}

/// An H264 frame as a depacketizer gives it back, up to its first slice and
/// as it is from there, paired with the offset past its clear bytes: each NAL
/// unit after a four-byte start code, any zeros before the start code gone,
/// delimiters dropped, the SPS as libwebrtc's leaves it. Borrows `frame`
/// without copying when it already has that form. `None` for a frame without
/// a slice.
fn as_received_with_clear(frame: &[u8]) -> Option<(Cow<'_, [u8]>, usize)> {
    let mut out: Option<Vec<u8>> = None;
    let mut zeros = 0usize;
    let mut unit_start: Option<usize> = None;
    let mut unit_code_start = 0usize;
    let mut unit_zeros = 0usize;
    let mut prev_end = 0usize;

    for (at, &byte) in frame.iter().enumerate() {
        if byte == 0 {
            zeros += 1;
            continue;
        }
        if byte == 1 && zeros >= 2 {
            let code_start = at - zeros;
            if let Some(start) = unit_start {
                flush_non_slice(
                    frame,
                    start,
                    code_start,
                    unit_code_start,
                    unit_zeros,
                    &mut prev_end,
                    &mut out,
                );
            }
            if let Some(&header) = frame.get(at + 1)
                && H264_SLICES.contains(&(header & 0x1F))
            {
                let start = at + 1;
                let exact = out.is_none() && code_start == prev_end && zeros == 3;
                if let Some(mut buf) = out {
                    let slice_start = buf.len() + START_CODE.len();
                    buf.extend_from_slice(&START_CODE);
                    buf.extend_from_slice(&frame[start..]);
                    return Some((Cow::Owned(buf), slice_start + 2));
                }
                if exact {
                    return Some((Cow::Borrowed(frame), start + 2));
                }
                let mut buf = Vec::with_capacity(frame.len() + 16);
                buf.extend_from_slice(&frame[..prev_end]);
                let slice_start = buf.len() + START_CODE.len();
                buf.extend_from_slice(&START_CODE);
                buf.extend_from_slice(&frame[start..]);
                return Some((Cow::Owned(buf), slice_start + 2));
            }
            unit_start = Some(at + 1);
            unit_code_start = code_start;
            unit_zeros = zeros;
        }
        zeros = 0;
    }
    None
}

fn flush_non_slice(
    frame: &[u8],
    start: usize,
    end: usize,
    code_start: usize,
    code_zeros: usize,
    prev_end: &mut usize,
    out: &mut Option<Vec<u8>>,
) {
    let Some(&header) = frame.get(start).filter(|_| start < end) else {
        if out.is_none() {
            out.replace(frame[..*prev_end].to_vec());
        }
        return;
    };
    let kind = header & 0x1F;
    if kind == H264_DELIMITER {
        if out.is_none() {
            out.replace(frame[..*prev_end].to_vec());
        }
        return;
    }
    let exact = out.is_none() && code_start == *prev_end && code_zeros == 3;
    let unit = &frame[start..end];
    let rewritten = (kind == H264_SPS)
        .then(|| sps::as_libwebrtc_reads(unit))
        .flatten();
    if exact && rewritten.is_none() {
        *prev_end = end;
        return;
    }
    let buf = out.get_or_insert_with(|| {
        let mut buf = Vec::with_capacity(frame.len() + 16);
        buf.extend_from_slice(&frame[..*prev_end]);
        buf
    });
    buf.extend_from_slice(&START_CODE);
    match rewritten {
        Some(rewritten) => buf.extend_from_slice(&rewritten),
        None => buf.extend_from_slice(unit),
    }
}

#[cfg(test)]
fn as_received(frame: &[u8]) -> Option<Vec<u8>> {
    as_received_with_clear(frame).map(|(frame, _)| frame.into_owned())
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

/// What libwebrtc's depacketizer reads of an H264 slice's header, from just
/// past its NAL header: `first_mb_in_slice`, `slice_type` and
/// `pic_parameter_set_id`.
fn slice_header(data: &[u8]) -> Option<[u32; 3]> {
    let src = &data[..data.len().min(16)];
    let mut rbsp = [0u8; 16];
    let mut len = 0;
    let mut at = 0;
    while at < src.len() {
        if src.len() - at >= 3 && src[at] == 0 && src[at + 1] == 0 && src[at + 2] == 3 {
            rbsp[len] = 0;
            rbsp[len + 1] = 0;
            len += 2;
            at += 3;
        } else {
            rbsp[len] = src[at];
            len += 1;
            at += 1;
        }
    }
    let mut bits = Bits::new(&rbsp[..len]);
    Some([bits.golomb()?, bits.golomb()?, bits.golomb()?])
}

/// Evaluates [`slice_header`] on `[clear_tail] ++ escape(ciphertext)` using a
/// 16-byte stack buffer, avoiding full-frame escaping before checking the IV.
fn preview_slice_header(clear_tail: u8, ciphertext: &[u8]) -> Option<[u32; 3]> {
    let mut preview = [0u8; 16];
    preview[0] = clear_tail;
    let mut len = 1;
    let mut zeros = 0usize;
    for &byte in ciphertext {
        if zeros >= 2 && byte <= 3 {
            if len == preview.len() {
                break;
            }
            preview[len] = 3;
            len += 1;
            zeros = 0;
        }
        if len == preview.len() {
            break;
        }
        preview[len] = byte;
        len += 1;
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    slice_header(&preview[..len])
}

/// Finds every index in `data` where RBSP escaping must insert `03`. Returns
/// `false` if any insertion would fall inside the trailing [`TRAILER`] bytes.
fn find_escape_positions(data: &[u8], positions: &mut Vec<usize>) -> bool {
    positions.clear();
    let trailer_start = data.len() - TRAILER;
    let mut zeros = 0usize;
    for (at, &byte) in data.iter().enumerate() {
        if zeros >= 2 && byte <= 3 {
            if at > trailer_start {
                return false;
            }
            positions.push(at);
            zeros = 0;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    true
}

/// Inserts `03` at each offset in `positions` (relative to `clear`) in place.
fn escape_in_place(sealed: &mut Vec<u8>, clear: usize, positions: &[usize]) {
    if positions.is_empty() {
        return;
    }
    let old_len = sealed.len();
    let extra = positions.len();
    sealed.resize(old_len + extra, 0);
    let mut src_end = old_len;
    let mut dst_end = old_len + extra;
    for &pos in positions.iter().rev() {
        let abs = clear + pos;
        let chunk_len = src_end - abs;
        dst_end -= chunk_len;
        sealed.copy_within(abs..src_end, dst_end);
        dst_end -= 1;
        sealed[dst_end] = 3;
        src_end = abs;
    }
}

/// Appends `data` to `out` with each emulation prevention byte removed.
pub(super) fn unescape_into(data: &[u8], out: &mut Vec<u8>) {
    let mut copied = 0;
    let mut at = 0;
    while at + 3 <= data.len() {
        if data[at] == 0 && data[at + 1] == 0 && data[at + 2] == 3 {
            out.extend_from_slice(&data[copied..at + 2]);
            at += 3;
            copied = at;
        } else {
            at += 1;
        }
    }
    out.extend_from_slice(&data[copied..]);
}

pub(super) fn escape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 64);
    let mut zeros = 0;
    for &byte in data {
        if zeros >= 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    out
}

#[cfg(test)]
fn needs_unescaping(data: &[u8]) -> bool {
    data.windows(3).any(|window| window == [0, 0, 3])
}

pub(super) fn unescape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    unescape_into(data, &mut out);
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
    fn h264_round_trips_without_start_codes_in_the_ciphertext() {
        let keys = KeyRing::default();
        keys.set_local_identity("alice");
        keys.set_key("alice", 0, b"alice's key material");
        let encryptor = FrameEncryptor::new();
        // SPS, then an IDR slice whose body is mostly zeros, which
        // ciphertext and escaping must keep free of start codes.
        let mut frame = vec![0, 0, 0, 1, 0x67, 0x4D, 0, 0, 0, 1, 0x65, 0x88];
        frame.extend((0..4000).map(|at| if at % 7 == 0 { 1 } else { 0 }));
        for timestamp in 0..50 {
            let sealed = encryptor
                .encrypt_video(&keys, VideoCodec::H264, timestamp * 3000, &frame)
                .unwrap();
            assert_eq!(&sealed[..12], &frame[..12], "the slice header stays clear");
            assert!(
                !sealed[12..].windows(3).any(|window| window == [0, 0, 1]),
                "no start code in the ciphertext"
            );
            let opened = decrypt_video(&keys, "alice", VideoCodec::H264, true, &sealed).unwrap();
            assert_eq!(opened, frame);
        }
        assert!(
            encryptor
                .encrypt_video(&keys, VideoCodec::Av1, 0, &frame)
                .is_err()
        );
    }

    #[test]
    fn vp8_keeps_its_first_bytes_clear() {
        let keys = KeyRing::default();
        keys.set_local_identity("alice");
        keys.set_key("alice", 0, b"alice's key material");
        let encryptor = FrameEncryptor::new();
        for keyframe in [true, false] {
            let frame: Vec<u8> = (0..400).map(|at| (at * 7 % 251) as u8).collect();
            let clear = vp8_clear_bytes(keyframe);
            let sealed = encryptor
                .seal(&keys, &frame, clear, [3; IV_LENGTH])
                .unwrap();
            assert_eq!(&sealed[..clear], &frame[..clear]);
            assert_ne!(&sealed[clear..frame.len()], &frame[clear..]);
            let opened = decrypt_video(&keys, "alice", VideoCodec::Vp8, keyframe, &sealed).unwrap();
            assert_eq!(opened, frame);
            // The wrong kind of frame fails to authenticate.
            assert!(decrypt_video(&keys, "alice", VideoCodec::Vp8, !keyframe, &sealed).is_err());
        }
    }

    #[test]
    fn keyframes_keep_their_pps_id_readable() {
        let keys = KeyRing::default();
        keys.set_local_identity("alice");
        keys.set_key("alice", 0, b"alice's key material");
        let encryptor = FrameEncryptor::new();
        // An IDR slice as x264 writes it: first_mb_in_slice 0 (1),
        // slice_type 7 (0001000), then pic_parameter_set_id 0 (1), which
        // falls past the clear byte.
        let mut frame = vec![0, 0, 0, 1, 0x65, 0b1000_1000, 0b1000_0000];
        frame.extend((0..1000).map(|at| (at * 31 % 251) as u8 | 1));
        assert_eq!(slice_header(&frame[5..]), Some([0, 7, 0]));
        for timestamp in 0..20 {
            let sealed = encryptor
                .encrypt_video(&keys, VideoCodec::H264, timestamp, &frame)
                .unwrap();
            assert_eq!(slice_header(&sealed[5..]), Some([0, 7, 0]));
        }
    }

    #[test]
    fn frames_take_the_form_receivers_see() {
        // A delimiter, SPS with a three-byte start code and a trailing
        // zero, PPS, then a slice.
        let frame = [
            0, 0, 0, 1, 9, 0xF0, 0, 0, 1, 0x67, 0x4D, 0, 0, 0, 0, 1, 0x68, 0xCE, 0, 0, 1, 0x65,
            0x88, 0, 0, 1, 0x41,
        ];
        let expected = [
            0, 0, 0, 1, 0x67, 0x4D, 0, 0, 0, 1, 0x68, 0xCE, 0, 0, 0, 1, 0x65, 0x88, 0, 0, 1, 0x41,
        ];
        assert_eq!(as_received(&frame).unwrap(), expected);
        assert!(as_received(&[0, 0, 1, 0x67, 0x4D]).is_none());
    }

    #[test]
    fn unescapes_rbsp() {
        assert!(needs_unescaping(&[1, 0, 0, 3, 1]));
        assert!(!needs_unescaping(&[1, 0, 0, 2, 1]));
        assert_eq!(unescape(&[1, 0, 0, 3, 1, 0, 0, 3]), [1, 0, 0, 1, 0, 0]);
        let data = [0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 4];
        assert_eq!(escape(&data), [0, 0, 3, 0, 0, 3, 1, 0, 0, 3, 2, 0, 0, 4]);
        assert_eq!(unescape(&escape(&data)), data);
    }
}
