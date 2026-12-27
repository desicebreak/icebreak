//! For Later's rows of a message's menu: Bookmark Message, and Create
//! Reminder, which folds its times open beneath it.

use icebreak_app_state::{Action, SavedAction};
use icebreak_model::{capability::Capability, chat::ChatMessage, chat::Delivery};
use icebreak_text::{
    clock::now_ms,
    i18n::{later, tr},
};
use rune::{El, col, row, text};

use super::{Act, Row, row_of};
use crate::message_extras::{EPHEMERAL, LOADING};
use icebreak_rune_kit::{look::type_, window::Window};

/// How far off each reminder offered is, in minutes.
const TIMES: [(&str, &str, u64); 5] = [
    ("30m", later("In 30 Minutes"), 30),
    ("1h", later("In 1 Hour"), 60),
    ("4h", later("In 4 Hours"), 4 * 60),
    ("tomorrow", later("Tomorrow"), 24 * 60),
    ("week", later("Next Week"), 7 * 24 * 60),
];

/// Whether the message can be saved: one its network has, that stays.
fn offered(w: &Window, message: &ChatMessage) -> bool {
    let state = w.client.state();
    message.delivery == Delivery::default()
        && message.flags & (EPHEMERAL | LOADING) == 0
        && state
            .room_of(&message.item)
            .and_then(|id| state.rooms.iter().find(|room| &room.id == id))
            .is_some_and(|room| room.capabilities.contains(Capability::SavedMessages))
}

pub(super) fn rows(w: &Window, message: &ChatMessage, rows: &mut Vec<Row>) {
    if !offered(w, message) {
        return;
    }
    let saved = w.client.state().saved.find(&message.item).is_some();
    let mut bookmark = row_of(
        Act::Bookmark,
        "bookmark",
        if saved {
            tr("Remove Bookmark")
        } else {
            tr("Bookmark Message")
        },
        None,
    );
    if saved {
        bookmark.icon = Some(&icebreak_rune_kit::icons::BOOKMARK_FILLED);
    }
    rows.push(bookmark);
    rows.push(row_of(Act::Remind, "remind", tr("Create Reminder"), None));
}

/// Bookmarks the message, or forgets it.
pub(super) fn bookmark(w: &mut Window, item: String) {
    let action = if w.client.state().saved.find(&item).is_some() {
        SavedAction::Unsave(item)
    } else {
        SavedAction::Save { item, due_ms: None }
    };
    w.dispatch(Action::Saved(action));
}

fn time_row(key: String, label: &'static str, w: &Window) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("menuitem")
        .label(label)
        .focusable(true)
        .w_full()
        .h(w.tap(32.0))
        .px(8.0)
        .items_center()
        .radius(4.0)
        .hover(look.hover)
        .child(text(label).font(type_::ROW).color(look.text).truncate())
}

/// The times, under the Create Reminder row.
pub(super) fn reminder_rows(w: &Window, item: &str) -> El {
    let mut list = col().w_full().pl(28.0).gap(2.0);
    for (key, label, minutes) in TIMES {
        let item = item.to_owned();
        let line = time_row(format!("message-menu/remind/{key}"), tr(label), w);
        list = list.child(line.on_press(move |w: &mut Window| {
            w.areas.messages.menu = None;
            let due_ms = Some(now_ms() + minutes * 60_000);
            w.dispatch(Action::Saved(SavedAction::Save {
                item: item.clone(),
                due_ms,
            }));
        }));
    }
    let reminds = w.client.state().saved.find(item);
    if reminds.is_some_and(|saved| saved.due_ms.is_some()) {
        let item = item.to_owned();
        let line = time_row(
            "message-menu/remind/remove".into(),
            tr("Remove Reminder"),
            w,
        );
        list = list.child(line.on_press(move |w: &mut Window| {
            w.areas.messages.menu = None;
            w.dispatch(Action::Saved(SavedAction::Unremind(item.clone())));
        }));
    }
    list
}
