//! What Android's decoders and video containers say of a picture's colours,
//! as `MediaFormat`'s numbers, turned into a [`Color`]. Apart from
//! `android/`, so every platform tests it.

use crate::color::{Color, Gamut, Matrix, Range, Transfer};

/// `MediaFormat.COLOR_STANDARD_*`.
pub const STANDARD_BT709: i32 = 1;
pub const STANDARD_BT601_PAL: i32 = 2;
pub const STANDARD_BT601_NTSC: i32 = 4;
pub const STANDARD_BT2020: i32 = 6;
/// `MediaFormat.COLOR_TRANSFER_*`.
pub const TRANSFER_SDR: i32 = 3;
pub const TRANSFER_ST2084: i32 = 6;
pub const TRANSFER_HLG: i32 = 7;
/// `MediaFormat.COLOR_RANGE_*`.
pub const RANGE_FULL: i32 = 1;
pub const RANGE_LIMITED: i32 = 2;

/// A picture's colour description as `MediaFormat` gives it: each part
/// absent where nothing says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Described {
    pub standard: Option<i32>,
    pub transfer: Option<i32>,
    pub range: Option<i32>,
    /// The content's brightest pixel (MaxCLL), in cd/m².
    pub peak_nits: Option<u16>,
}

impl Described {
    pub fn hdr(self) -> bool {
        matches!(self.transfer, Some(TRANSFER_ST2084 | TRANSFER_HLG))
    }

    /// This description, with the parts `later` says in place of its own.
    pub fn updated(self, later: Self) -> Self {
        Self {
            standard: later.standard.or(self.standard),
            transfer: later.transfer.or(self.transfer),
            range: later.range.or(self.range),
            peak_nits: later.peak_nits.or(self.peak_nits),
        }
    }

    /// The colours of a picture `height` pixels high. What's unsaid is taken
    /// as players take it: BT.2020 for HDR, else BT.709 for HD and BT.601
    /// below it, of video's limited range.
    pub fn color(self, height: u32) -> Color {
        let transfer = match self.transfer {
            Some(TRANSFER_ST2084) => Transfer::Pq,
            Some(TRANSFER_HLG) => Transfer::Hlg,
            _ => Transfer::Bt709,
        };
        let (matrix, gamut) = match self.standard {
            Some(STANDARD_BT709) => (Matrix::Bt709, Gamut::Bt709),
            Some(STANDARD_BT601_PAL | STANDARD_BT601_NTSC) => (Matrix::Bt601, Gamut::Bt709),
            Some(STANDARD_BT2020) => (Matrix::Bt2020, Gamut::Bt2020),
            _ if self.hdr() => (Matrix::Bt2020, Gamut::Bt2020),
            _ if height >= 720 => (Matrix::Bt709, Gamut::Bt709),
            _ => (Matrix::Bt601, Gamut::Bt709),
        };
        Color {
            matrix,
            transfer,
            gamut,
            range: if self.range == Some(RANGE_FULL) {
                Range::Full
            } else {
                Range::Limited
            },
            // HLG's brightness is relative to the screen's: no peak to say.
            peak_nits: self.peak_nits.filter(|_| transfer == Transfer::Pq),
        }
    }

    /// The colours of a watched stream's picture, by the rule the desktop's
    /// decoders have (`signal.rs`): 8-bit SDR is taken as [`Color::BT601`]
    /// whatever it says, as Discord's streams always were; HDR and 10-bit at
    /// their word, and BT.709 or BT.2020 at any size where they say none.
    pub fn watched(self, ten_bit: bool) -> Color {
        if !self.hdr() && !ten_bit {
            return Color::BT601;
        }
        self.color(720)
    }
}

/// MaxCLL from `MediaFormat`'s `hdr-static-info`, CTA-861.3's static
/// metadata as Android packs it: a type byte, eight chromaticities and two
/// luminances of the mastering screen, then MaxCLL and MaxFALL, each 16 bits
/// little-endian.
pub fn max_cll(static_info: &[u8]) -> Option<u16> {
    let bytes = static_info.get(21..23)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]])).filter(|&nits| nits > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_the_format_says() {
        let described = Described {
            standard: Some(STANDARD_BT2020),
            transfer: Some(TRANSFER_ST2084),
            range: Some(RANGE_FULL),
            peak_nits: Some(1000),
        };
        let color = described.color(2160);
        assert_eq!(color.matrix, Matrix::Bt2020);
        assert_eq!(color.gamut, Gamut::Bt2020);
        assert_eq!(color.transfer, Transfer::Pq);
        assert_eq!(color.range, Range::Full);
        assert_eq!(color.peak_nits, Some(1000));
        let hlg = Described {
            transfer: Some(TRANSFER_HLG),
            standard: None,
            range: None,
            ..described
        };
        let color = hlg.color(1080);
        assert_eq!(color.matrix, Matrix::Bt2020);
        assert_eq!(color.peak_nits, None);
        assert_eq!(color.range, Range::Limited);
    }

    #[test]
    fn takes_what_is_unsaid_by_the_size() {
        assert_eq!(Described::default().color(480), Color::BT601);
        let hd = Described::default().color(720);
        assert_eq!(hd.matrix, Matrix::Bt709);
        assert_eq!(hd.range, Range::Limited);
    }

    #[test]
    fn a_watched_stream_in_8_bit_sdr_is_bt601() {
        let described = Described {
            standard: Some(STANDARD_BT709),
            transfer: Some(TRANSFER_SDR),
            range: Some(RANGE_FULL),
            peak_nits: None,
        };
        assert_eq!(described.watched(false), Color::BT601);
        assert_eq!(described.watched(true).matrix, Matrix::Bt709);
        let pq = Described {
            transfer: Some(TRANSFER_ST2084),
            ..Described::default()
        };
        assert_eq!(pq.watched(false).transfer, Transfer::Pq);
    }

    #[test]
    fn a_later_format_keeps_what_it_leaves_unsaid() {
        let first = Described {
            standard: Some(STANDARD_BT2020),
            peak_nits: Some(600),
            ..Described::default()
        };
        let later = first.updated(Described {
            standard: Some(STANDARD_BT709),
            ..Described::default()
        });
        assert_eq!(later.standard, Some(STANDARD_BT709));
        assert_eq!(later.peak_nits, Some(600));
    }

    #[test]
    fn reads_the_content_light_level() {
        let mut info = [0u8; 25];
        info[21..23].copy_from_slice(&1000u16.to_le_bytes());
        assert_eq!(max_cll(&info), Some(1000));
        assert_eq!(max_cll(&[0; 25]), None);
        assert_eq!(max_cll(&[0; 10]), None);
    }
}
