//! What Rune is told of a watched picture's colours.

use icebreak_media_hw::color::{Color, Gamut, Matrix, Transfer};
use rune::native_surface::{ColorGamut, ColorInfo, Matrix as RuneMatrix, Transfer as RuneTransfer};

/// All of `color`, since Rune takes a YUV picture that says nothing for
/// BT.709's matrix and curve. SDR is drawn as its numbers are: a sender
/// makes them from a screen's own sRGB, and undoing BT.709's curve instead
/// would lighten the dark ones. HDR is tone mapped.
pub(crate) fn said(color: Color) -> ColorInfo {
    ColorInfo {
        matrix: match color.matrix {
            Matrix::Bt601 => RuneMatrix::Bt601,
            // RGB pictures use no matrix.
            Matrix::Rgb | Matrix::Bt709 => RuneMatrix::Bt709,
            Matrix::Bt2020 => RuneMatrix::Bt2020,
        },
        transfer: match color.transfer {
            Transfer::Pq => RuneTransfer::Pq,
            Transfer::Hlg => RuneTransfer::Hlg,
            Transfer::Srgb | Transfer::Bt709 => RuneTransfer::Srgb,
        },
        gamut: match color.gamut {
            Gamut::Bt709 => ColorGamut::Srgb,
            Gamut::Bt2020 => ColorGamut::Bt2020,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_every_pictures_colours() {
        let sdr = said(Color::BT601);
        assert_eq!(sdr.matrix, RuneMatrix::Bt601);
        assert_eq!(sdr.transfer, RuneTransfer::Srgb);
        assert_eq!(sdr.gamut, ColorGamut::Srgb);
        assert_eq!(said(Color::SRGB).transfer, RuneTransfer::Srgb);
        let hdr = said(Color {
            matrix: Matrix::Bt2020,
            ..Color::pq(Some(1000))
        });
        assert_eq!(hdr.matrix, RuneMatrix::Bt2020);
        assert_eq!(hdr.transfer, RuneTransfer::Pq);
        assert_eq!(hdr.gamut, ColorGamut::Bt2020);
    }
}
