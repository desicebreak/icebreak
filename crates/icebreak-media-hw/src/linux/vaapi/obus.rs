//! AV1 frames as cros-codecs' parser takes them: every OBU with its size.
//! Frames come from the RTP receiver as DAVE leaves them, the last OBU
//! without its size field (the AV1 RTP payload's form), which the parser
//! refuses.

use anyhow::{Context, Result, ensure};

/// The header bit that says an OBU carries its size.
const HAS_SIZE: u8 = 0x02;
/// The header bit that says an extension byte follows the header.
const EXTENSION: u8 = 0x04;

/// Whether every OBU in `unit` carries its size.
pub(super) fn all_sized(unit: &[u8]) -> bool {
    let mut at = 0;
    while at < unit.len() {
        if unit[at] & HAS_SIZE == 0 {
            return false;
        }
        let header = 1 + usize::from(unit[at] & EXTENSION != 0);
        let Some((size, used)) = unit.get(at + header..).and_then(leb128) else {
            return false;
        };
        at += header + used + size;
    }
    true
}

/// Writes `unit` into `out` with a size field on each OBU. Only the last
/// OBU may lack one: an OBU without it runs to the end of the frame.
pub(super) fn with_sizes(unit: &[u8], out: &mut Vec<u8>) -> Result<()> {
    out.clear();
    let mut at = 0;
    while at < unit.len() {
        let first = unit[at];
        let header = 1 + usize::from(first & EXTENSION != 0);
        let extension = unit.get(at + 1..at + header).context("an OBU cut short")?;
        let (size, start) = if first & HAS_SIZE != 0 {
            let (size, used) = unit
                .get(at + header..)
                .and_then(leb128)
                .context("an OBU's size cut short")?;
            (size, at + header + used)
        } else {
            (unit.len() - at - header, at + header)
        };
        let payload = unit
            .get(start..start + size)
            .context("an OBU longer than its frame")?;
        out.push(first | HAS_SIZE);
        out.extend_from_slice(extension);
        write_leb128(size, out);
        out.extend_from_slice(payload);
        at = start + size;
    }
    ensure!(!out.is_empty(), "an empty AV1 frame");
    Ok(())
}

/// A LEB128 number and the bytes it took, up to the eight AV1 allows.
fn leb128(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut value = 0usize;
    for (index, &byte) in bytes.iter().take(8).enumerate() {
        value |= usize::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            return Some((value, index + 1));
        }
    }
    None
}

fn write_leb128(mut value: usize, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// `unit` as DAVE leaves it: its last OBU's size field taken out.
#[cfg(test)]
pub(super) fn without_last_size(unit: &[u8]) -> Vec<u8> {
    let mut at = 0;
    loop {
        let header = 1 + usize::from(unit[at] & EXTENSION != 0);
        let (size, used) = leb128(&unit[at + header..]).unwrap();
        let next = at + header + used + size;
        if next >= unit.len() {
            let mut out = unit[..at + header].to_vec();
            out[at] &= !HAS_SIZE;
            out.extend_from_slice(&unit[at + header + used..]);
            return out;
        }
        at = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_the_last_obu_its_size_back() {
        // A temporal delimiter, then a 200-byte frame OBU with an extension.
        let mut unit = vec![2 << 3 | HAS_SIZE, 0];
        unit.extend([6 << 3 | HAS_SIZE | EXTENSION, 0x20]);
        write_leb128(200, &mut unit);
        unit.extend((0..200).map(|n| n as u8));
        assert!(all_sized(&unit));

        let dave = without_last_size(&unit);
        assert_eq!(dave.len(), unit.len() - 2);
        assert!(!all_sized(&dave));
        let mut out = vec![];
        with_sizes(&dave, &mut out).unwrap();
        assert_eq!(out, unit);

        assert!(with_sizes(&unit[..unit.len() - 1], &mut out).is_err());
        assert!(with_sizes(&[], &mut out).is_err());
    }
}
