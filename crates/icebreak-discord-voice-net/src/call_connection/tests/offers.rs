use super::*;
use rtp::Codec::{Av1, H264, H265, Vp8, Vp9};

/// The video codecs offered: name, priority, encode and decode.
fn video(decodes: &[rtp::Codec]) -> Vec<(String, u64, bool, bool)> {
    let offer = codecs(decodes);
    offer
        .as_array()
        .unwrap()
        .iter()
        .filter(|codec| codec["type"] == "video")
        .map(|codec| {
            (
                codec["name"].as_str().unwrap().to_owned(),
                codec["priority"].as_u64().unwrap(),
                codec["encode"].as_bool().unwrap(),
                codec["decode"].as_bool().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_call_offers_to_decode_what_this_computer_decodes() {
    let offer = |name: &str, priority, encode, decode| (name.to_owned(), priority, encode, decode);
    // A GPU's codecs, most wanted first: H264 goes out as well as in.
    assert_eq!(
        video(&[Av1, H265, H264, Vp9]),
        [
            offer("AV1", 1000, false, true),
            offer("H265", 2000, false, true),
            offer("H264", 3000, true, true),
            offer("VP9", 4000, false, true),
        ]
    );
    // A GPU that doesn't decode H264 still sends the camera in it.
    assert_eq!(
        video(&[Av1]),
        [
            offer("AV1", 1000, false, true),
            offer("H264", 2000, true, false)
        ]
    );
    // Decoding nothing: H264 out only.
    assert_eq!(video(&[]), [offer("H264", 1000, true, false)]);
    // The CPU's, off Linux; on Linux VP8 follows the GPU's codecs.
    assert_eq!(
        video(&[H264, Vp9, Vp8]),
        [
            offer("H264", 1000, true, true),
            offer("VP9", 2000, false, true),
            offer("VP8", 3000, false, true)
        ]
    );
    assert_eq!(
        video(&[H264, Vp8]),
        [
            offer("H264", 1000, true, true),
            offer("VP8", 2000, false, true)
        ]
    );
    assert_eq!(codecs(&[])[0]["name"], "opus");
}
