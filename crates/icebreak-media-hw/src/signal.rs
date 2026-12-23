//! What a decoded picture's numbers mean, from what its stream says.

use crate::color::{Color, Gamut, Matrix, Range, Transfer};

/// H.273's codes, as FFmpeg keeps them on a decoded picture, and the HDR
/// metadata in cd/m², 0 where the stream has none. Laid out as the shim's
/// `IceSignal`, in VA-API's and Direct3D's alike.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub(crate) struct Signal {
    pub transfer: i32,
    pub primaries: i32,
    pub matrix: i32,
    pub range: i32,
    /// The brightest pixel of the content (MaxCLL).
    pub max_cll: i32,
    /// The brightest the mastering screen showed.
    pub mastering_peak: i32,
    /// Whether the picture came out as P010.
    pub ten_bit: i32,
}

/// Transfer codes: SMPTE ST 2084's and ARIB STD-B67's.
const PQ: i32 = 16;
const HLG: i32 = 18;
/// BT.2020's primaries, and the code for none given.
const PRIMARIES_BT2020: i32 = 9;
const UNSPECIFIED: i32 = 2;
/// The full range's code (JPEG's).
const FULL: i32 = 2;

impl Signal {
    /// A video file's colours, of a picture `height` rows tall: as the file
    /// says, and BT.709 for HD and BT.601 below it where it names no matrix,
    /// as the CPU's decoder draws it. HDR is taken as a stream's is.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn file_color(&self, height: u32, before: Option<Color>) -> Color {
        if matches!(self.transfer, PQ | HLG) {
            return self.color(before);
        }
        let wide = self.primaries == PRIMARIES_BT2020;
        Color {
            matrix: match self.matrix {
                1 => Matrix::Bt709,
                9 | 10 => Matrix::Bt2020,
                UNSPECIFIED if height >= 720 => Matrix::Bt709,
                _ => Matrix::Bt601,
            },
            transfer: Transfer::Bt709,
            gamut: if wide { Gamut::Bt2020 } else { Gamut::Bt709 },
            range: if self.range == FULL {
                Range::Full
            } else {
                Range::Limited
            },
            peak_nits: None,
        }
    }

    /// The picture's colours. 8-bit SDR streams are taken as
    /// [`Color::BT601`] whatever they say, as Discord's always were. HDR and
    /// 10-bit ones are taken at their word. `before` is the picture before:
    /// a stream may give its peak with its keyframes only.
    pub(crate) fn color(&self, before: Option<Color>) -> Color {
        let transfer = match self.transfer {
            PQ => Transfer::Pq,
            HLG => Transfer::Hlg,
            _ => Transfer::Bt709,
        };
        let hdr = transfer != Transfer::Bt709;
        if !hdr && self.ten_bit == 0 {
            return Color::BT601;
        }
        let wide = self.primaries == PRIMARIES_BT2020 || (hdr && self.primaries == UNSPECIFIED);
        let peak = [self.max_cll, self.mastering_peak]
            .into_iter()
            .find(|&nits| nits > 0)
            .and_then(|nits| u16::try_from(nits).ok());
        let known = before
            .filter(|before| before.transfer == transfer)
            .and_then(|before| before.peak_nits);
        Color {
            matrix: match self.matrix {
                1 => Matrix::Bt709,
                5 | 6 => Matrix::Bt601,
                9 | 10 => Matrix::Bt2020,
                _ if hdr => Matrix::Bt2020,
                _ => Matrix::Bt709,
            },
            transfer,
            gamut: if wide { Gamut::Bt2020 } else { Gamut::Bt709 },
            range: if self.range == FULL {
                Range::Full
            } else {
                Range::Limited
            },
            // HLG's brightness is relative to the screen's: no peak to say.
            peak_nits: (transfer == Transfer::Pq).then(|| peak.or(known)).flatten(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pq() -> Signal {
        Signal {
            transfer: PQ,
            primaries: PRIMARIES_BT2020,
            matrix: 9,
            range: 1,
            ten_bit: 1,
            ..Signal::default()
        }
    }

    #[test]
    fn eight_bit_sdr_is_taken_as_it_always_was() {
        for matrix in [1, 2, 5, 9] {
            let signal = Signal {
                transfer: 1,
                primaries: 1,
                matrix,
                range: FULL,
                max_cll: 500,
                ..Signal::default()
            };
            assert_eq!(signal.color(None), Color::BT601);
        }
    }

    #[test]
    fn a_files_colours_are_its_own() {
        let said = |matrix, range| Signal {
            matrix,
            range,
            transfer: 1,
            primaries: UNSPECIFIED,
            ..Signal::default()
        };
        assert_eq!(said(1, 1).file_color(90, None).matrix, Matrix::Bt709);
        assert_eq!(said(6, 1).file_color(1080, None).matrix, Matrix::Bt601);
        assert_eq!(
            said(UNSPECIFIED, 1).file_color(720, None).matrix,
            Matrix::Bt709
        );
        assert_eq!(
            said(UNSPECIFIED, 1).file_color(480, None).matrix,
            Matrix::Bt601
        );
        assert_eq!(said(1, FULL).file_color(720, None).range, Range::Full);
        assert_eq!(said(1, 1).file_color(720, None).range, Range::Limited);
        assert_eq!(pq().file_color(1080, None), pq().color(None));
    }

    #[test]
    fn hdr_is_what_the_stream_says() {
        let color = pq().color(None);
        assert_eq!(color.transfer, Transfer::Pq);
        assert_eq!(color.matrix, Matrix::Bt2020);
        assert_eq!(color.gamut, Gamut::Bt2020);
        assert_eq!(color.range, Range::Limited);
        assert_eq!(color.peak_nits, None);
        // Nothing but the curve said: BT.2020, as HDR video is.
        let bare = Signal {
            transfer: HLG,
            primaries: UNSPECIFIED,
            matrix: UNSPECIFIED,
            max_cll: 1000,
            ..Signal::default()
        };
        let color = bare.color(None);
        assert_eq!(color.transfer, Transfer::Hlg);
        assert_eq!(color.matrix, Matrix::Bt2020);
        assert_eq!(color.gamut, Gamut::Bt2020);
        assert_eq!(color.peak_nits, None);
    }

    #[test]
    fn the_peak_is_the_contents_then_the_screens_then_the_last_one_said() {
        let said = Signal {
            max_cll: 600,
            mastering_peak: 1000,
            ..pq()
        };
        let first = said.color(None);
        assert_eq!(first.peak_nits, Some(600));
        let screen = Signal { max_cll: 0, ..said };
        assert_eq!(screen.color(None).peak_nits, Some(1000));
        assert_eq!(pq().color(Some(first)), first);
        let hlg = Color {
            transfer: Transfer::Hlg,
            ..first
        };
        assert_eq!(pq().color(Some(hlg)).peak_nits, None);
    }

    #[test]
    fn ten_bit_sdr_is_what_the_stream_says() {
        let signal = Signal {
            transfer: 1,
            primaries: UNSPECIFIED,
            matrix: UNSPECIFIED,
            ten_bit: 1,
            ..Signal::default()
        };
        let color = signal.color(None);
        assert_eq!(color.transfer, Transfer::Bt709);
        assert_eq!(color.matrix, Matrix::Bt709);
        assert_eq!(color.gamut, Gamut::Bt709);
        let old = Signal {
            matrix: 6,
            range: FULL,
            ..signal
        };
        assert_eq!(old.color(None).matrix, Matrix::Bt601);
        assert_eq!(old.color(None).range, Range::Full);
    }
}
