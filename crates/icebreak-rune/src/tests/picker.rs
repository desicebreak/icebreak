//! Headless tests for the Expression Picker (Emoji, GIFs, and Stickers tabs).

use std::sync::Arc;

use icebreak_app_state::{GifView, ServerStickers};
use icebreak_model::{
    chat::{Gif, GifCategory, Sticker},
    network::Network,
};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn discord_room() -> Runtime<Window> {
    let mut rt = preview();
    let state = &mut rt.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("1".to_owned());
    state.busy = false;
    state.room_ready = true;
    state.discord_mut().online = true;
    if let Some(selected) = state.selected.clone()
        && let Some(room) = state.rooms.iter_mut().find(|r| r.id == selected)
    {
        let room = Arc::make_mut(room);
        room.id = "discord:100".to_owned();
        room.network = Network::Discord;
        room.read_only = false;
        room.locked = false;
        state.selected = Some("discord:100".to_owned());
    }
    rt.invalidate();
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

#[test]
fn emoji_picker_opens_inserts_emoji_and_closes_on_escape() {
    let mut rt = preview();
    assert!(rt.find("picker/modal").is_none());

    press(&mut rt, "composer/emoji-toggle");
    assert!(rt.find("picker/modal").is_some());
    assert!(rt.find("picker/emoji/search").is_some());

    press(&mut rt, "picker/emoji/search");
    rt.paste("fire");
    press(&mut rt, "picker/emoji/uni/fire");
    assert!(rt.find("picker/modal").is_none());
    assert_eq!(rt.state.composer.text, "🔥");

    press(&mut rt, "composer/emoji-toggle");
    assert!(rt.find("picker/modal").is_some());
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("picker/modal").is_none());
}

#[test]
fn gif_picker_tab_shows_home_categories_results_and_sends_gif() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    assert!(rt.find("picker/tab/gifs").is_some());

    press(&mut rt, "picker/tab/gifs");
    assert!(rt.state.client.state().gifs.open);
    assert!(rt.find("picker/gif/favorites").is_some());
    let (left, y) = rt.find("picker/gif/favorites").expect("favorites");
    let (right, second_y) = rt.find("picker/gif/trending").expect("trending");
    assert_eq!(y, second_y);
    assert_eq!(right - left, 238.0);

    {
        rt.state.client.app.state.favorite_gifs = Some(Vec::new());
        let gifs = &mut rt.state.client.app.state.gifs;
        gifs.categories = vec![GifCategory {
            name: "cats".to_owned(),
            src: "https://example.invalid/cat.png".to_owned(),
        }];
        gifs.results = vec![Gif {
            id: Some("gif1".to_owned()),
            url: "https://tenor.com/view/cat-1".to_owned(),
            src: "https://example.invalid/cat1.png".to_owned(),
            gif_src: "https://example.invalid/cat1.gif".to_owned(),
            width: 200,
            height: 150,
        }];
        gifs.view = GifView::Trending;
    }
    rt.invalidate();
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }

    assert!(rt.find("picker/gif/item/0").is_some());
    press(&mut rt, "picker/gif/star/0");
    assert!(
        rt.state
            .client
            .state()
            .is_favorite_gif("https://tenor.com/view/cat-1")
    );

    press(&mut rt, "picker/gif/back");
    assert_eq!(rt.state.client.state().gifs.view, GifView::Home);
    assert!(rt.find("picker/gif/cat/0").is_some());
}

#[test]
fn sticker_picker_tab_lists_server_stickers_and_favorites() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    assert!(rt.find("picker/tab/stickers").is_some());

    press(&mut rt, "picker/tab/stickers");
    assert!(rt.state.client.state().stickers.open);
    {
        let stickers = &mut rt.state.client.app.state.stickers;
        stickers.server_for = Some("g1".to_owned());
        stickers.servers = vec![ServerStickers {
            id: "g1".to_owned(),
            name: "Guild One".to_owned(),
            stickers: vec![Sticker {
                id: "s1".to_owned(),
                name: "Wave".to_owned(),
                format: 1,
                picture: "https://example.invalid/s1.png".to_owned(),
                usable: true,
                tags: "hello".to_owned(),
            }],
        }];
    }
    rt.invalidate();
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("picker/sticker/item/s1").is_some());

    press(&mut rt, "picker/sticker/star/s1");
    assert!(rt.state.client.state().stickers.is_favorite_sticker("s1"));

    press(&mut rt, "picker/sticker/item/s1");
    assert!(!rt.state.client.state().stickers.open);
    assert!(rt.find("picker/modal").is_none());
}
