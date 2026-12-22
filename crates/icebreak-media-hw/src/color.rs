//! What a picture's numbers mean: how they turn into light. Every DMA-BUF
//! says it, so whoever converts, encodes or shows one needn't guess.

use serde::{Deserialize, Serialize};

/// The matrix that made the numbers from RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Matrix {
    /// The picture is RGB itself.
    Rgb,
    Bt601,
    Bt709,
    /// BT.2020's, not constant luminance.
    Bt2020,
}

/// The curve between a number and its light.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transfer {
    Srgb,
    Bt709,
    /// SMPTE ST 2084, HDR10's.
    Pq,
    /// ARIB STD-B67, hybrid log-gamma.
    Hlg,
}

/// The primaries the light is mixed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gamut {
    /// BT.709's, which sRGB shares.
    Bt709,
    Bt2020,
}

/// How much of the numbers' range carries the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    Full,
    /// Video's: 16 to 235 for 8-bit luma.
    Limited,
}

/// A picture's colour description.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color {
    pub matrix: Matrix,
    pub transfer: Transfer,
    pub gamut: Gamut,
    pub range: Range,
    /// The brightest the content goes, in cd/m², where something says:
    /// for tone mapping [`Transfer::Pq`] and [`Transfer::Hlg`].
    pub peak_nits: Option<u16>,
}

impl Color {
    /// What a screen or window is in unless it says otherwise: sRGB of the
    /// full range.
    pub const SRGB: Self = Self {
        matrix: Matrix::Rgb,
        transfer: Transfer::Srgb,
        gamut: Gamut::Bt709,
        range: Range::Full,
        peak_nits: None,
    };

    /// What YUV video is taken for when nothing says: BT.601 of video's
    /// range, as cameras film and Discord's streams are.
    pub const BT601: Self = Self {
        matrix: Matrix::Bt601,
        transfer: Transfer::Bt709,
        gamut: Gamut::Bt709,
        range: Range::Limited,
        peak_nits: None,
    };

    /// A captured picture of DRM's `fourcc` that says nothing of its
    /// colours: a camera's YUV, or a screen's RGB.
    pub fn of(fourcc: u32) -> Self {
        match &fourcc.to_le_bytes() {
            b"YUYV" | b"NV12" | b"YU12" => Self::BT601,
            _ => Self::SRGB,
        }
    }

    /// HDR10 RGB, as a compositor draws an HDR screen: PQ in BT.2020's
    /// gamut, full range.
    pub const fn pq(peak_nits: Option<u16>) -> Self {
        Self {
            matrix: Matrix::Rgb,
            transfer: Transfer::Pq,
            gamut: Gamut::Bt2020,
            range: Range::Full,
            peak_nits,
        }
    }
}
