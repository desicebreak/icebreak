//! The pictures in a picker play at their own pace, and only in view.

use std::{sync::Arc, time::Duration};

use icebreak_app_state::{AskedPicture, GifView};
use icebreak_model::chat::{Gif, Picture};
use icebreak_rune_kit::pictures;
use rune::{App, AppSpec, Cx, El, Env, Runtime, col, memo};

use super::{
    animate_kinds::two_frames,
    commands::{in_discord_channel, server_emoji},
    picker::discord_room,
    press,
};
use crate::{desktop::WindowDesktop, window::Window};

fn src(id: usize) -> String {
    format!("https://example.invalid/{id}.webp")
}

/// A GIF search's sixty results, each of two frames of 100 ms.
fn sixty_gifs() -> Runtime<Window> {
    let mut rt = discord_room();
    rt.update(|w, tx| w.on_focus(true, tx));
    press(&mut rt, "composer/emoji-toggle");
    press(&mut rt, "picker/tab/gifs");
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
        let held = AskedPicture::held(Arc::new(two_frames()), (240, 480));
        gifs.pictures.insert(src(id), held);
    }
    rt.invalidate();
    frames(&mut rt, 4);
    rt
}

/// Frames of a 100 Hz display, with the time decoding threads get meanwhile.
fn frames(rt: &mut Runtime<Window>, count: usize) {
    for _ in 0..count {
        rt.frame(0.01);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn picture(rt: &Runtime<Window>, id: usize) -> Arc<Picture> {
    let asked = &rt.state.client.state().gifs.pictures[&src(id)];
    asked.decoded().expect("held").clone()
}

fn changes(rt: &mut Runtime<Window>, picture: &Picture, count: usize) -> usize {
    let mut shown = pictures::frame_shown(picture);
    let mut changes = 0;
    for _ in 0..count {
        frames(rt, 1);
        let now = pictures::frame_shown(picture);
        changes += usize::from(now != shown);
        shown = now;
    }
    changes
}

#[test]
fn a_gif_in_view_keeps_its_own_pace() {
    let mut rt = sixty_gifs();
    frames(&mut rt, 20);
    // A frame late each time would make it 9 a second.
    let first = picture(&rt, 0);
    let changes = changes(&mut rt, &first, 300);
    assert!(
        (29..=31).contains(&changes),
        "{changes} in 3 s of 100 ms frames"
    );
}

#[test]
fn a_gif_starts_as_it_comes_into_view_and_stops_past_it() {
    let mut rt = sixty_gifs();
    let (first, far) = (picture(&rt, 0), picture(&rt, 12));
    assert_eq!(changes(&mut rt, &far, 50), 0, "out of view");
    let (x, y) = rt.find("picker/gif/scroll").expect("the list");
    rt.wheel(x, y, -1300.0);
    frames(&mut rt, 40);
    assert!(changes(&mut rt, &far, 50) >= 4, "in view");
    assert_eq!(changes(&mut rt, &first, 50), 0, "scrolled past");
}

/// What plays is worked out from the rows' heights: this holds it to where
/// the tiles are.
#[test]
fn the_emoji_on_screen_play_wherever_the_list_is() {
    let (mut rt, _) = in_discord_channel();
    rt.update(|w, tx| w.on_focus(true, tx));
    server_emoji(&mut rt, 0..900);
    press(&mut rt, "composer/emoji-toggle");
    frames(&mut rt, 3);
    let asked = rt.state.client.app.requested_pictures.iter().next();
    let asked = asked.expect("an emoji's picture").clone();
    let (before, rest) = asked.split_once("/emojis/").expect("its address");
    let (_, after) = rest.split_once('.').expect("its format");
    let url = |id: usize| format!("{before}/emojis/{id}.{after}");
    for id in 0..900 {
        let pictures = &mut rt.state.client.app.state.pictures;
        pictures.insert(url(id), Arc::new(two_frames()));
    }
    rt.invalidate();
    let picture =
        |rt: &Runtime<Window>, id: usize| rt.state.client.state().pictures[&url(id)].clone();
    for scroll in [0.0, -700.0, -2000.0, 1500.0] {
        let (x, y) = rt.find("picker/scroll").expect("the list");
        rt.wheel(x, y, scroll);
        frames(&mut rt, 60);
        let elements = rt.elements();
        let list = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("picker/scroll"));
        let [_, top, _, tall] = list.expect("the list").rect;
        let on_screen: Vec<usize> = elements
            .iter()
            .filter(|e| e.rect[1] < top + tall && e.rect[1] + e.rect[3] > top)
            .filter_map(|e| {
                e.key
                    .as_deref()?
                    .strip_prefix("picker/emoji/custom/")?
                    .parse()
                    .ok()
            })
            .collect();
        assert!(on_screen.len() > 20, "{} on screen", on_screen.len());
        for &id in &on_screen {
            let picture = picture(&rt, id);
            assert!(changes(&mut rt, &picture, 12) > 0, "{id} after {scroll}");
        }
        // And one row past either edge at the most.
        let moving = pictures::moving();
        assert!(
            moving <= on_screen.len() + 20,
            "{moving} of {}",
            on_screen.len()
        );
    }
}

/// An element kept whole goes out of the window and comes back: nothing
/// builds it again, or says its picture is to play again.
#[test]
fn a_picture_plays_again_once_its_element_is_back() {
    struct Page {
        shown: bool,
        picture: Picture,
    }
    fn view(page: &Page, _: &mut Cx<Page>) -> El {
        let picture = memo("picture", 0, || {
            let picture = pictures::image_as(&page.picture, pictures::Kind::Emoji);
            picture.expect("a picture").size(20.0, 20.0)
        });
        col().children(page.shown.then_some(picture))
    }
    fn run(rt: &mut Runtime<Page>, count: usize) {
        for _ in 0..count {
            rt.frame(0.01);
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    let mut spec = AppSpec::without_init("Pictures", (200.0, 200.0), view);
    spec.poll = Some(|_, now, tx| pictures::tick(now, tx));
    let page = || Page {
        shown: true,
        picture: two_frames(),
    };
    let env = Env {
        system_dark: true,
        scale: 1.0,
    };
    let mut rt = App::new(spec)
        .init(page)
        .headless_runtime((200.0, 200.0), env);
    run(&mut rt, 30);
    assert_eq!(pictures::moving(), 1);
    rt.state.shown = false;
    rt.invalidate();
    run(&mut rt, 200);
    assert_eq!(pictures::moving(), 0, "nobody sees it");
    rt.state.shown = true;
    rt.invalidate();
    run(&mut rt, 30);
    assert_eq!(pictures::moving(), 1, "it's back");
}
