//! An H264 sequence parameter set as libwebrtc's depacketizer leaves it.
//! libwebrtc rewrites an incoming SPS whose VUI doesn't promise pictures in
//! decoding order, so its decoder holds none back: it adds the bitstream
//! restriction, with no reordering and as many pictures buffered as the
//! stream refers to. Receivers authenticate the clear part of an encrypted
//! frame as their depacketizer hands it over, so a frame is encrypted with
//! the SPS rewritten already, or libwebrtc can't open it. x264 writes an
//! SPS libwebrtc leaves alone; the GPUs' encoders don't.

use super::video::{escape, unescape};

/// The profiles whose SPS says its chroma format, bit depths and scaling.
const HIGH_PROFILES: [u8; 13] = [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135];

/// `nal`, an SPS NAL unit from its header, as libwebrtc's depacketizer
/// rewrites it; `None` when libwebrtc leaves it as it is, or when it's one
/// this doesn't read (with scaling matrices), which is sent as it is.
pub(super) fn as_libwebrtc_reads(nal: &[u8]) -> Option<Vec<u8>> {
    let (&header, payload) = nal.split_first()?;
    let rbsp = unescape(payload);
    let mut bits = Bits::new(&rbsp);
    let profile = bits.bits(8)?;
    bits.skip(16)?;
    bits.golomb()?;
    if HIGH_PROFILES.contains(&(profile as u8)) {
        if bits.golomb()? == 3 {
            bits.skip(1)?;
        }
        bits.golomb()?;
        bits.golomb()?;
        bits.skip(1)?;
        if bits.bit()? == 1 {
            return None;
        }
    }
    bits.golomb()?;
    match bits.golomb()? {
        0 => {
            bits.golomb()?;
        }
        1 => {
            bits.skip(1)?;
            bits.golomb()?;
            bits.golomb()?;
            for _ in 0..bits.golomb()? {
                bits.golomb()?;
            }
        }
        _ => {}
    }
    let references = bits.golomb()?;
    bits.skip(1)?;
    bits.golomb()?;
    bits.golomb()?;
    if bits.bit()? == 0 {
        bits.skip(1)?;
    }
    bits.skip(1)?;
    if bits.bit()? == 1 {
        for _ in 0..4 {
            bits.golomb()?;
        }
    }
    let mut out = Writer::default();
    let cut = bits.at;
    if bits.bit()? == 0 {
        copy(&rbsp, cut, &mut out)?;
        out.bit(1);
        // No aspect ratio, overscan, signal type, chroma location, timing,
        // HRD or picture structure.
        for _ in 0..8 {
            out.bit(0);
        }
    } else {
        skip_vui(&mut bits)?;
        let cut = bits.at;
        if bits.bit()? == 1 {
            bits.skip(1)?;
            for _ in 0..4 {
                bits.golomb()?;
            }
            let (reorder, buffered) = (bits.golomb()?, bits.golomb()?);
            if reorder == 0 && buffered <= references {
                return None;
            }
        }
        copy(&rbsp, cut, &mut out)?;
    }
    // bitstream_restriction_flag and motion_vectors_over_pic_boundaries,
    // then what's assumed when they're missing, as libwebrtc writes them:
    // two bytes a picture, one bit a macroblock, vectors of 16 bits.
    out.bit(1);
    out.bit(1);
    for value in [2, 1, 16, 16, 0, references] {
        out.golomb(value);
    }
    let mut nal = vec![header];
    nal.extend(escape(&out.finish()));
    Some(nal)
}

/// Reads a VUI up to its bitstream restriction.
fn skip_vui(bits: &mut Bits<'_>) -> Option<()> {
    if bits.bit()? == 1 && bits.bits(8)? == 255 {
        bits.skip(32)?;
    }
    if bits.bit()? == 1 {
        bits.skip(1)?;
    }
    if bits.bit()? == 1 {
        bits.skip(4)?;
        if bits.bit()? == 1 {
            bits.skip(24)?;
        }
    }
    if bits.bit()? == 1 {
        bits.golomb()?;
        bits.golomb()?;
    }
    if bits.bit()? == 1 {
        bits.skip(65)?;
    }
    let mut hrd = false;
    for _ in 0..2 {
        if bits.bit()? == 1 {
            hrd = true;
            let count = bits.golomb()? + 1;
            bits.skip(8)?;
            for _ in 0..count {
                bits.golomb()?;
                bits.golomb()?;
                bits.skip(1)?;
            }
            bits.skip(20)?;
        }
    }
    if hrd {
        bits.skip(1)?;
    }
    bits.skip(1)
}

