//! Videos and posters in a phone's message column keep to it, at their own
//! shape.

use std::sync::Arc;

use icebreak_model::chat::{Attachment, Embed, Picture, Pixels, Placement, Video};

use super::{conversation, past_the_sides, rect, room, settle};
use crate::tests::mobile_nav::phone;
use crate::window::Window;
use rune::Runtime;

fn attached(name: &str, (width, height): (u32, u32), placement: Placement) -> Attachment {
    Attachment {
        name: name.into(),
        size: Some(42_000),
        image: false,
        dimensions: Some((width, height)),
        preview: None,
        preview_failed: false,
        placement,
        from_embed: placement != Placement::Message,
        spoiler: false,
        video: true,
        audio: false,
        gif: None,
        url: Some("https://cdn.example/clip.mp4".into()),
        description: None,
    }
}

/// The picture a site shows for its video: an image in the embed.
fn poster(width: u32, height: u32) -> Attachment {
    // Each test may run in its own process. Install before Pixels::new.
    icebreak_rune_kit::pictures::install();
    let rgba = vec![128; (width * height * 4) as usize];
    Attachment {
        image: true,
        video: false,
        preview: Some(Arc::new(Picture {
            width,
            height,
            rgba: Pixels::new(width, height, rgba),
            animation: None,
        })),
        ..attached("poster.jpg", (width, height), Placement::Embed(1))
    }
}

/// A wide video, a tall one, an embed's and a site's poster, on the newest
/// message.
fn videos(runtime: &mut Runtime<Window>) -> String {
    conversation(runtime);
    crate::tests::settled(runtime, "conversation");
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = Arc::make_mut(messages.last_mut().expect("a message"));
    message.attachments = vec![
        attached("wide.mp4", (1280, 720), Placement::Message),
        attached("tall.mp4", (720, 1280), Placement::Message),
        attached("embedded.mp4", (1920, 1080), Placement::Embed(0)),
        poster(480, 270),
    ];
    message.embeds = [false, true]
        .map(|video| Embed {
            title: "A video".into(),
            url: "https://example.org/watch".into(),
            video,
            ..Default::default()
        })
        .into();
    let item = message.item.clone();
    settle(runtime);
    item
}

/// What is wrong with `key`: missing, squeezed or out of shape.
fn misshapen(runtime: &Runtime<Window>, key: &str, shape: f32) -> Option<String> {
    let Some([x, _, width, height]) = rect(runtime, key) else {
        return Some(format!("no `{key}`"));
    };
    (width < 90.0 || (height / width - shape).abs() > 0.02)
        .then(|| format!("`{key}` is {width:.0}×{height:.0} from {x:.0}"))
}

#[test]
fn a_video_keeps_to_the_message_column_at_its_own_shape() {
    const WIDE: f32 = 9.0 / 16.0;
    let mut runtime = phone();
    let item = videos(&mut runtime);
    let mut wrong = past_the_sides(&runtime);
    for (key, shape) in [
        (format!("video/{item}/0"), WIDE),
        (format!("video/{item}/1"), 16.0 / 9.0),
        (format!("video/{item}/2"), WIDE),
        (format!("image/{item}/3"), WIDE),
    ] {
        wrong.extend(misshapen(&runtime, &key, shape));
    }

    // Playing keeps the same box for its picture.
    let selected = room(&runtime);
    for index in [0, 2] {
        runtime.state.client.app.state.video = Some(Video {
            room: selected.clone(),
            item: item.clone(),
            index,
            audio: false,
            frames: None,
            played_ms: Some(3_000),
            duration_ms: Some(12_000),
            size: Some((1280, 720)),
            loading: false,
            playing: true,
            ended: false,
            sound: true,
            muted: false,
            volume: 1.0,
            error: None,
        });
        settle(&mut runtime);
        wrong.extend(past_the_sides(&runtime));
        // The track is the bar's first line, the buttons under it.
        let track = rect(&runtime, &format!("media/seek/{item}/{index}/0"));
        let play = rect(&runtime, &format!("media/toggle/{item}/{index}"));
        if track.zip(play).is_none_or(|(a, b)| a[1] + a[3] > b[1]) {
            wrong.push(format!("the track {track:?} isn't above Play {play:?}"));
        }
        wrong.extend(misshapen(
            &runtime,
            &format!("video/picture/{item}/{index}"),
            WIDE,
        ));
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
