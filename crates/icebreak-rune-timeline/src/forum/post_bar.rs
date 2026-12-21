//! The bar under the header of a forum post opened in place, as Discord's
//! client shows it: React to post (for its first message, while that has
//! loaded), Follow or Following, and Copy link.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, PlaceAction, network_link};
use icebreak_model::chat::Reacts;
use icebreak_rune_composer::picker::WindowPicker;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, el, row, text};

use icebreak_rune_composer::picker::PickerTab;
use icebreak_rune_kit::widgets::line;
use icebreak_rune_kit::{look::type_, window::Window};

pub fn post_bar(w: &Window) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    let room = state.selected_room().filter(|room| {
        room.capabilities
            .contains(icebreak_model::capability::Capability::Forum)
            && !room.forum
            && room.parent.as_deref().is_some_and(|parent| {
                state
                    .rooms
                    .iter()
                    .any(|listed| listed.id == parent && listed.forum)
            })
    })?;
    // Messages run oldest first, so the post's is the first.
    let id = room.id.rsplit(':').next();
    let first = state
        .messages
        .first()
        .filter(|message| {
            state.reactable(room) == Reacts::Any
                && message.can_react
                && message.item.strip_prefix("d:") == id
        })
        .map(|message| message.item.clone());
    let following = w.client.app.thread_followed(&room.id);
    let pill = |key: &str, icon: &'static rune::Icon, words: Option<&str>| {
        let mut face = row()
            .key(key)
            .role("button")
            .label(words.unwrap_or(tr("Copy Link")))
            .focusable(true)
            .h(31.0)
            .px(if words.is_some() { 12.0 } else { 7.0 })
            .gap(6.0)
            .items_center()
            .radius(8.0)
            .fill(look.raised)
            .hover(look.field)
            .child(icons::draw(icon, 18.0, look.text));
        if let Some(words) = words {
            face = face.child(text(words.to_owned()).font(type_::NAME).color(look.text));
        }
        face
    };
    let mut buttons = row()
        .w_full()
        .h(44.0)
        .px(16.0)
        .gap(4.0)
        .items_center()
        .fill(look.chat);
    if let Some(item) = first {
        buttons = buttons.child(
            pill(
                "forum/post-bar/react",
                &icons::SMILE_PLUS,
                Some(tr("React to post")),
            )
            .on_press(move |w: &mut Window| {
                w.areas.servers.react_item = Some(item.clone());
                w.open_picker(PickerTab::Emoji);
            }),
        );
    }
    buttons = buttons.child(el().grow(1.0));
    let room_id = room.id.clone();
    if let Some(following) = following {
        let id = room_id.clone();
        buttons = buttons.child(
            if following {
                pill(
                    "forum/post-bar/follow",
                    &icons::CHECK,
                    Some(tr("Following")),
                )
            } else {
                pill("forum/post-bar/follow", &icons::ADD, Some(tr("Follow")))
            }
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::JoinThread {
                    room: id.clone(),
                    join: !following,
                    location: "Context Menu",
                }));
            }),
        );
    }
    let link = network_link(&room_id);
    buttons = buttons.child(pill("forum/post-bar/link", &icons::CHAIN, None).on_press(
        move |_w: &mut Window, tx: &mut rune::Tx| {
            tx.copy(link.clone());
        },
    ));
    Some(rune::col().w_full().child(buttons).child(line(look)))
}
