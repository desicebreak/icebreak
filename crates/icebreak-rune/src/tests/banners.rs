//! The colour a banner without a picture is filled with.

use std::sync::Arc;

use icebreak_model::chat::{Picture, Pixels};
use icebreak_rune_kit::look::rgb;

use super::preview;

#[test]
fn a_banner_without_a_picture_takes_the_theme_the_accent_then_the_avatars_colour() {
    icebreak_rune_kit::pictures::install();
    let mut runtime = preview();
    // A red face on a white ground, which never wins.
    let pixels: Vec<u8> = (0..64 * 64)
        .flat_map(|at| match at % 64 {
            0..40 => [255, 255, 255, 255],
            _ => [203, 19, 35, 255],
        })
        .collect();
    runtime.state.client.app.state.pictures.insert(
        "face".into(),
        Arc::new(Picture {
            width: 64,
            height: 64,
            rgba: Pixels::new(64, 64, pixels),
            animation: None,
        }),
    );
    let w = &runtime.state;
    let (theme, accent, face) = (Some([0x112233, 0x445566]), Some(0x00ff00), Some("face"));
    assert_eq!(w.banner_ground(theme, accent, face), rgb(0x112233));
    assert_eq!(w.banner_ground(None, accent, face), rgb(0x00ff00));
    let own = w.banner_ground(None, None, face);
    assert_ne!(own, w.look.active, "the avatar's own colour");
    assert_ne!(own, rgb(0xffffff));
    assert_eq!(w.banner_ground(None, None, Some("not here")), w.look.active);
    assert_eq!(w.banner_ground(None, None, None), w.look.active);
}
