//! Tests of the chat module.

use super::*;
use crate::voice;

/// An animated GIF of `count` frames of one colour each, 50 ms apiece.
fn gif(side: u32, count: u8) -> Vec<u8> {
    gif_sized(side, side, count)
}

fn gif_sized(width: u32, height: u32, count: u8) -> Vec<u8> {
    let mut data = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut data);
        for index in 0..count {
            let shade = image::Rgba([index.wrapping_mul(20), 0, 0, 255]);
            let frame = image::Frame::from_parts(
                image::RgbaImage::from_pixel(width, height, shade),
                0,
                0,
                image::Delay::from_numer_denom_ms(50, 1),
            );
            encoder.encode_frame(frame).unwrap();
        }
    }
    data
}

#[test]
fn room_changes_reach_every_network_and_the_rest_their_own() {
    let (matrix, discord) = ("!room:test".to_owned(), "discord:10:21".to_owned());
    let send = |room: &String| Command::Send {
        room: room.clone(),
        body: "hi".into(),
        reply: None,
        options: Default::default(),
        files: vec![],
    };
    let forward = |room: &String, target: &String| Command::Forward {
        request: 1,
        room: room.clone(),
        item: "1".into(),
        target: target.clone(),
        note: None,
        silent: false,
    };
    for (command, route) in [
        (Command::Open(matrix.clone()), Route::Every),
        (Command::Open(discord.clone()), Route::Every),
        (Command::CloseRoom, Route::Every),
        (send(&matrix), Route::Matrix),
        (send(&discord), Route::Discord),
        (Command::Earlier(discord.clone()), Route::Discord),
        (Command::Later(matrix.clone()), Route::Matrix),
        (
            Command::Around {
                room: discord.clone(),
                item: "d:1".into(),
            },
            Route::Discord,
        ),
        (Command::Present(matrix.clone()), Route::Matrix),
        (
            Command::VisibleMessages {
                room: matrix.clone(),
                items: vec![],
                at_end: false,
            },
            Route::Matrix,
        ),
        (
            Command::VisibleMessages {
                room: discord.clone(),
                items: vec![],
                at_end: false,
            },
            Route::Discord,
        ),
        (forward(&matrix, &matrix), Route::Matrix),
        (forward(&matrix, &discord), Route::Discord),
        (forward(&discord, &matrix), Route::Discord),
        (
            Command::MarkRead {
                room: discord.clone(),
                sync: true,
            },
            Route::Discord,
        ),
        (
            Command::MarkRead {
                room: matrix.clone(),
                sync: true,
            },
            Route::Matrix,
        ),
        (Command::Voice(voice::Command::Leave), Route::Voice),
        (Command::Logout, Route::Matrix),
    ] {
        assert_eq!(command.route(), route);
    }
}

#[test]
fn decodes_animations_a_frame_at_a_time() {
    let picture = decode_picture(&gif(8, 3), 360, 270).unwrap();
    assert_eq!(picture.animation.as_ref().unwrap().delays, [50; 3]);
    let frames: Vec<_> = picture.frames().collect();
    assert_eq!(frames.len(), 3);
    assert_eq!(*picture.rgba, frames[0]);
    assert_eq!(frames[2][0], 40);
    // Shrunk to fit, keeping their shape; again from the start.
    let wide = decode_picture(&gif_sized(600, 300, 30), 360, 270).unwrap();
    assert_eq!((wide.width, wide.height), (360, 180));
    assert_eq!(wide.animation.as_ref().unwrap().delays.len(), 30);
    assert!(wide.frames().all(|frame| frame.len() == 360 * 180 * 4));
    assert_eq!(wide.frames().count(), 30);
    // A still picture has no frames.
    let still = decode_picture(&gif(8, 1), 360, 270).unwrap();
    assert!(still.animation.is_none() && still.frames().next().is_none());
}

