//! Headless tests for the desktop layout's details that match Discord's: the
//! title bar's place, the reply quote, the hovered message, the GIF tag, the
//! sidebar's top, the member row's game and the account card's nameplate.

use std::sync::Arc;

use icebreak_model::chat::{
    Activity, ActivityKind, Attachment, ChatMessage, Gif, Nameplate, Picture, Pixels, Reply,
    ServerTag,
};
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;

fn last(runtime: &mut Runtime<Window>) -> &mut ChatMessage {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    Arc::make_mut(messages.last_mut().expect("preview has messages"))
}

fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|element| element.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element {key}"))
        .rect
}

fn picture() -> Arc<Picture> {
    icebreak_rune_kit::pictures::install();
    Arc::new(Picture {
        width: 64,
        height: 64,
        rgba: Pixels::new(64, 64, vec![255; 64 * 64 * 4]),
        animation: None,
    })
}

#[test]
fn a_reply_is_quoted_above_its_author_and_a_click_jumps_to_it() {
    let mut rt = super::preview_on_discord();
    let original = rt.state.client.state().messages[0].item.clone();
    let message = last(&mut rt);
    message.reply = Some(Reply {
        author: "Robin".into(),
        body: "Are those the new beds?".into(),
        has_image: true,
        item: Some(original.clone()),
        tag: Some(ServerTag {
            text: "ART".into(),
            badge: None,
            guild: None,
        }),
        ..Default::default()
    });
    let key = format!("reply/{}", message.item);
    let author = format!("author/{}", message.item);
    rt.invalidate();
    settled(&mut rt, &key);
    for part in ["reply/spine", "reply/tag", "reply/image"] {
        assert!(rt.find(part).is_some(), "{part}");
    }
    assert!(
        rect(&rt, &key)[1] + rect(&rt, &key)[3] <= rect(&rt, &author)[1],
        "the quote sits above the avatar"
    );
    press(&mut rt, &key);
    let jump = rt.state.client.state().jump.as_ref();
    assert_eq!(jump.map(|(item, _)| item), Some(&original));
}

#[test]
fn the_hovered_messages_bar_straddles_its_top_edge() {
    let mut rt = preview();
    let message = last(&mut rt);
    message.can_reply = true;
    let more = format!("more/{}", message.item);
    let author = format!("author/{}", message.item);
    rt.invalidate();
    let (x, y) = settled(&mut rt, &more);
    rt.pointer_move(x, y);
    settled(&mut rt, "message/toolbar");
    let bar = rect(&rt, "message/toolbar");
    // Discord's bar starts 17 above the row, whose top is just above the
    // avatar, not at the top of the gap between groups.
    let avatar = rect(&rt, &author)[1];
    assert!(
        (15.0..=22.0).contains(&(avatar - bar[1])),
        "bar {} avatar {avatar}",
        bar[1]
    );
}

#[test]
fn a_gif_says_so_in_its_corner_while_it_holds_still() {
    let mut rt = preview();
    let message = last(&mut rt);
    message.attachments = vec![Attachment {
        name: "cat.gif".into(),
        size: None,
        image: true,
        dimensions: None,
        preview: Some(picture()),
        preview_failed: false,
        placement: Default::default(),
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: Some(Gif {
            url: "https://example.invalid/cat.gif".into(),
            ..Default::default()
        }),
        url: None,
        description: None,
    }];
    let image = format!("image/{}/0", message.item);
    let badge = format!("gif-badge/{}/0", message.item);
    // The test's window isn't in front, which by default holds pictures.
    rt.state.prefs.put("animate", &"always");
    rt.invalidate();
    settled(&mut rt, &image);
    rt.frame(1.0 / 60.0);
    assert!(rt.find(&badge).is_none(), "it plays");
    rt.state.prefs.put("animate_gifs", &false);
    icebreak_rune_kit::pictures::set_playing(&rt.state.prefs);
    rt.invalidate();
    settled(&mut rt, &badge);
    let (image, badge) = (rect(&rt, &image), rect(&rt, &badge));
    assert_eq!([badge[0] - image[0], badge[1] - image[1]], [6.0, 6.0]);
    rt.state.prefs.put("animate_gifs", &true);
    icebreak_rune_kit::pictures::set_playing(&rt.state.prefs);
}

#[test]
fn the_title_bars_place_is_centred_and_shows_the_servers_icon() {
    let mut rt = super::title_bar::with_bar(true, true);
    rt.set_viewport((1440., 900.), 1.);
    settled(&mut rt, "title-bar/place");
    let place = rect(&rt, "title-bar/place");
    assert!((place[0] + place[2] / 2. - 720.).abs() < 1., "{place:?}");
    let server = rt.state.client.state().servers[0].id.clone();
    rt.state.client.app.state.navigation = icebreak_app_state::Navigation::Server(server);
    rt.invalidate();
    settled(&mut rt, "title-bar/server-icon");
}

#[test]
fn a_community_servers_header_has_its_badge_and_its_rows_a_rule() {
    let mut rt = preview();
    rt.set_viewport((1440., 900.), 1.);
    let state = &mut rt.state.client.app.state;
    let server = state.servers[0].id.clone();
    Arc::make_mut(&mut state.servers[0]).community = true;
    state.navigation = icebreak_app_state::Navigation::Server(server);
    rt.invalidate();
    settled(&mut rt, "server/community");
    assert!(rt.find("server/verified").is_none());
    Arc::make_mut(&mut rt.state.client.app.state.servers[0]).verified = true;
    rt.invalidate();
    settled(&mut rt, "server/verified");
}

#[test]
fn a_member_playing_shows_the_game_behind_a_controller() {
    let mut rt = preview();
    rt.set_viewport((1440., 900.), 1.);
    let game = Activity::new(ActivityKind::Playing, "Celeste");
    let members = rt.state.client.app.state.members.as_mut();
    let person = &mut Arc::make_mut(members.unwrap().as_mut().unwrap())[0];
    person.activities = vec![game].into();
    person.activity = Some("Playing Celeste".into());
    rt.invalidate();
    settled(&mut rt, "member/game");
    // A status with words of its own outranks the game.
    let members = rt.state.client.app.state.members.as_mut();
    let person = &mut Arc::make_mut(members.unwrap().as_mut().unwrap())[0];
    person.activity = Some("back after lunch".into());
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("member/game").is_none());
}

#[test]
fn the_account_card_wears_the_accounts_nameplate_and_decoration() {
    let mut rt = preview();
    rt.set_viewport((1440., 900.), 1.);
    settled(&mut rt, "sidebar/account");
    assert!(rt.find("member/plate").is_none());
    assert!(rt.find("account/decoration").is_none());
    let art = picture();
    let state = &mut rt.state.client.app.state;
    state.pictures.insert("plate".into(), art.clone());
    state.pictures.insert("frame".into(), art);
    state.discord_mut().decoration = Some("frame".into());
    state.discord_mut().nameplate = Some(Nameplate {
        picture: "plate".into(),
        colors: Some([0x223344, 0xeeeeff]),
    });
    rt.invalidate();
    settled(&mut rt, "member/plate");
    assert!(rt.find("account/decoration").is_some());
    let (card, plate) = (rect(&rt, "sidebar/account"), rect(&rt, "member/plate"));
    assert!(plate[1] >= card[1] && plate[1] + plate[3] <= card[1] + card[3]);
    rt.state.prefs.put("nameplates", &false);
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("member/plate").is_none());
}
