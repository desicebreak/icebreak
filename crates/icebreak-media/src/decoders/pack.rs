//! Packs the pictures the pickers hold for when they open, thousands of them:
//! QOI, which loses nothing and unpacks a tile in less than a tenth of a
//! millisecond, so the window unpacks one as it draws it.

use icebreak_model::chat::{PackedBytes, PackedPixels, Picture, Pixels};

/// `picture` with its pixels packed, or as it was when that saves less than a
/// quarter of them.
pub fn pack(mut picture: Picture) -> Picture {
    let length = picture.rgba.len();
    let packed = qoi::encode_to_vec(&picture.rgba[..], picture.width, picture.height)
        .inspect_err(|error| tracing::debug!(%error, "could not pack a picture"));
    if let Ok(packed) = packed
        && packed.len() < length / 4 * 3
    {
        let packed = PackedPixels::new(keep(packed), length, unpack);
        picture.rgba = Pixels::packed(picture.width, picture.height, packed);
    }
    picture
}

/// On the [shelf](super::shelf) where there is one, or else in memory.
fn keep(packed: Vec<u8>) -> PackedBytes {
    #[cfg(unix)]
    if let Some(shelved) = super::shelf::put(&packed) {
        return Box::new(shelved);
    }
    Box::new(packed.into_boxed_slice())
}

fn unpack(packed: &[u8], length: usize) -> Vec<u8> {
    let mut pixels = vec![0; length];
    if let Err(error) = qoi::decode_to_buf(&mut pixels, packed) {
        tracing::warn!(%error, "could not unpack a picture");
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(rgba: Vec<u8>) -> Picture {
        Picture {
            width: 64,
            height: 64,
            rgba: Pixels::new(64, 64, rgba),
            animation: None,
        }
    }

    #[test]
    fn a_packed_picture_unpacks_to_the_same_pixels() {
        let mut rgba = Vec::new();
        for at in 0..64 * 64_u32 {
            let shade = (at / 64) as u8;
            rgba.extend([
                shade,
                shade / 2,
                255 - shade,
                if at % 7 == 0 { 0 } else { 255 },
            ]);
        }
        let packed = pack(picture(rgba.clone()));
        assert!(packed.rgba.held() < rgba.len() / 2);
        assert_eq!(packed.rgba.straight_rgba(), rgba);
        // Reading a copy leaves it packed.
        assert!(packed.rgba.held() < rgba.len() / 2);
        assert_eq!(packed.rgba[..], rgba[..]);
    }

    #[test]
    fn noise_stays_as_it_is() {
        let mut seed = 1_u32;
        let noise: Vec<u8> = std::iter::repeat_with(|| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        })
        .take(64 * 64 * 4)
        .collect();
        assert_eq!(pack(picture(noise.clone())).rgba.held(), noise.len());
    }
}