#[test]
fn reads_frame_timings_as_the_decoders_give_them() {
    let decoded = |data: &[u8], format: AnimationFormat| -> Vec<u32> {
        let (_, frames) = image_frames(std::io::Cursor::new(data), format).unwrap();
        frames
            .map(|frame| {
                let (numerator, denominator) = frame.unwrap().delay().numer_denom_ms();
                let delay = numerator / denominator;
                if delay < 20 { 100 } else { delay }
            })
            .collect()
    };
    // A GIF's, some too short to be meant.
    let mut gif = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
        for (index, delay) in [0u32, 30, 70, 10, 1000].into_iter().enumerate() {
            let shade = image::Rgba([index as u8 * 40, 0, 0, 255]);
            encoder
                .encode_frame(image::Frame::from_parts(
                    image::RgbaImage::from_pixel(8, 6, shade),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(delay, 1),
                ))
                .unwrap();
        }
    }
    let delays = frame_delays(&gif, AnimationFormat::Gif).unwrap();
    assert_eq!(delays, [100, 30, 70, 100, 1000]);
    assert_eq!(delays, decoded(&gif, AnimationFormat::Gif));
    // An animated PNG's, as fractions of a second.
    let mut apng = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut apng, 4, 4);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_animated(3, 0).unwrap();
        let mut writer = encoder.write_header().unwrap();
        for (numerator, denominator) in [(1, 3), (7, 0), (1, 100)] {
            writer.set_frame_delay(numerator, denominator).unwrap();
            writer.write_image_data(&[90; 4 * 4 * 4]).unwrap();
        }
        writer.finish().unwrap();
    }
    let delays = frame_delays(&apng, AnimationFormat::Png).unwrap();
    assert_eq!(delays, [333, 70, 100]);
    assert_eq!(delays, decoded(&apng, AnimationFormat::Png));
    // A WebP's, from the fake's GIFs.
    let webp = include_bytes!("../../../../testing/fixtures/gifs/wave.webp");
    let delays = frame_delays(webp, AnimationFormat::WebP).unwrap();
    assert_eq!(delays.len(), 8);
    assert_eq!(delays, decoded(webp, AnimationFormat::WebP));
    // Something else has none.
    assert!(frame_delays(b"RIFF", AnimationFormat::WebP).is_none());
    assert!(frame_delays(&gif, AnimationFormat::Png).is_none());
    assert!(
        frame_delays(b"GIF89a", AnimationFormat::Gif)
            .unwrap()
            .is_empty()
    );
}

#[test]
#[cfg(feature = "discord")]
fn animations_read_their_frames_from_the_kept_file() {
    use icebreak_discord::cache::KeptPicture;
    let data = gif(8, 3);
    let mut picture = decode_picture(&data, 360, 270).unwrap();
    let frames: Vec<_> = picture.frames().collect();
    let directory = tempfile::tempdir().unwrap();
    // Another file isn't the one it came from.
    let other = directory.path().join("other.gif");
    std::fs::write(&other, gif(8, 4)).unwrap();
    picture.read_from(KeptPicture::Plain(other));
    let memory = |picture: &Picture| {
        matches!(
            picture.animation.as_ref().unwrap().file,
            AnimationFile::Memory(_)
        )
    };
    assert!(memory(&picture));
    let kept = directory.path().join("kept.gif");
    std::fs::write(&kept, &data).unwrap();
    picture.read_from(KeptPicture::Plain(kept.clone()));
    assert!(!memory(&picture));
    assert_eq!(picture.frames().collect::<Vec<_>>(), frames);
    // Gone, it has no frames, and its first stays.
    std::fs::remove_file(&kept).unwrap();
    assert!(picture.frames().next().is_none());
}

#[test]
fn sends_custom_emoji_in_discords_form() {
    let emoji = |name: &str, id: &str, animated| CustomEmoji {
        usable: true,
        text: format!(":{name}:"),
        id: id.into(),
        animated,
        picture: String::new(),
    };
    let usable = [
        emoji("pog", "5", false),
        emoji("party", "6", true),
        emoji("pog", "7", false),
    ];
    assert_eq!(
        wire_emoji(
            "gg :pog: :party::pog: `:pog:` <:pog:5> :nope: 10:30:45",
            &usable
        ),
        "gg <:pog:5> <a:party:6><:pog:5> `:pog:` <:pog:5> :nope: 10:30:45"
    );
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut data = Vec::new();
    image::RgbaImage::new(width, height)
        .write_to(
            &mut std::io::Cursor::new(&mut data),
            image::ImageFormat::Png,
        )
        .unwrap();
    data
}

