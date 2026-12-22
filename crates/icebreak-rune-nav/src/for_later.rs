//! The inbox's For Later tab: the messages bookmarked or to be reminded of,
//! the newest saved first. A press jumps to one; its button forgets it.

use icebreak_app_state::{Action, SavedAction};
use icebreak_model::chat::SavedMessage;
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, row, text};

use icebreak_rune_kit::times::WindowTimes;
use icebreak_rune_kit::{icons, look::type_, widgets::Kind, window::Window};

pub fn body(w: &Window) -> El {
    let look = &w.look;
    let saved = &w.client.state().saved;
    let mut list = col().key("inbox/saved").w_full().gap(8.0);
    let note = |words: String| text(words).font(type_::ROW).color(look.muted).wrap();
    if let Some(error) = &saved.error {
        list = list.child(note(fill(tr("Couldn't list saved messages: {}"), &[error])));
    } else if saved.loading && !saved.loaded {
        list = list.child(note(tr("Loading…").to_owned()));
    } else if saved.list.is_empty() {
        return list.child(
            col()
                .key("inbox/saved-empty")
                .w_full()
                .items_center()
                .gap(8.0)
                .padding(16.0)
                .child(
                    text(tr("Nothing saved for later"))
                        .font(type_::TITLE)
                        .color(look.text),
                )
                .child(note(
                    tr("Bookmark a message or set a reminder from its menu.").to_owned(),
                )),
        );
    }
    for entry in saved.list.iter() {
        list = list.child(card(w, entry));
    }
    list
}

/// When a reminder is due, or since when.
fn due(w: &Window, due_ms: u64) -> (String, bool) {
    let now = icebreak_text::clock::now_ms();
    let when = icebreak_text::clock::sent(due_ms / 1000, now / 1000, w.twelve_hour(), false);
    let overdue = due_ms <= now;
    let words = if overdue {
        tr("Overdue: {}")
    } else {
        tr("Due: {}")
    };
    (fill(words, &[&when]), overdue)
}

fn card(w: &Window, saved: &SavedMessage) -> El {
    let look = &w.look;
    let item = saved.item.clone();
    let place = w
        .client
        .state()
        .rooms
        .iter()
        .find(|room| room.id == saved.room)
        .map(|room| {
            if room.direct {
                room.name.clone()
            } else {
                format!("#{}", room.name)
            }
        });
    let author = match &saved.message {
        Some(message) => message.author.clone(),
        None => tr("Deleted message").to_owned(),
    };
    let remove = icons::icon_button(
        look,
        format!("inbox/saved/{item}/remove"),
        &icons::X,
        tr("Remove"),
        Kind::Plain,
        move |w: &mut Window| w.dispatch(Action::Saved(SavedAction::Unsave(item.clone()))),
    );
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(
                    text(author.clone())
                        .font(type_::HEADING)
                        .color(look.text)
                        .truncate(),
                )
                .children(
                    place.map(|place| text(place).font(type_::SMALL).color(look.muted).truncate()),
                ),
        )
        .children(saved.message.as_ref().map(|message| {
            text(message.body.clone())
                .font(type_::ROW)
                .color(look.secondary)
                .wrap()
        }));
    if let Some(due_ms) = saved.due_ms {
        let (when, overdue) = due(w, due_ms);
        words = words.child(text(when).font(type_::SMALL).color(if overdue {
            look.danger
        } else {
            look.muted
        }));
    }
    let mut card = row()
        .key(format!("inbox/saved/{}", saved.item))
        .w_full()
        .padding(10.0)
        .gap(6.0)
        .radius(8.0)
        .fill(look.chat)
        .child(words)
        .child(remove);
    // There is nowhere to jump to once the message is gone.
    if saved.message.is_some() {
        let (room, item) = (saved.room.clone(), saved.item.clone());
        card = card
            .role("button")
            .label(&author)
            .focusable(true)
            .hover(look.hover)
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::JumpInRoom {
                    room: room.clone(),
                    item: item.clone(),
                });
            });
    }
    card
}
