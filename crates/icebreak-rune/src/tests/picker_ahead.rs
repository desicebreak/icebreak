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
use crate::{desktop::WindowDesktop, window::Window};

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

/// The picker at 500 favourites of these sizes.
fn favourites(sizes: &[(u32, u32)]) -> Runtime<Window> {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/gifs");
    rt.state.client.app.state.favorite_gifs = Some(
        (0..500)
            .map(|id| FavoriteGif {
                order: 1000 - id as u32,
                ..FavoriteGif::of(
                    &Gif {
                        url: format!("https://klipy.com/gifs/{id}"),
                        src: format!("https://example.invalid/{id}.webp"),
                        width: sizes[id % sizes.len()].0,
                        height: sizes[id % sizes.len()].1,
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
    rt
}

#[test]
fn the_gifs_on_screen_load_before_any_other() {
    let mut rt = favourites(&[(200, 400), (400, 200), (300, 300)]);
    for delta in [-5000.0, -130.0, -700.0, 400.0] {
        let (x, y) = rt.find("picker/gif/scroll").expect("the list");
        rt.wheel(x, y, delta);
        frames(&mut rt, 60);
        let rect =
            |element: &rune::ElementInfo| (element.rect[1], element.rect[1] + element.rect[3]);
        let elements = rt.elements();
        let list =
            |element: &&rune::ElementInfo| element.key.as_deref() == Some("picker/gif/scroll");
        let (top, bottom) = rect(elements.iter().find(list).expect("the list"));
        let within = |edge: f32| -> Vec<String> {
            elements
                .iter()
                .filter(|element| rect(element).0 < bottom + edge && rect(element).1 > top - edge)
                .filter_map(|element| element.key.as_deref()?.strip_prefix("picker/gif/item/"))
                .map(|id| format!("https://example.invalid/{id}.webp"))
                .collect()
        };
        // The list tells what's in view by bands of 100 px.
        let (shown, nearly) = (within(0.0), within(100.0));
        let pictures = &rt.state.client.state().gifs.pictures;
        let urgency =
            |asked: &AskedPicture| asked.urgency.load(std::sync::atomic::Ordering::Relaxed);
        let least = shown.iter().map(|src| urgency(&pictures[src])).min();
        let others = pictures.iter().filter(|(src, _)| !nearly.contains(src));
        let most = others.map(|(_, asked)| urgency(asked)).max();
        assert!(shown.len() > 3 && least > most, "{least:?} after {most:?}");
    }
}

#[test]
fn favourite_gifs_are_asked_for_before_they_scroll_into_view() {
    let mut rt = favourites(&[(0, 0)]);
    let src = |id: usize| format!("https://example.invalid/{id}.webp");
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
    assert!((4..60).contains(&mounted), "{mounted} of 500 are mounted");
    let last = asked_before_shown(&mut rt, "picker/gif/scroll", "picker/gif/item/", |w, at| {
        w.client.state().gifs.pictures.contains_key(&src(at))
    });
    assert_eq!(last, 499);
}

#[test]
fn only_the_gifs_on_screen_are_drawn_moving() {
    let mut rt = discord_room();
    rt.update(|w, tx| w.on_focus(true, tx));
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
            .insert(src(id), AskedPicture::held(picture, (240, 480)));
    }
    rt.invalidate();
    frames(&mut rt, 4);
    let bands = rt.state.picker.rows.clone();
    assert!(!bands.is_empty() && bands.len() < 8, "{bands:?} on screen");
    // Two columns of squares, 230 px wide.
    let moving = icebreak_rune_kit::pictures::moving();
    assert!((2..=8).contains(&moving), "{moving} move of {bands:?}");
}

#[test]
fn a_gif_fills_a_tile_of_its_own_shape() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/gifs");
    let gifs = &mut rt.state.client.app.state.gifs;
    gifs.view = GifView::Trending;
    gifs.results_for = Some(None);
    let sizes = [(400, 200), (200, 400), (498, 498), (320, 240), (100, 100)];
    gifs.results = (0..30)
        .map(|id| Gif {
            url: format!("https://klipy.com/gifs/{id}"),
            src: format!("https://example.invalid/{id}.webp"),
            width: sizes[id % sizes.len()].0,
            height: sizes[id % sizes.len()].1,
            ..Default::default()
        })
        .collect();
    rt.invalidate();
    frames(&mut rt, 4);
    let tile = |rt: &Runtime<Window>, at: usize| {
        let key = format!("picker/gif/item/{at}");
        let elements = rt.elements();
        let found = elements.iter().find(|e| e.key.as_deref() == Some(&key));
        found.expect("the tile").rect
    };
    let [x, y, width, height] = tile(&rt, 0);
    assert_eq!((width, height), (230.0, 115.0));
    assert_eq!(tile(&rt, 1), [x + 242.0, y, 230.0, 460.0]);
    assert_eq!(tile(&rt, 2), [x, y + 127.0, 230.0, 230.0]);
    let asked = |rt: &Runtime<Window>, at: usize| {
        let src = format!("https://example.invalid/{at}.webp");
        rt.state.client.state().gifs.pictures[&src].size
    };
    assert_eq!(asked(&rt, 1), (230, 460));
    // The tall one takes a click far under the band it starts in.
    rt.wheel(x + 20.0, y + 20.0, -300.0);
    frames(&mut rt, 30);
    let [x, y, width, height] = tile(&rt, 1);
    let view = rt.find("picker/gif/scroll").expect("the list").1;
    assert!(y + height > view - 150.0, "part of it is still on screen");
    let at = (x + width / 2.0, y + height - 10.0);
    rt.pointer_move(at.0, at.1);
    rt.pointer_down(at.0, at.1);
    rt.pointer_up(at.0, at.1);
    frames(&mut rt, 2);
    assert!(!rt.state.picker.open, "it was sent");
}

#[test]
fn the_terms_are_back_at_their_top() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/gifs");
    let gifs = &mut rt.state.client.app.state.gifs;
    gifs.view = GifView::Trending;
    gifs.results_for = Some(None);
    gifs.results = (0..60)
        .map(|id| Gif {
            url: format!("https://klipy.com/gifs/{id}"),
            src: format!("https://example.invalid/{id}.webp"),
            ..Default::default()
        })
        .collect();
    gifs.categories = (0..30)
        .map(|id| GifCategory {
            name: format!("term {id}"),
            src: format!("https://example.invalid/term{id}.png"),
        })
        .collect();
    rt.invalidate();
    frames(&mut rt, 3);
    let (x, y) = rt.find("picker/gif/scroll").expect("the list");
    rt.wheel(x, y, -900.0);
    frames(&mut rt, 30);
    press(&mut rt, "picker/gif/back");
    frames(&mut rt, 3);
    let (_, top) = rt.find("picker/gif/favorites").expect("the first card");
    assert!((top - y).abs() < 200.0, "{top} beside {y}");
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
