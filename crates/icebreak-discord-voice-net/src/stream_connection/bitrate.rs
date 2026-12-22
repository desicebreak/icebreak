//! The most a share or a camera may send, and when a share's encoder is
//! told of the stream's new target.

/// The most bit/s any share is announced at, and sent at: 0.12 bits a pixel a
/// frame for 3840x2160 at 60 is past it.
pub const MOST_BITRATE: u32 = 35_000_000;

/// The least any share is announced at, so that a small picture or a low frame
/// rate isn't starved by its bits a pixel.
pub const LEAST_BITRATE: u32 = 3_500_000;

/// The bits a pixel from which a share is announced at no less than Discord's
/// client sends at its height. A share asked to take less than this is meant
/// for a slow uplink.
const FULL_BITS: f64 = 0.07;

/// The most bit/s a share of `width` by `height` at `fps` may take:
/// `bits_per_pixel` a frame of it, no less than Discord's client sends unless
/// asked for under [`FULL_BITS`], within [`LEAST_BITRATE`] and
/// [`MOST_BITRATE`]. Op 12 announces it, and [`crate::congestion`] keeps the
/// stream under it, lower where the network carries less.
///
/// Discord documents no maximum for op 12's `max_bitrate`
/// (docs.discord.food, Voice Connections, Stream Structure).
pub fn max_bitrate(width: u32, height: u32, fps: u32, bits_per_pixel: f64) -> u32 {
    let pixels = f64::from(width) * f64::from(height) * f64::from(fps);
    let least = if bits_per_pixel < FULL_BITS {
        LEAST_BITRATE
    } else {
        client_max_bitrate(height)
    };
    ((pixels * bits_per_pixel) as u64).clamp(u64::from(least), u64::from(MOST_BITRATE)) as u32
}

/// The most bit/s Discord's client sends for a picture of `height` lines, which
/// a call's camera keeps to: 3.5 Mbit/s up to 720p, 9 Mbit/s above.
pub(crate) fn client_max_bitrate(height: u32) -> u32 {
    if height > 720 { 9_000_000 } else { 3_500_000 }
}

/// Whether an encoder aimed at `aimed` kbit/s is told to aim at `wanted`,
/// under a cap of `cap`: a fall once it's a tenth below, a rise once it's a
/// quarter above, so a target that wanders doesn't keep changing the rate
/// control. A rise that reaches the cap needs only the tenth, or an encoder
/// within a quarter of it would never get there.
pub fn follows(aimed: u32, wanted: u32, cap: u32) -> bool {
    let margin = if wanted > aimed && wanted < cap {
        aimed / 4
    } else {
        aimed / 10
    };
    wanted.abs_diff(aimed) > margin
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_capped_by_its_bits_a_pixel() {
        // Lean, Balanced and Sharp.
        assert_eq!(max_bitrate(1920, 1080, 30, 0.07), 9_000_000);
        assert_eq!(max_bitrate(1920, 1080, 60, 0.07), 9_000_000);
        assert_eq!(max_bitrate(1920, 1080, 60, 0.12), 14_929_920);
        assert_eq!(max_bitrate(3440, 1440, 60, 0.07), 20_805_120);
        assert_eq!(max_bitrate(3840, 2160, 60, 0.12), MOST_BITRATE);
        assert_eq!(max_bitrate(1920, 1080, 60, 0.03), 3_732_480);
        assert_eq!(max_bitrate(1280, 720, 30, 0.03), LEAST_BITRATE);
        assert_eq!(max_bitrate(1280, 720, 60, 0.12), 6_635_520);
        assert_eq!(max_bitrate(0, 0, 0, 0.07), LEAST_BITRATE);
    }

    #[test]
    fn an_encoder_follows_a_fall_at_a_tenth_and_a_rise_at_a_quarter() {
        let cap = 35_000;
        assert!(!follows(10_000, 9_000, cap), "a tenth down is not past it");
        assert!(follows(10_000, 8_999, cap));
        assert!(!follows(10_000, 12_500, cap), "nor a quarter up");
        assert!(follows(10_000, 12_501, cap));
        assert!(!follows(10_000, 10_000, cap));
    }

    #[test]
    fn an_encoder_within_a_quarter_of_the_cap_still_reaches_it() {
        assert!(follows(30_000, 35_000, 35_000));
        assert!(!follows(30_000, 34_999, 35_000));
        assert!(!follows(32_000, 35_000, 35_000), "within a tenth of it");
        assert!(follows(35_000, 8_000, 8_000), "and a lower cap is a fall");
    }
}
