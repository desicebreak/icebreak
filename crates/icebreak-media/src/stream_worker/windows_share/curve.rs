//! The numbers the shaders in `shaders.hlsl` work from, in plain functions:
//! the HDR tone curve, the colour matrix, the scaling filter and Windows'
//! SDR white. Rust hands the shaders these constants; the tests run on any
//! system, Windows or not.
//!
//! The tone curve is the Linux share's
//! (`icebreak-media-hw/src/linux/vulkan/tonemap.wgsl`): the same light,
//! counted from SDR white, gives the same picture on both.

/// Above this share of SDR white, the brightest channel rolls off towards
/// white instead of clipping.
pub const KNEE: f32 = 0.9;

/// The nits an HDR picture is taken to reach where the screen says none.
const PEAK_NITS: f32 = 1000.0;

/// The most taps a side the scaling filter takes: eight source pixels an
/// output pixel, enough for a 4K screen at 480p.
const MOST_TAPS: u32 = 4;

/// The nits of 1.0 in the float pictures Windows hands an HDR screen over as
/// (scRGB).
const SCRGB_NITS: f32 = 80.0;

/// An HDR screen, as the tone curve needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hdr {
    /// What it calls white for SDR content, in scRGB's units.
    pub white: f32,
    /// The brightest it shows, SDR white being 1.
    pub peak: f32,
}

/// The HDR screen of `DISPLAYCONFIG_SDR_WHITE_LEVEL`'s level, in thousandths
/// of 80 nits, whose output shows at most `peak_nits`, or 0 where it doesn't
/// say. None when Windows gave no SDR white.
pub fn hdr(level: u32, peak_nits: f32) -> Option<Hdr> {
    let white = level as f32 / 1000.0;
    let peak_nits = if peak_nits > 0.0 {
        peak_nits
    } else {
        PEAK_NITS
    };
    (level > 0).then(|| Hdr {
        white,
        peak: peak_nits.max(nits(white)) / nits(white),
    })
}

/// The same in nits, for the log.
pub fn nits(white: f32) -> f32 {
    white * SCRGB_NITS
}

/// What `ps_scale` does to an HDR screen's light, `colour` in scRGB's linear
/// units: the sRGB codes from 0 to 1 an SDR picture carries.
#[cfg(test)]
pub fn tone(colour: [f32; 3], Hdr { white, peak }: Hdr) -> [f32; 3] {
    let mut light = colour.map(|channel| (channel / white.max(0.001)).max(0.0));
    let brightest = light.into_iter().fold(0.0, f32::max);
    if brightest > KNEE {
        let above = (brightest - KNEE) / (1.0 - KNEE);
        let top = ((peak - KNEE) / (1.0 - KNEE)).max(1.0);
        let mapped = KNEE + (1.0 - KNEE) * above * (1.0 + above / (top * top)) / (1.0 + above);
        light = light.map(|channel| channel * (mapped.min(1.0) / brightest));
    }
    light.map(srgb_encode)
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
        let screen = hdr(3000, 960.0).unwrap();
        assert_eq!((screen.white, screen.peak), (3.0, 4.0));
        assert_eq!(nits(screen.white), 240.0);
        // Saying nothing, 1000 nits; never below SDR white.
        assert_eq!(hdr(2500, 0.0).unwrap().peak, 5.0);
        assert_eq!(hdr(5000, 300.0).unwrap().peak, 1.0);
        assert_eq!(hdr(0, 1000.0), None);
    }

    /// The codes `tonemap.wgsl` gives for light counted from SDR white, at
    /// the peak it takes where nothing says: 1000 over its 203 nit white.
    #[test]
    fn matches_the_linux_shares_curve() {
        let peak = 1000.0 / 203.0;
        let expected = [
            ([0.0, 0.0, 0.0], [0, 0, 0]),
            ([0.002, 0.002, 0.002], [7, 7, 7]),
            ([0.5, 0.5, 0.5], [188, 188, 188]),
            ([0.9, 0.9, 0.9], [243, 243, 243]),
            ([1.0, 1.0, 1.0], [249, 249, 249]),
            ([2.0, 2.0, 2.0], [254, 254, 254]),
            ([peak, peak, peak], [255, 255, 255]),
            ([100.0, 100.0, 100.0], [255, 255, 255]),
            // Bright colours keep their hue.
            ([2.0, 1.0, 0.5], [254, 187, 136]),
            ([4.0, 0.2, 0.1], [255, 63, 44]),
            // Out of BT.709's gamut: negative light is black.
            ([1.2, 1.1, -0.3], [252, 243, 0]),
        ];
        for (light, codes) in expected {
            let screen = Hdr { white: 3.0, peak };
            let shown = tone(light.map(|channel| channel * screen.white), screen);
            assert_eq!(shown.map(code), codes, "{light:?}");
        }
    }

    #[test]
    fn a_screen_no_brighter_than_sdr_white_clips_there() {
        let screen = Hdr {
            white: 1.0,
            peak: 1.0,
        };
        assert_eq!(tone([0.95; 3], screen).map(code), [249; 3]);
        assert_eq!(tone([2.0; 3], screen).map(code), [255; 3]);
    }

    #[test]
    fn a_bright_setting_read_as_80_nits_would_blow_out() {
        // The SDR white a 240 nit screen shows as white, divided by 1.0.
        let screen = hdr(1000, 1000.0).unwrap();
        assert!(code(tone([1.5; 3], screen)[0]) > 250);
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
