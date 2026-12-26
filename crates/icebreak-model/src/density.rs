//! How many pixels of a display each point of the window takes, which the
//! window says as it's laid out and the pictures asked for follow: a preview
//! at its size in points alone is soft on a dense display.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Half pixels to each point, from two to four.
static HALVES: AtomicU32 = AtomicU32::new(2);

/// Says how many pixels a point takes now. Pictures asked for from here on
/// follow it; those already asked for keep the size they have.
pub fn set(pixels: f64) {
    HALVES.store(halves(pixels), Relaxed);
}

/// How many times its size in points a preview is asked for: 1, 1.5 or 2.
/// Past two the eye gains little and a picture costs far more to fetch.
pub fn get() -> f64 {
    f64::from(HALVES.load(Relaxed)) / 2.0
}

/// `side`, in points, in the pixels previews come in now.
pub fn pixels(side: u32) -> u32 {
    side * HALVES.load(Relaxed) / 2
}

/// Rounded up to a half, so a zoom a little off doesn't ask for every
/// picture at another size, and one just over a step isn't soft.
fn halves(pixels: f64) -> u32 {
    if pixels.is_finite() {
        ((pixels * 2.0 - 0.1).ceil() as u32).clamp(2, 4)
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::halves;

    #[test]
    fn previews_come_in_steps_of_a_half_up_to_two() {
        for (pixels, wanted) in [
            (0.0, 2),
            (0.8, 2),
            (1.0, 2),
            (1.04, 2),
            (1.25, 3),
            (1.5, 3),
            (1.75, 4),
            (2.0, 4),
            (3.0, 4),
            (f64::NAN, 2),
        ] {
            assert_eq!(halves(pixels), wanted, "{pixels}");
        }
    }
}
