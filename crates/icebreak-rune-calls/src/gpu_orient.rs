//! How a GPU picture is turned to stand upright, as Rune takes it.

use rune::native_surface::Orient;

/// Rune's orientation for a picture turned `turns` quarter turns clockwise
/// to stand upright, then mirrored left to right if `flip`.
pub(crate) fn orient(turns: u8, flip: bool) -> Orient {
    let turned = match turns % 4 {
        1 => Orient::ROTATE_90_CW,
        2 => Orient::ROTATE_180,
        3 => Orient::ROTATE_270_CW,
        _ => Orient::UP,
    };
    let [a, b, c, d] = turned.0;
    // Mirrored in upright space: buffer = turned · flip.
    if flip { Orient([-a, b, -c, d]) } else { turned }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_and_mirrors_as_the_sender_says() {
        assert_eq!(orient(0, false), Orient::UP);
        assert_eq!(orient(1, false), Orient::ROTATE_90_CW);
        assert_eq!(orient(0, true), Orient::FLIP_H);
        assert_eq!(orient(1, true), Orient::TRANSPOSE);
        assert_eq!(orient(2, true), Orient::FLIP_V);
        assert_eq!(orient(3, true), Orient::TRANSVERSE);
    }
}
