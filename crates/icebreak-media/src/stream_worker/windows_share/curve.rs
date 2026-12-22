//! The numbers the shaders in `shaders.hlsl` work from, in plain functions:
//! the HDR tone curve, the colour matrix, the scaling filter and Windows'
//! SDR white. Rust hands the shaders these constants; the tests run on any
//! system, Windows or not.

/// Above this share of SDR white, light rolls off towards white instead of
/// clipping.
pub const KNEE: f32 = 0.9;

/// The most taps a side the scaling filter takes: eight source pixels an
/// output pixel, enough for a 4K screen at 480p.
const MOST_TAPS: u32 = 4;

/// The nits of 1.0 in the float pictures Windows hands an HDR screen over as
/// (scRGB).
const SCRGB_NITS: f32 = 80.0;

/// What an HDR screen calls white for SDR content, in scRGB's units, from
/// `DISPLAYCONFIG_SDR_WHITE_LEVEL`'s level, in thousandths of 80 nits.
/// None when Windows gave none.
pub fn sdr_white(level: u32) -> Option<f32> {
    (level > 0).then(|| level as f32 / 1000.0)
}

/// The same in nits, for the log.
pub fn nits(white: f32) -> f32 {
    white * SCRGB_NITS
}

/// What `ps_scale` does to one channel of an HDR screen's light: `light` in
/// scRGB's linear units, `white` as [`sdr_white`] gives it. The sRGB code
/// from 0 to 1 an SDR picture carries.
#[cfg(test)]
pub fn tone(light: f32, white: f32) -> f32 {
    let mut light = (light / white.max(0.001)).max(0.0);
    if light > KNEE {
        let over = (light - KNEE) / (1.0 - KNEE);
        light = KNEE + (1.0 - KNEE) * (1.0 - (-over).exp());
    }
    srgb_encode(light)
}

/// The sRGB transfer function, piecewise as it's defined, as the shader has
/// it.
#[cfg(test)]
fn srgb_encode(light: f32) -> f32 {
    if light <= 0.0031308 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

/// A row of the matrix from R'G'B' to one plane: the three weights, then the
/// offset, all from 0 to 1.
pub type Row = [f32; 4];

/// Y, U and V from R'G'B' in BT.601's limited range: what the encoder
/// declares, and what libyuv makes of a captured picture on the CPU path.
pub const BT601: [Row; 3] = [
    [
        65.481 / 255.0,
        128.553 / 255.0,
        24.966 / 255.0,
        16.0 / 255.0,
    ],
    [
        -37.797 / 255.0,
        -74.203 / 255.0,
        112.0 / 255.0,
        128.0 / 255.0,
    ],
    [
        112.0 / 255.0,
        -93.786 / 255.0,
        -18.214 / 255.0,
        128.0 / 255.0,
    ],
];

/// How many bilinear taps a side cover the source pixels behind an output
/// pixel when `source` pixels become `output`: one tap averages two pixels a
/// side, so a picture scaled past a half needs more, or thin lines and text
/// shimmer.
pub fn taps(source: u32, output: u32) -> u32 {
    source.div_ceil(output.max(1) * 2).clamp(1, MOST_TAPS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(value: f32) -> u8 {
        (value * 255.0).round() as u8
    }

    #[test]
    fn sdr_white_reads_windows_thousandths_of_80_nits() {
        assert_eq!(sdr_white(1000), Some(1.0));
        assert_eq!(sdr_white(3000), Some(3.0));
        assert_eq!(nits(sdr_white(3000).unwrap()), 240.0);
        assert_eq!(sdr_white(0), None);
    }

    #[test]
    fn what_the_screen_shows_below_the_knee_keeps_its_grey() {
        // A 240 nit SDR white: half of it is linear 0.5, sRGB 188.
        assert_eq!(code(tone(1.5, 3.0)), 188);
        assert_eq!(code(tone(0.0, 3.0)), 0);
        // Out of BT.709's gamut: negative light is black, not a wrap.
        assert_eq!(code(tone(-0.2, 3.0)), 0);
    }

    #[test]
    fn sdr_white_comes_out_near_white_and_highlights_roll_off() {
        let white = code(tone(3.0, 3.0));
        assert!((250..=252).contains(&white), "{white}");
        // 1000 nits on the same screen: white, not beyond it.
        assert_eq!(code(tone(12.5, 3.0)), 255);
        assert!(tone(4.0, 3.0) > tone(3.0, 3.0));
        assert!(tone(100.0, 3.0) <= 1.0);
    }

    #[test]
    fn a_bright_setting_read_as_80_nits_would_blow_out() {
        // The SDR white a 240 nit screen shows as white, divided by 1.0.
        assert!(code(tone(1.5, 1.0)) > 250);
    }

    fn apply(row: Row, rgb: [f32; 3]) -> u8 {
        code(row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2] + row[3])
    }

    #[test]
    fn bt601_limited_puts_black_white_and_red_where_they_belong() {
        let [y, u, v] = BT601;
        let black = [0.0, 0.0, 0.0];
        let white = [1.0, 1.0, 1.0];
        let red = [1.0, 0.0, 0.0];
        assert_eq!(
            [apply(y, black), apply(u, black), apply(v, black)],
            [16, 128, 128]
        );
        assert_eq!(
            [apply(y, white), apply(u, white), apply(v, white)],
            [235, 128, 128]
        );
        assert_eq!([apply(y, red), apply(u, red), apply(v, red)], [81, 90, 240]);
    }

    #[test]
    fn the_filter_covers_every_source_pixel() {
        assert_eq!(taps(1920, 1920), 1);
        assert_eq!(taps(2560, 1920), 1);
        assert_eq!(taps(3840, 1920), 1);
        assert_eq!(taps(3840, 1280), 2);
        assert_eq!(taps(3440, 854), 3);
        assert_eq!(taps(15360, 2), MOST_TAPS);
        assert_eq!(taps(2, 1920), 1);
    }
}