#[cfg(feature = "discord")]
#[test]
fn a_fitted_icon_can_restore_the_exact_original_once() {
    let mut data = Vec::new();
    image::RgbaImage::from_fn(128, 128, |x, y| image::Rgba([x as u8, y as u8, 201, 188]))
        .write_to(
            &mut std::io::Cursor::new(&mut data),
            image::ImageFormat::Png,
        )
        .unwrap();
    let icon = decode_icon(data.clone()).unwrap();
    let first = icon.rgba.take_for_fit().unwrap();
    assert!(icon.rgba.take_for_fit().is_none());
    assert_eq!(first, icon.rgba);
    assert_eq!(first.straight_rgba(), icon.rgba.straight_rgba());
    let original = decode_icon(data).unwrap();
    assert_eq!(original.rgba, first);
    assert!(original.rgba.take_for_fit().is_none());
    for size in [64, 256] {
        let other = decode_icon(png(size, size)).unwrap();
        assert!(other.rgba.take_for_fit().is_none());
    }
}

#[test]
fn notification_text_keeps_lines_and_cuts_long_messages() {
    assert_eq!(
        notification_text("**Bold** start\n\n- one\n- `two`"),
        "Bold start\none\ntwo"
    );
    let long = "word ".repeat(100);
    let text = notification_text(&long);
    assert!(text.ends_with('…') && text.chars().count() <= 301);
}

#[cfg(feature = "discord")]
#[test]
fn a_streamed_still_matches_a_download_and_leaves_animations_to_the_player() {
    use image::ImageFormat::{Jpeg, Png, WebP};
    use std::io::Cursor;
    let pixels = image::RgbImage::from_fn(256, 183, |x, y| {
        image::Rgb([x as u8, y as u8, (x ^ y) as u8])
    });
    for format in [Png, Jpeg, WebP] {
        let mut data = Cursor::new(Vec::new());
        pixels.write_to(&mut data, format).unwrap();
        let data = data.into_inner();
        let read = read_still(Cursor::new(&data), 150, 100).unwrap();
        assert_eq!(read, decode_picture(&data, 150, 100).unwrap());
    }
    assert!(read_still(Cursor::new(gif(4, 3)), 10, 10).is_none());
    assert!(read_still(Cursor::new(png(8193, 1)), 10, 10).is_none());
    assert!(read_still(Cursor::new(b"not an image"), 10, 10).is_none());
}

#[test]
fn pictures_shrink_to_fit_but_never_grow() {
    let small = decode_view(&png(800, 500)).unwrap();
    assert_eq!((small.width, small.height), (800, 500));
    let large = decode_view(&png(3840, 1200)).unwrap();
    assert_eq!((large.width, large.height), (1920, 600));
    let preview = decode_preview(&png(800, 500)).unwrap();
    // Discord's previews go up to 550 by 400.
    assert_eq!((preview.width, preview.height), (550, 344));
}

#[test]
fn an_svg_is_drawn_to_fit_keeping_its_shape() {
    let svg = br##"<svg viewBox="0 0 156 100" xmlns="http://www.w3.org/2000/svg" width="156" height="100">
            <rect width="156" height="100" fill="#ff0000"/></svg>"##;
    let picture = decode_svg(svg, 128, 128).unwrap();
    assert_eq!((picture.width, picture.height), (128, 82));
    assert_eq!(&picture.rgba[..4], &[255, 0, 0, 255]);
    assert!(decode_svg(b"<svg", 128, 128).is_none());
    assert!(
        decode_picture(svg, 128, 128).is_none(),
        "only when asked for"
    );
}

#[test]
fn reply_snippets_are_the_first_line_without_markdown() {
    assert_eq!(
        plain_snippet(
            "Welcome to **Icebreak**, with `code` and a [link](https://matrix.org)\nsecond line"
        ),
        "Welcome to Icebreak, with code and a link"
    );
    assert_eq!(plain_snippet("plain"), "plain");
    assert_eq!(plain_snippet(""), "");
}
