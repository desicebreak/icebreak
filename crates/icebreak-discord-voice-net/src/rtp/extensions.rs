//! RTP header extension parsing and video orientation (CVO).

use super::VIDEO_ORIENTATION;

/// How to turn a camera's frame to show it upright, from the sender's
/// video orientation (3GPP TS 26.114, 7.4.5): a byte `0000CFRR`, the
/// quarter turns clockwise in `RR` and a left-right flip in `F`. The camera
/// bit `C` (front or back) changes nothing shown. libwebrtc, which Discord's
/// apps are built on, sends it on a frame's last packet whenever it isn't
/// upright, and once more when it turns back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orientation {
    /// Quarter turns clockwise, 0 to 3.
    pub turns: u8,
    /// Flipped left to right, after turning.
    pub flip: bool,
}

impl Orientation {
    pub fn from_cvo(byte: u8) -> Self {
        Self {
            turns: byte & 0x03,
            flip: byte & 0x04 != 0,
        }
    }
}

/// The video orientation among a packet's header extensions, `profile`
/// being the extension block's first word: one-byte elements (`0xBEDE`,
/// RFC 8285), as Discord sends, or two-byte ones (`0x100x`).
pub(super) fn orientation(profile: u16, elements: &[u8]) -> Option<Orientation> {
    let mut found = None;
    each_element(profile, elements, |id, value| {
        if id == VIDEO_ORIENTATION
            && let Some(&byte) = value.first()
        {
            found = Some(Orientation::from_cvo(byte));
            return true;
        }
        false
    });
    found
}

/// Calls `found` with each header extension element's id and value, `profile`
/// being the extension block's first word: one-byte elements (`0xBEDE`, RFC
/// 8285), as Discord sends, or two-byte ones (`0x100x`), until it returns true
/// or the block ends.
pub(super) fn each_element(
    profile: u16,
    mut elements: &[u8],
    mut found: impl FnMut(u8, &[u8]) -> bool,
) {
    let two_byte = profile & 0xfff0 == 0x1000;
    if profile != 0xbede && !two_byte {
        return;
    }
    while let Some((&first, rest)) = elements.split_first() {
        // A zero byte is padding in either form.
        if first == 0 {
            elements = rest;
            continue;
        }
        let Some((id, length, rest)) = (if two_byte {
            rest.split_first()
                .map(|(&length, rest)| (first, usize::from(length), rest))
        } else if first >> 4 == 15 {
            // Reserved: the block ends.
            None
        } else {
            Some((first >> 4, usize::from(first & 0x0f) + 1, rest))
        }) else {
            return;
        };
        let Some(value) = rest.get(..length) else {
            return;
        };
        if found(id, value) {
            return;
        }
        elements = &rest[length..];
    }
}
