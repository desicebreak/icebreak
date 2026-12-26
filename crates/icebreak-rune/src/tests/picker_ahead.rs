//! The pickers' pictures are there before their tiles: what's a scroll away
//! is asked for ahead, however long the list.

use std::sync::Arc;

use icebreak_app_account::prelude::*;
use icebreak_app_state::{AskedPicture, GifView, ServerStickers};
use icebreak_model::chat::{FavoriteGif, Gif, GifCategory, Sticker};
use rune::Runtime;

use super::{
    commands::{in_discord_channel, server_emoji},
    picker::discord_room,
    press,
};
use crate::window::Window;

fn frames(rt: &mut Runtime<Window>, count: usize) {
    for _ in 0..count {
        rt.frame(1.0 / 60.0);
    }
}

/// Scrolls `list` down a screen at a time to its end: `asked` says whether
/// the picture of the tile whose key ends in a number was asked for, which
/// has to be so before its tile, whose key starts with `tile`, is on screen.
fn asked_before_shown(
    rt: &mut Runtime<Window>,
    list: &str,
    tile: &str,
    asked: impl Fn(&Window, usize) -> bool,
) -> usize {
    let mut last = 0;
    for _ in 0..200 {
        let (x, y) = rt.find(list).expect("the list");
        rt.wheel(x, y, -300.0);
        let before: Vec<bool> = (0..2000).map(|at| asked(&rt.state, at)).collect();
        rt.frame(1.0 / 60.0);
        let view = rt
            .elements()
            .iter()
            .find(|element| element.key.as_deref() == Some(list))
            .expect("the list")
            .rect;
        let shown: Vec<usize> = rt
            .elements()
            .iter()
            .filter(|element| {
                element.rect[1] < view[1] + view[3] && element.rect[1] + element.rect[3] > view[1]
            })
            .filter_map(|element| element.key.as_deref()?.strip_prefix(tile)?.parse().ok())
            .collect();
        for at in &shown {
            assert!(before[*at], "{tile}{at} was asked for before it showed");
        }
        let furthest = shown.into_iter().max().unwrap_or(last);
        frames(rt, 3);
        if furthest == last && last > 0 {
            break;
        }
        last = furthest;
    }
    last
}

#[test]
fn emoji_are_asked_for_before_they_scroll_into_view() {
    let (mut rt, _) = in_discord_channel();
    server_emoji(&mut rt, 0..900);
    press(&mut rt, "composer/emoji-toggle");
    frames(&mut rt, 3);
    let last = asked_before_shown(&mut rt, "picker/scroll", "picker/emoji/custom/", |w, at| {
        w.client
            .app
            .requested_pictures
            .iter()
            .any(|url| url.contains(&format!("/emojis/{at}.")))
    });
    assert_eq!(last, 899);
}

#[test]
fn stickers_are_asked_for_before_they_scroll_into_view() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/stickers");
    let url = |id: usize| format!("https://cdn.discordapp.com/stickers/{id}.png?size=96");
    let stickers = &mut rt.state.client.app.state.stickers;
    stickers.server_for = Some("g1".to_owned());
    stickers.servers = vec![ServerStickers {
        id: "g1".to_owned(),
        name: "Guild One".to_owned(),
        stickers: (0..300)
            .map(|id| Sticker {
                id: id.to_string(),
                name: format!("Wave {id}"),
                format: 1,
                picture: url(id),
                usable: true,
                ..Default::default()
            })
            .collect(),
    }];
    rt.invalidate();
    frames(&mut rt, 3);
    let last = asked_before_shown(&mut rt, "picker/scroll", "picker/sticker/item/", |w, at| {
        w.client.app.picture_requested(&url(at))
    });
    assert_eq!(last, 299);
}

#[test]
fn favourite_gifs_are_asked_for_before_they_scroll_into_view() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/gifs");
    let src = |id: usize| format!("https://example.invalid/{id}.webp");
    rt.state.client.app.state.favorite_gifs = Some(
        (0..500)
            .map(|id| FavoriteGif {
                order: 1000 - id as u32,
                ..FavoriteGif::of(
                    &Gif {
                        url: format!("https://klipy.com/gifs/{id}"),
                        src: src(id),
                        ..Default::default()
                    },
                    &[],
                )
            })
            .collect(),
    );
    rt.state.client.app.state.gifs.view = GifView::Favorites;
    rt.invalidate();
    frames(&mut rt, 3);
    let mounted = rt
        .elements()
        .iter()
        .filter(|element| {
            element
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("picker/gif/item/"))
        })
        .count();
    assert!((9..150).contains(&mounted), "{mounted} of 500 are mounted");
    let last = asked_before_shown(&mut rt, "picker/gif/scroll", "picker/gif/item/", |w, at| {
        w.client.state().gifs.pictures.contains_key(&src(at))
    });
    assert_eq!(last, 499);
}

#[test]
fn only_the_gifs_on_screen_are_drawn_moving() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/gifs");
    let src = |id: usize| format!("https://example.invalid/{id}.webp");
    let gifs = &mut rt.state.client.app.state.gifs;
    gifs.view = GifView::Trending;
    gifs.results_for = Some(None);
    gifs.results = (0..60)
        .map(|id| Gif {
            url: format!("https://klipy.com/gifs/{id}"),
            src: src(id),
            ..Default::default()
        })
        .collect();
    for id in 0..60 {
        let picture = Arc::new(super::animate_kinds::two_frames());
        gifs.pictures
            .insert(src(id), AskedPicture::held(picture, (206, 141)));
    }
    rt.invalidate();
    frames(&mut rt, 4);
    let rows = rt.state.picker.rows.clone();
    assert!(!rows.is_empty() && rows.len() < 6, "{rows:?} on screen");
    let moving = icebreak_rune_kit::pictures::moving();
    assert!(
        (1..=rows.len() * 3).contains(&moving),
        "{moving} move of {rows:?}"
    );
}

#[test]
fn resting_on_a_terms_card_searches_for_it() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/gifs");
    rt.state.client.app.state.gifs.categories = vec![GifCategory {
        name: "cats".to_owned(),
        src: "https://example.invalid/cat.png".to_owned(),
    }];
    rt.invalidate();
    frames(&mut rt, 3);
    let (x, y) = rt.find("picker/gif/cat/0").expect("the term's card");
    rt.pointer_move(x, y);
    frames(&mut rt, 2);
    assert!(rt.state.client.state().gifs.results_for.is_none());
    frames(&mut rt, 12);
    let gifs = &rt.state.client.state().gifs;
    assert_eq!(gifs.searched(), Some("cats"));
    assert_eq!(gifs.view, GifView::Home);
}