/// Copies the first `count` bits of `data`.
fn copy(data: &[u8], count: usize, out: &mut Writer) -> Option<()> {
    let mut bits = Bits::new(data);
    for _ in 0..count {
        out.bit(bits.bit()?);
    }
    Some(())
}

/// Reads a bitstream, most significant bit first.
pub(super) struct Bits<'a> {
    data: &'a [u8],
    /// The next bit's index.
    at: usize,
}

impl<'a> Bits<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    pub(super) fn bit(&mut self) -> Option<u32> {
        let byte = *self.data.get(self.at / 8)?;
        self.at += 1;
        Some(u32::from((byte >> (7 - (self.at - 1) % 8)) & 1))
    }

    fn bits(&mut self, count: usize) -> Option<u32> {
        (0..count).try_fold(0, |value, _| Some((value << 1) | self.bit()?))
    }

    fn skip(&mut self, count: usize) -> Option<()> {
        self.at += count;
        (self.at <= self.data.len() * 8).then_some(())
    }

    /// An unsigned Exp-Golomb value, `ue(v)`; a signed one, `se(v)`, reads
    /// the same bits.
    pub(super) fn golomb(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        let value = self.bits(zeros)?;
        Some((1u32 << zeros) - 1 + value)
    }
}

/// Writes a bitstream, most significant bit first.
#[derive(Default)]
struct Writer {
    data: Vec<u8>,
    count: usize,
}

impl Writer {
    fn bit(&mut self, bit: u32) {
        if self.count.is_multiple_of(8) {
            self.data.push(0);
        }
        if bit != 0 {
            *self.data.last_mut().expect("pushed above") |= 0x80 >> (self.count % 8);
        }
        self.count += 1;
    }

    fn golomb(&mut self, value: u32) {
        let coded = u64::from(value) + 1;
        let width = 64 - coded.leading_zeros();
        for _ in 1..width {
            self.bit(0);
        }
        for at in (0..width).rev() {
            self.bit(((coded >> at) & 1) as u32);
        }
    }

    /// The bits, with the RBSP's stop bit and zeros to the byte's end.
    fn finish(mut self) -> Vec<u8> {
        self.bit(1);
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Main-profile SPS for 1280×720 with one reference: without a VUI,
    /// or with one saying the timing, as the GPUs' encoders write them, and
    /// with the bitstream restriction libwebrtc adds when `restricted`.
    fn sps(timing: Option<(u32, u32)>, restricted: bool) -> Vec<u8> {
        let mut out = Writer::default();
        for (value, count) in [(77, 8), (0, 8), (31, 8)] {
            put(&mut out, value, count);
        }
        // sps id, log2_max_frame_num - 4, POC type 0 and its lsb, refs.
        for value in [0, 4, 0, 4, 1] {
            out.golomb(value);
        }
        out.bit(0);
        out.golomb(79);
        out.golomb(44);
        // Frames only, 8×8 inference, no cropping.
        for bit in [1, 1, 0] {
            out.bit(bit);
        }
        match timing {
            None if !restricted => out.bit(0),
            None => {
                out.bit(1);
                for _ in 0..8 {
                    out.bit(0);
                }
            }
            Some((tick, scale)) => {
                out.bit(1);
                for _ in 0..4 {
                    out.bit(0);
                }
                out.bit(1);
                put(&mut out, tick, 32);
                put(&mut out, scale, 32);
                // Fixed rate, HRDs, picture structure.
                for _ in 0..4 {
                    out.bit(0);
                }
            }
        }
        match (timing, restricted) {
            (Some(_), false) => out.bit(0),
            (_, true) => {
                out.bit(1);
                out.bit(1);
                for value in [2, 1, 16, 16, 0, 1] {
                    out.golomb(value);
                }
            }
            (None, false) => {}
        }
        let mut nal = vec![0x67];
        nal.extend(escape(&out.finish()));
        nal
    }

    fn put(out: &mut Writer, value: u32, count: u32) {
        for at in (0..count).rev() {
            out.bit((value >> at) & 1);
        }
    }

    #[test]
    fn adds_the_bitstream_restriction_libwebrtc_would() {
        for timing in [None, Some((1, 60))] {
            let rewritten = as_libwebrtc_reads(&sps(timing, false));
            assert_eq!(rewritten, Some(sps(timing, true)), "{timing:?}");
            // libwebrtc leaves the rewritten one alone.
            assert_eq!(as_libwebrtc_reads(&sps(timing, true)), None, "{timing:?}");
        }
        assert_eq!(as_libwebrtc_reads(&[0x67]), None);
    }
}
