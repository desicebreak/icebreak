//! Who is in a voice channel, on a card beside its row in the sidebar
//! while the pointer is on the row: a line summing them up, the first
//! eight with their camera and LIVE, and how many more.

use icebreak_model::{
    chat::{ChatRoom, VoicePerson},
    voice_roster::Roster,
};
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{Align, El, Side, col, row, text};

use icebreak_rune_kit::{look::type_, widgets::avatar, window::Window};

/// The card's width, and how many people it lists.
const WIDTH: f32 = 232.0;
const PEOPLE: usize = 8;

/// The sidebar row of a voice channel with people in it, keyed so the card
/// can sit beside it, and telling the window when the pointer is on it.
pub fn mark(item: El, room: &ChatRoom) -> El {
    let id = room.id.clone();
    item.key(key(&room.id))
        .on_hover_change(move |w: &mut Window, on: bool, _| {
            let hovered = &mut w.areas.calls.roster;
            if on {
                *hovered = Some(id.clone());
            } else if hovered.as_deref() == Some(id.as_str()) {
                *hovered = None;
            }
        })
}

fn key(room: &str) -> String {
    format!("voice/room/{room}")
}

/// The card of the voice channel the pointer is on.
pub fn overlay(w: &Window, out: &mut Vec<El>) {
    // It follows a pointer, and has no room beside a phone's rows.
    if w.compact() {
        return;
    }
    let Some(id) = w.areas.calls.roster.as_deref() else {
        return;
    };
    let Some(room) = w.client.state().rooms.iter().find(|room| room.id == id) else {
        return;
    };
    if room.people.is_empty() {
        return;
    }
    out.push(icebreak_rune_kit::motion::menu(card(w, room)).anchored(
        key(id),
        Side::Right,
        Align::Start,
        8.0,
    ));
}

fn card(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let mut card = col()
        .key("voice/roster")
        .w(WIDTH)
        .padding(12.0)
        .gap(4.0)
        .radius(8.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(
            text(Roster::of(&room.people).summary())
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate(),
        );
    for person in room.people.iter().take(PEOPLE) {
        card = card.child(person_row(w, person));
    }
    let more = room.people.len().saturating_sub(PEOPLE);
    if more > 0 {
        card = card.child(
            text(i18n::fill(tr("and {} more"), &[&more]))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    card
}

/// Someone in the channel: their picture and name, their camera and LIVE,
/// and how long they've been there, or that they're on another client.
fn person_row(w: &Window, person: &VoicePerson) -> El {
    let look = &w.look;
    let ink = if person.elsewhere {
        look.text.alpha(0.5)
    } else {
        look.text
    };
    let mut line = row()
        .w_full()
        .h(26.0)
        .gap(8.0)
        .items_center()
        .child(avatar(
            w,
            person.avatar.as_deref(),
            &person.name,
            20.0,
            None,
            look.rail,
        ))
        .child(
            text(&person.name)
                .font(type_::ROW)
                .color(ink)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if person.elsewhere {
        return line.child(
            text(tr("Connected on another client"))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    if person.video {
        line = line.child(text(tr("Camera")).font(type_::SMALL).color(look.muted));
    }
    if person.streaming {
        line = line.child(text(tr("Live")).font(type_::SMALL).color(look.danger));
    }
    if let Some(joined) = person.joined {
        let now = clock::now_ms() / 1000;
        line = line.child(
            text(i18n::fill(
                tr("In voice for {}"),
                &[&clock::lasted(joined, now)],
            ))
            .font(type_::SMALL)
            .color(look.muted),
        );
    }
    line
}
