//! Someone's volumes, from a right click on them in a call: User volume,
//! and Stream volume while they share, each over its mute.

use icebreak_core::{
    i18n::tr,
    volume::{self, Kind, MAX_PERCENT},
};
use rune::{El, PointerPress, col, row, text};

use super::{backdrop, close};
use crate::{
    look::type_,
    view::{call::slider, kit::small_button},
    window::Window,
};

/// Someone's voice menu while it is open: the call's room, the person, and
/// where it opened.
#[derive(Clone, Debug)]
pub struct Menu {
    pub person: String,
    pub name: String,
    pub streaming: bool,
    pub at: (f32, f32),
    /// The slider being dragged, by its kind, and where it is.
    pub drafts: [Option<u32>; 2],
}

fn slot(kind: Kind) -> usize {
    match kind {
        Kind::Voice => 0,
        Kind::Stream => 1,
    }
}

/// Opens the menu of the person with id `user` in the call, at `at`.
pub fn open(w: &mut Window, user: &str, at: PointerPress) {
    let voice = &w.client.state().voice;
    let Some(person) = voice
        .participants
        .iter()
        .find(|person| person.id == user || person.person == user)
    else {
        return;
    };
    if person.local {
        return;
    }
    let menu = Menu {
        person: person.person.clone(),
        name: person.user.clone(),
        streaming: person.streaming,
        at: (at.x, at.y),
        drafts: [None, None],
    };
    super::close(w);
    w.areas.calls.person = Some(menu);
}

/// Play changes immediately, snapping near the default, and save on release.
fn set_volume(w: &mut Window, kind: Kind, value: u32, done: bool) {
    let Some(menu) = &mut w.areas.calls.person else {
        return;
    };
    let value = value.min(u32::from(MAX_PERCENT));
    menu.drafts[slot(kind)] = Some(value);
    let person = menu.person.clone();
    let default = kind.default_gain();
    let gain = if (value as f32 - volume::to_slider(default)).abs() < 1.0 {
        default
    } else {
        volume::from_slider(value as f32)
    };
    volume::set(kind, &person, gain);
    if done {
        if let Some(menu) = &mut w.areas.calls.person {
            menu.drafts[slot(kind)] = None;
        }
        let (kept, key) = if kind == Kind::Stream {
            (&mut w.prefs.voice.stream_volumes, "stream_volumes")
        } else {
            (&mut w.prefs.voice.volumes, "volumes")
        };
        if gain == default {
            kept.remove(&person);
        } else {
            kept.insert(person, gain);
        }
        let kept = kept.clone();
        w.prefs.set_value(key, &kept);
    }
}

fn mute(w: &mut Window, kind: Kind, person: &str, muted: bool) {
    volume::mute(kind, person, muted);
    let (kept, key) = if kind == Kind::Stream {
        (&mut w.prefs.voice.muted_streams, "muted_streams")
    } else {
        (&mut w.prefs.voice.muted_people, "muted_people")
    };
    if muted {
        kept.insert(person.to_owned());
    } else {
        kept.remove(person);
    }
    let kept = kept.clone();
    w.prefs.set_value(key, &kept);
}

fn section(w: &Window, menu: &Menu, kind: Kind) -> El {
    let look = &w.look;
    let label = match kind {
        Kind::Voice => tr("User volume"),
        Kind::Stream => tr("Stream volume"),
    };
    let shown = menu.drafts[slot(kind)]
        .unwrap_or_else(|| volume::to_slider(volume::get(kind, &menu.person)).round() as u32);
    let muted = volume::muted(kind, &menu.person);
    let person = menu.person.clone();
    col()
        .w_full()
        .gap(6.0)
        .child(
            slider::volume(
                format!("call/person-volume/{}", slot(kind)),
                label.into(),
                shown,
            )
            .view(w, move |w, position, done| {
                set_volume(w, kind, slider::percent(position), done);
            }),
        )
        .child(small_button(
            look,
            format!("call/person-mute/{}", slot(kind)),
            if muted { tr("Unmute") } else { tr("Mute") },
            if muted {
                crate::view::kit::Kind::Primary
            } else {
                crate::view::kit::Kind::Plain
            },
            move |w| mute(w, kind, &person, !muted),
        ))
}

pub fn overlay(w: &Window, out: &mut Vec<El>) {
    let Some(menu) = &w.areas.calls.person else {
        return;
    };
    let look = &w.look;
    let mut card = col()
        .key("call/person")
        .absolute(menu.at.0, menu.at.1)
        .w(260.0)
        .padding(12.0)
        .gap(10.0)
        .radius(8.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(
            row().w_full().child(
                text(&menu.name)
                    .font(type_::NAME)
                    .color(look.text)
                    .truncate(),
            ),
        );
    if menu.streaming {
        card = card.child(section(w, menu, Kind::Stream));
    }
    card = card.child(section(w, menu, Kind::Voice));
    out.push(backdrop("call/person-backdrop"));
    out.push(card);
}

/// Closes the menu, if it's open.
pub fn escape(w: &mut Window) -> bool {
    if w.areas.calls.person.is_some() {
        close(w);
        return true;
    }
    false
}
