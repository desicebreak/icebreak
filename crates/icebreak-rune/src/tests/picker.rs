//! Headless tests for the Expression Picker (Emoji, GIFs, and Stickers tabs).

use std::sync::Arc;

use icebreak_app_state::{GifView, ServerStickers};
use icebreak_model::{
    chat::{Gif, GifCategory, Sticker},
    network::Network,
};
use icebreak_protocol::chat::{Event, ExpressionEvent};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::commands::in_discord_channel;
use super::{press, preview};
use crate::window::Window;
use icebreak_rune_composer::picker::WindowPicker;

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

    rt.paste("fire");
    rt.frame(1. / 60.);
    assert_eq!(rt.state.picker.emoji_query.text, "fire");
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
fn gif_picker_browses_categories_and_shift_inserts_a_favorite() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    assert!(rt.find("picker/tab/gifs").is_some());

    press(&mut rt, "picker/tab/gifs");
    assert!(rt.state.client.state().gifs.open);
    assert!(rt.find("picker/gif/favorites").is_some());
    let (left, y) = rt.find("picker/gif/favorites").expect("favorites");
    let (right, second_y) = rt.find("picker/gif/trending").expect("trending");
    assert_eq!(y, second_y);
    assert_eq!(right - left, 242.0);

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
    press(&mut rt, "picker/gif/favorites");
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods {
        shift: true,
        ..Mods::default()
    }));
    press(&mut rt, "picker/gif/item/0");
    assert!(!rt.state.picker.open);
    assert_eq!(
        rt.state.client.state().draft(),
        "https://tenor.com/view/cat-1"
    );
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
    let (x, y) = rt.find("picker/sticker/item/s1").unwrap();
    rt.pointer_move(x, y);
    super::settled(&mut rt, "picker/preview");
    assert_eq!(rt.state.picker.hovered.as_deref(), Some("s1"));

    press(&mut rt, "picker/sticker/star/s1");
    assert!(rt.state.client.state().stickers.is_favorite_sticker("s1"));

    press(&mut rt, "picker/sticker/item/s1");
    assert!(!rt.state.client.state().stickers.open);
    assert!(rt.find("picker/modal").is_none());
}

#[test]
fn emoji_favorites_use_account_names_and_search_reaches_the_full_catalog() {
    let mut rt = discord_room();
    rt.state.client.app.state.discord_mut().emojis.favorites = vec!["fire".to_owned()];
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/emoji/star/fav/🔥");
    assert!(
        rt.state
            .client
            .state()
            .discord()
            .emojis
            .favorites
            .is_empty()
    );
    assert!(rt.state.composer.text.is_empty());
    press(&mut rt, "picker/emoji/search");
    rt.paste("octopus");
    press(&mut rt, "picker/emoji/star/uni/octopus");
    assert_eq!(
        rt.state.client.state().discord().emojis.favorites,
        ["octopus"]
    );
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods {
        shift: true,
        ..Mods::default()
    }));
    press(&mut rt, "picker/emoji/uni/octopus");
    assert_eq!(rt.state.composer.text, "🐙");
    assert!(rt.state.picker.open);
    rt.physical_input(rune::PhysicalInput::Modifiers(Mods::default()));
    press(&mut rt, "picker/emoji/uni/octopus");
    assert_eq!(rt.state.composer.text, "🐙🐙");
    assert!(!rt.state.picker.open);
}

#[test]
fn category_jump_mounts_distant_rows_and_search_returns_to_the_top() {
    let mut rt = preview();
    press(&mut rt, "composer/emoji-toggle");
    super::settled(&mut rt, "picker/scroll");
    let elements = rt.elements();
    let mounted = elements
        .iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("picker/emoji/uni/"))
        })
        .count();
    assert!(mounted < 200, "mounted {mounted} Unicode tiles");
    let shortcut = elements
        .iter()
        .find(|e| {
            e.label.as_deref() == Some("Nature")
                && e.key
                    .as_deref()
                    .is_some_and(|k| k.starts_with("picker/category/"))
        })
        .unwrap()
        .key
        .clone()
        .unwrap();
    press(&mut rt, &shortcut);
    let (_, y) = super::settled(&mut rt, "picker/emoji/uni/monkey_face");
    let (_, mid) = rt.find("picker/scroll").unwrap();
    assert!((y - mid).abs() < 160.);
    press(&mut rt, "picker/emoji/search");
    rt.paste("fire");
    press(&mut rt, "picker/emoji/uni/fire");
    assert_eq!(rt.state.composer.text, "🔥");
}

#[test]
fn skin_tone_applies_to_supported_emoji_and_resets_to_default() {
    let mut rt = preview();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tone");
    press(&mut rt, "picker/tone/3");
    assert_eq!(rt.state.prefs.get::<u8>("emoji_skin_tone"), Some(3));
    assert!(rt.find("picker/tone/3").is_none());
    assert_eq!(icebreak_model::emoji::with_tone("👋", 3), "👋🏽");
    assert_eq!(icebreak_model::emoji::with_tone("🔥", 3), "🔥");
    press(&mut rt, "picker/tone");
    press(&mut rt, "picker/tone/0");
    assert_eq!(rt.state.prefs.get::<u8>("emoji_skin_tone"), Some(0));
}

#[test]
fn desktop_picker_tab_switches_move_input_to_the_new_search() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/gifs");
    rt.frame(1. / 60.);
    rt.paste("fire");
    rt.frame(1. / 60.);
    assert_eq!(rt.state.picker.gif_query.text, "fire");
    press(&mut rt, "picker/tab/stickers");
    rt.frame(1. / 60.);
    rt.paste("wave");
    rt.frame(1. / 60.);
    assert_eq!(rt.state.picker.sticker_query.text, "wave");
    assert!(rt.state.composer.text.is_empty());
}

