//! Settings' "Play animations" says when pictures move, and "Animate GIFs,
//! stickers, emoji and other images" each hold one kind of picture on its
//! first frame.

use std::sync::Arc;

use icebreak_media::decoders::decode_picture;
use icebreak_model::chat::Picture;
use rune::SurfaceFit;

use super::{preview, settled};
use crate::desktop::WindowDesktop;
use icebreak_rune_kit::pictures::{self, Kind};

/// A 2 × 2 GIF of two frames, 100 ms each.
pub(super) fn two_frames() -> Picture {
    pictures::install();
    let mut gif = b"GIF89a\x02\x00\x02\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff".to_vec();
    for _ in 0..2 {
        gif.extend(b"\x21\xf9\x04\x00\x0a\x00\x00\x00");
        gif.extend(b"\x2c\x00\x00\x00\x00\x02\x00\x02\x00\x00");
        gif.extend(b"\x02\x03\x04\x80\x02\x00");
    }
    gif.push(0x3b);
    decode_picture(&gif, 2, 2).expect("a GIF")
}

#[test]
fn each_kind_plays_only_while_its_setting_is_on() {
    let mut runtime = preview();
    let picture = two_frames();
    assert!(
        picture
            .animation
            .as_ref()
            .is_some_and(|a| a.delays.len() > 1)
    );

    for kind in [Kind::Gif, Kind::Sticker, Kind::Emoji, Kind::Other] {
        // Everything plays until a kind is turned off.
        pictures::set_playing(&runtime.state.prefs);
        assert!(pictures::plays(kind));

        runtime.state.prefs.put(kind.pref(), &false);
        pictures::set_playing(&runtime.state.prefs);
        for other in [Kind::Gif, Kind::Sticker, Kind::Emoji, Kind::Other] {
            assert_eq!(
                pictures::plays(other),
                other != kind,
                "{other:?} with {kind:?} off"
            );
        }
        runtime.state.prefs.put(kind.pref(), &true);
    }
}

#[test]
fn a_kind_turned_off_is_not_tracked_for_its_frames() {
    let mut runtime = preview();
    runtime.update(|w, tx| w.on_focus(true, tx));
    let picture = two_frames();

    runtime.state.prefs.put("animate_stickers", &false);
    pictures::set_playing(&runtime.state.prefs);
    assert!(pictures::image_kind(&picture, SurfaceFit::Fit, Kind::Sticker).is_some());
    assert!(
        !pictures::has_active(),
        "a held sticker has no decoder running"
    );

    assert!(pictures::image_kind(&picture, SurfaceFit::Fit, Kind::Gif).is_some());
    assert!(pictures::has_active(), "a GIF still plays");
}

/// What "Play animations" and the window's focus make move of one GIF in the
/// conversation: how many pictures after a moment.
#[test]
fn a_gif_moves_when_play_animations_says() {
    let mut runtime = preview();
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = Arc::make_mut(messages.last_mut().expect("a message"));
    message.attachments = vec![icebreak_model::chat::Attachment {
        name: "cat.gif".into(),
        image: true,
        preview: Some(Arc::new(two_frames())),
        size: None,
        dimensions: None,
        preview_failed: false,
        placement: Default::default(),
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        url: None,
        description: None,
    }];
    let image = format!("image/{}/0", message.item);
    runtime.invalidate();
    let on = settled(&mut runtime, &image);
    let mut moving = |choice: &str, focused: bool, pointer: (f32, f32)| {
        runtime.state.prefs.put("animate", &choice);
        runtime.update(|w, tx| w.on_focus(focused, tx));
        runtime.pointer_move(pointer.0, pointer.1);
        for _ in 0..30 {
            runtime.frame(1.0 / 60.0);
        }
        pictures::moving()
    };
    let away = (1.0, 1.0);
    assert_eq!(moving("focused", true, away), 1);
    assert_eq!(moving("focused", false, away), 0, "behind another window");
    assert_eq!(moving("always", false, away), 1);
    assert_eq!(moving("never", true, on), 0);
    assert_eq!(moving("hover", true, away), 0);
    assert_eq!(moving("hover", true, on), 1, "under the pointer");
    assert_eq!(moving("hover", true, away), 0, "and no longer");
    assert_eq!(moving("always", true, away), 1);
}
