//! The preview of a share that Discord shows before someone watches it.

use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{RgbaImage, codecs::jpeg::JpegEncoder};

/// The largest JPEG sent: Discord refuses a preview over 200 kB.
const MOST_BYTES: usize = 190_000;

/// The qualities tried, best first. Only a picture as busy as noise needs
/// more than the first.
const QUALITIES: [u8; 4] = [92, 75, 50, 25];

/// `picture` as a JPEG small enough for Discord, as a data URI.
pub(super) fn data_uri(picture: &RgbaImage) -> Result<String> {
    let mut jpeg = vec![];
    for quality in QUALITIES {
        jpeg.clear();
        JpegEncoder::new_with_quality(&mut jpeg, quality).encode_image(picture)?;
        if jpeg.len() <= MOST_BYTES {
            break;
        }
    }
    let mut url = String::from("data:image/jpeg;base64,");
    STANDARD.encode_string(jpeg, &mut url);
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_picture_still_fits_discords_limit() {
        // Noise, which a JPEG saves the least of.
        let mut state = 88_172_645_463_325_252_u64;
        let noise = RgbaImage::from_fn(512, 288, |_, _| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let [red, green, blue, ..] = state.to_le_bytes();
            image::Rgba([red, green, blue, 255])
        });
        let mut best = vec![];
        JpegEncoder::new_with_quality(&mut best, QUALITIES[0])
            .encode_image(&noise)
            .unwrap();
        assert!(best.len() > 200_000, "{} at the best quality", best.len());
        let url = data_uri(&noise).unwrap();
        let data = url.strip_prefix("data:image/jpeg;base64,").unwrap();
        assert!(STANDARD.decode(data).unwrap().len() <= MOST_BYTES);
    }
}