#[test]
fn a_sections_head_folds_it_and_a_search_looks_in_it_still() {
    let mut rt = preview();
    press(&mut rt, "composer/emoji-toggle");
    let title = icebreak_model::emoji::picker::groups(|_| true)[0].title;
    let shown = |rt: &Runtime<Window>| rt.find("picker/emoji/uni/grinning").is_some();
    assert!(shown(&rt));
    press(&mut rt, &format!("picker/fold/{title}"));
    assert!(!shown(&rt));
    press(&mut rt, "picker/emoji/search");
    rt.paste("grinning");
    rt.frame(1. / 60.);
    assert!(shown(&rt));
}

#[test]
fn a_custom_emoji_asks_for_its_picture_once_it_shows() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    let url = "https://cdn.discordapp.com/emojis/5.png?size=64";
    rt.state.picker.near_emoji.clear();
    rt.state.emoji_seen(url, true);
    assert!(rt.state.missing(std::iter::once(url)).is_empty());
    assert_eq!(rt.state.picker.near_emoji, [url]);
    rt.state.emoji_seen(url, false);
    assert!(rt.state.picker.near_emoji.is_empty());
}

/// Whether the footer or anything in it says `words`.
fn says(rt: &Runtime<Window>, words: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| e.label.as_deref() == Some(words))
}

#[test]
fn the_rail_marks_the_section_on_screen_and_follows_a_shortcut() {
    let mut rt = preview();
    press(&mut rt, "composer/emoji-toggle");
    let (_, mark) = super::settled(&mut rt, "picker/rail/current");
    let (_, first) = rt.find("picker/category/0").unwrap();
    assert_eq!(mark, first);

    let animals = rt
        .elements()
        .iter()
        .find(|e| {
            e.label.as_deref() == Some("Nature")
                && e.key
                    .as_deref()
                    .is_some_and(|k| k.starts_with("picker/category/"))
        })
        .unwrap()
        .key
        .clone()
        .unwrap();
    press(&mut rt, &animals);
    super::settled(&mut rt, "picker/emoji/uni/monkey_face");
    let (_, mark) = super::settled(&mut rt, "picker/rail/current");
    let (_, pressed) = rt.find(&animals).unwrap();
    assert_eq!(mark, pressed);
}

#[test]
fn the_footer_shows_the_first_emoji_until_one_is_pointed_at() {
    let mut rt = preview();
    press(&mut rt, "composer/emoji-toggle");
    super::settled(&mut rt, "picker/preview");
    assert!(rt.state.picker.hovered.is_none());
}

#[test]
fn the_sticker_footer_names_the_first_stickers_server() {
    let mut rt = discord_room();
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/stickers");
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
    rt.invalidate();
    super::settled(&mut rt, "picker/preview");
    assert!(says(&rt, "from Guild One"));
}

#[test]
fn the_picker_shows_a_servers_top_emoji_first() {
    let (mut rt, _) = in_discord_channel();
    press(&mut rt, "composer/emoji-toggle");
    assert!(
        rt.state
            .client
            .state()
            .discord()
            .top_emojis
            .contains_key("discord:10"),
        "asked as it opens"
    );
    assert!(rt.find("picker/fold/Top Emojis in Test").is_none());
    rt.state
        .client
        .app
        .apply(Event::Expressions(ExpressionEvent::TopEmojis {
            server: "discord:10".into(),
            // One the server no longer has among them.
            result: Ok(vec!["31".into(), "99".into()]),
        }));
    rt.invalidate();
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("picker/fold/Top Emojis in Test").is_some());
    assert!(rt.find("picker/emoji/top/31").is_some());
    assert!(rt.find("picker/emoji/top/30").is_none());
    assert!(rt.find("picker/emoji/top/99").is_none());
}

#[test]
fn the_pickers_left_edge_drags_it_wider_and_the_width_is_kept() {
    let mut rt = super::title_bar::with_bar(false, true);
    rt.set_viewport((1900.0, 900.0), 1.0);
    rt.frame(1.0 / 60.0);
    press(&mut rt, "composer/emoji-toggle");
    let rect = |rt: &Runtime<Window>| {
        rt.elements()
            .iter()
            .find(|element| element.key.as_deref() == Some("picker/modal"))
            .expect("the picker")
            .rect
    };
    let before = rect(&rt);
    let drag = |rt: &mut Runtime<Window>, by: f32| {
        let [x, y, _, height] = rect(rt);
        let from = (x + 3.0, y + height / 2.0);
        rt.pointer_move(from.0, from.1);
        rt.pointer_down(from.0, from.1);
        rt.frame(1.0 / 60.0);
        rt.pointer_move(from.0 + by, from.1);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(from.0 + by, from.1);
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
    };
    drag(&mut rt, -200.0);
    let wide = rect(&rt);
    assert_eq!(wide[2], before[2] + 200.0);
    assert_eq!(
        wide[0] + wide[2],
        before[0] + before[2],
        "its right end stays"
    );
    assert_eq!(rt.state.prefs.value::<f32>("picker_width"), Some(698.0));
    // No narrower than its own width, and no further than the rail.
    drag(&mut rt, 900.0);
    assert_eq!(rect(&rt)[2], 498.0);
    drag(&mut rt, -1880.0);
    assert!(rect(&rt)[0] >= 80.0);
    // It opens as wide again.
    let kept = rect(&rt)[2];
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "composer/emoji-toggle");
    assert_eq!(rect(&rt)[2], kept);
}
