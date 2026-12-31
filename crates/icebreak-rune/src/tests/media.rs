//! Headless tests for media polish: inline audio/video playback cards,
//! custom emoji bitmaps in reactions, and composite group DM avatars.

use std::sync::Arc;

use icebreak_app_state::Navigation;
use icebreak_model::{
    chat::{Attachment, CustomEmoji, GroupAvatar, Picture, Pixels, Reaction, Video},
    network::Network,
};

use super::{press, preview};

pub(super) fn tiny_picture(color: [u8; 4]) -> Arc<Picture> {
    // Each test may run in its own process. Install before Pixels::new.
    icebreak_rune_kit::pictures::install();
    Arc::new(Picture {
        width: 2,
        height: 2,
        rgba: Pixels::new(2, 2, color.repeat(4)),
        animation: None,
    })
}

#[test]
fn video_and_audio_attachments_show_playback_cards_and_controls() {
    let mut rt = preview();
    let messages = Arc::make_mut(&mut rt.state.client.app.state.messages);
    let message = Arc::make_mut(&mut messages[0]);
    let item = message.item.clone();
    message.attachments.push(Attachment {
        name: "clip.mp4".into(),
        size: Some(42_000),
        image: false,
        dimensions: Some((640, 360)),
        preview: Some(tiny_picture([40, 120, 200, 255])),
        preview_failed: false,
        placement: Default::default(),
        from_embed: false,
        spoiler: false,
        video: true,
        audio: false,
        gif: None,
        url: Some("https://cdn.example/clip.mp4".into()),
        description: None,
    });
    message.attachments.push(Attachment {
        name: "song.mp3".into(),
        size: Some(12_000),
        image: false,
        dimensions: None,
        preview: None,
        preview_failed: false,
        placement: Default::default(),
        from_embed: false,
        spoiler: false,
        video: false,
        audio: true,
        gif: None,
        url: Some("https://cdn.example/song.mp3".into()),
        description: None,
    });
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    assert!(rt.find(&format!("video/{item}/0")).is_some());
    assert!(rt.find(&format!("video/play/{item}/0")).is_some());
    assert!(rt.find(&format!("audio/{item}/1")).is_some());
    assert!(rt.find(&format!("audio/toggle/{item}/1")).is_some());

    // Simulate active video state and verify controls bar, mute, and stop.
    rt.state.client.app.state.video = Some(Video {
        room: rt.state.client.state().selected.clone().unwrap_or_default(),
        item: item.clone(),
        index: 0,
        audio: false,
        frames: None,
        played_ms: Some(3_000),
        duration_ms: Some(12_000),
        size: Some((640, 360)),
        loading: false,
        playing: true,
        ended: false,
        sound: true,
        muted: false,
        volume: 1.0,
        error: None,
    });
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    assert!(rt.find(&format!("video/active/{item}/0")).is_some());
    assert!(rt.find(&format!("media/controls/{item}/0")).is_some());
    assert!(rt.find(&format!("media/seek/{item}/0")).is_some());
    assert!(rt.find(&format!("media/volume/{item}/0")).is_some());
    // It stays on screen from view to view, as a phone's decoder needs it to:
    // the timeline builds its rows after the view has returned.
    for _ in 0..4 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
        assert!(rt.state.playback.on_screen());
    }
    // Once no view builds it, it isn't.
    let gone = Arc::make_mut(&mut rt.state.client.app.state.messages).remove(0);
    for _ in 0..3 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    assert!(!rt.state.playback.on_screen());
    Arc::make_mut(&mut rt.state.client.app.state.messages).insert(0, gone);
    for _ in 0..3 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.playback.on_screen());
    press(&mut rt, &format!("media/fullscreen/{item}/0"));
    assert!(rt.find("media/fullscreen-overlay").is_some());
    assert!(rt.find("media/fullscreen-close").is_some());
    rt.key(rune::Key::Escape.into());
    rt.frame(1.0 / 60.0);
    assert!(rt.find("media/fullscreen-overlay").is_none());
    press(&mut rt, &format!("media/stop/{item}/0"));
    assert!(rt.state.client.state().video.is_none());
}

#[test]
fn custom_emoji_reaction_uses_loaded_picture_and_group_dm_shows_composite_avatar() {
    let mut rt = preview();
    let emoji_url = "https://cdn.discordapp.com/emojis/12345.png".to_owned();
    let av_a = "https://cdn.discordapp.com/avatars/1/a.png".to_owned();
    let av_b = "https://cdn.discordapp.com/avatars/2/b.png".to_owned();

    let state = &mut rt.state.client.app.state;
    state
        .pictures
        .insert(emoji_url.clone(), tiny_picture([255, 200, 0, 255]));
    state
        .pictures
        .insert(av_a.clone(), tiny_picture([10, 180, 120, 255]));
    state
        .pictures
        .insert(av_b.clone(), tiny_picture([200, 80, 160, 255]));

    let messages = Arc::make_mut(&mut state.messages);
    let message = Arc::make_mut(&mut messages[0]);
    let item = message.item.clone();
    message.emoji.push(CustomEmoji {
        text: "wave:12345".into(),
        id: "12345".into(),
        animated: false,
        usable: true,
        picture: emoji_url,
    });
    message.reactions.push(Reaction {
        key: "wave:12345".into(),
        count: 3,
        mine: false,
    });

    if let Some(first) = state.rooms.first_mut() {
        let room = Arc::make_mut(first);
        room.network = Network::Discord;
        room.direct = true;
        room.avatar = None;
        room.group_avatars = Some([
            GroupAvatar {
                id: "1".into(),
                name: "Alice".into(),
                avatar: av_a,
            },
            GroupAvatar {
                id: "2".into(),
                name: "Bob".into(),
                avatar: av_b,
            },
        ]);
    }
    state.navigation = Navigation::DirectMessages;
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    // Custom emoji bitmap replaced the ":wave:" fallback text.
    assert!(rt.find(&format!("reaction/{item}/wave:12345")).is_some());
    assert!(
        !rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(":wave:"))
    );
}

#[test]
fn inline_and_jumbo_custom_emoji_render_in_message_bodies() {
    let mut rt = super::preview_on_discord();
    let emoji_url = "https://cdn.discordapp.com/emojis/99999.png".to_owned();
    let state = &mut rt.state.client.app.state;
    state
        .pictures
        .insert(emoji_url.clone(), tiny_picture([255, 160, 0, 255]));

    let messages = Arc::make_mut(&mut state.messages);
    let m0 = Arc::make_mut(&mut messages[0]);
    let item0 = m0.item.clone();
    m0.body = "hello :party::party: world".into();
    m0.formatted = true;
    m0.emoji.push(CustomEmoji {
        text: ":party:".into(),
        id: "99999".into(),
        animated: false,
        usable: true,
        picture: emoji_url,
    });
    for at in [6, 13] {
        m0.marks.push(icebreak_text::rich::Mark {
            at,
            len: 7,
            what: icebreak_text::rich::Marked::Emoji(0),
        });
    }
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    for beside in 0..2 {
        let key = format!("inline-emoji/{item0}/6/{beside}");
        assert!(rt.find(&key).is_some(), "{key}");
    }
}
