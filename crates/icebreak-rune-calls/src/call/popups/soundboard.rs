//! The soundboard: the sounds of each server this account may play, three
//! to a row, each played on a click, heard first from its speaker and
//! starred as a favourite.

use icebreak_app_state::Action;
use icebreak_model::voice::Command;
use icebreak_model::voice::{SoundChoice, SoundGroup};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, ScrollSpec, col, el, row, text, text_input};

use icebreak_rune_kit::icons;
use icebreak_rune_kit::{look::type_, window::Window};

/// The tallest the board grows before its sounds scroll.
const TALLEST: f32 = 440.0;

/// A soundboard row, and a sound's button in it.
const SOUND_ROW: f32 = 42.0;
const SOUND: f32 = 36.0;

/// The fewest sounds a board has a search for.
const SEARCHED: usize = 12;

/// The search over a board's sounds.
fn search(w: &Window) -> El {
    let look = &w.look;
    text_input(&w.areas.calls.sound_search, type_::SMALL)
        .key("call/sound-search")
        .label(tr("Search"))
        .placeholder(tr("Search"), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(w.tap(32.0))
        .px(10.0)
        .radius(6.0)
        .fill(look.field)
        .border(1.0, look.line)
        .on_edit(|w: &mut Window| &mut w.areas.calls.sound_search)
}

/// The sounds of `group` whose names have `wanted` in them, any for "".
fn found<'a>(group: &'a SoundGroup, wanted: &str) -> Vec<&'a SoundChoice> {
    group
        .sounds
        .iter()
        .filter(|sound| wanted.is_empty() || sound.name.to_lowercase().contains(wanted))
        .collect()
}

/// A board of sounds: `title`, a note (while there is one, no sound can be
/// chosen), the groups' sounds three to a row under their names, `chosen`'s
/// action for a click on one, and with `extras` hearing it first and its
/// star.
pub fn sound_board(
    w: &Window,
    title: &str,
    groups: &[SoundGroup],
    note: Option<&str>,
    extras: bool,
    chosen: fn(&mut Window, &str),
) -> El {
    let look = &w.look;
    let mut top = col()
        .w_full()
        .gap(4.0)
        .px(14.0)
        .pt(14.0)
        .pb(4.0)
        .child(text(title).font(type_::TITLE).color(look.text));
    if let Some(note) = note {
        top = top.child(text(note).font(type_::SMALL).color(look.muted).wrap());
    }
    if groups.is_empty() {
        top = top.child(
            text(tr("Loading sounds..."))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    if groups.iter().map(|group| group.sounds.len()).sum::<usize>() >= SEARCHED {
        top = top.child(search(w).mt(6.0));
    }
    let wanted = w.areas.calls.sound_search.text.trim().to_lowercase();
    // A phone takes a sound a line, its two buttons finger wide.
    let (height, across) = if w.compact() {
        (w.tap(SOUND_ROW) + 4.0, 1)
    } else {
        (SOUND_ROW, 3)
    };
    let mut rows = col().w_full().px(10.0);
    let mut count = 0;
    for group in groups {
        let sounds = found(group, &wanted);
        if sounds.is_empty() && !wanted.is_empty() {
            continue;
        }
        rows = rows.child(
            row().w_full().h(height).items_end().pb(8.0).child(
                text(&group.name)
                    .font(type_::SMALL)
                    .color(look.muted)
                    .truncate(),
            ),
        );
        count += 1;
        for chunk in sounds.chunks(across) {
            let mut line = row().w_full().h(height).gap(6.0).items_center();
            for sound in chunk {
                let press = note.is_none();
                line = line.child(sound_button(w, sound, press, extras, chosen));
            }
            // A last row of fewer keeps its sounds as wide as the others'.
            for _ in chunk.len()..across {
                line = line.child(el().px(10.0).w(0.0).grow(1.0));
            }
            rows = rows.child(line);
            count += 1;
        }
    }
    if count == 0 && !wanted.is_empty() {
        rows = rows.child(
            row()
                .w_full()
                .h(height)
                .center()
                .child(text(tr("No results")).font(type_::SMALL).color(look.muted)),
        );
    }
    let listed = (count.max(1) as f32) * height + 10.0;
    let room = (TALLEST - 80.0).max(height);
    col().w_full().pb(10.0).child(top).child(if listed > room {
        rows.h(room).scroll(ScrollSpec {
            stick_bottom: false,
        })
    } else {
        rows
    })
}

/// A sound to play: its emoji and name, and a button to hear it first and
/// its star.
fn sound_button(
    w: &Window,
    sound: &SoundChoice,
    enabled: bool,
    extras: bool,
    chosen: fn(&mut Window, &str),
) -> El {
    let look = &w.look;
    let id = sound.id.clone();
    let mut face = row().grow(1.0).min_w(0.0).gap(8.0).items_center();
    match &sound.picture {
        Some(url) => {
            if let Some(picture) = w.icon(Some(url), 18.0, 4.0) {
                face = face.child(picture);
            } else {
                face = face.child(el().size(18.0, 18.0));
            }
        }
        None if sound.emoji.is_empty() => {}
        None => face = face.child(text(&sound.emoji).font(type_::ROW)),
    }
    face = face.child(
        text(&sound.name)
            .font(type_::ROW)
            .color(look.text)
            .grow(1.0)
            .truncate(),
    );
    let mut button = row()
        .key(format!("call/sound/{}", sound.id))
        .role("button")
        .label(&sound.name)
        .focusable(enabled)
        .w(0.0)
        .grow(1.0)
        .h(w.tap(SOUND))
        .px(10.0)
        .items_center()
        .gap(4.0)
        .radius(8.0)
        .fill(if enabled {
            look.hover
        } else {
            look.hover.alpha(0.5)
        })
        .child(face);
    if enabled {
        button = button
            .hover(look.active)
            .on_press(move |w: &mut Window| chosen(w, &id));
    }
    if extras {
        let preview = sound.id.clone();
        let star = sound.id.clone();
        let favorite = sound.favorite;
        let mut both = row().gap(4.0).items_center();
        both = both
            .child(small(
                w,
                format!("call/sound-preview/{}", sound.id),
                &icons::PLAY,
                i18n::fill(tr("Preview {}"), &[&sound.name]),
                move |w| w.dispatch(Action::Voice(Command::PreviewSound(preview.clone()))),
            ))
            .child(small(
                w,
                format!("call/sound-star/{}", sound.id),
                if favorite {
                    &icons::STAR_FILLED
                } else {
                    &icons::STAR
                },
                if favorite {
                    tr("Remove from Favorites").to_owned()
                } else {
                    tr("Add to Favorites").to_owned()
                },
                move |w| {
                    w.dispatch(Action::Voice(Command::FavoriteSound(
                        star.clone(),
                        !favorite,
                    )));
                },
            ));
        // The name has the button's width until the pointer asks for them.
        button = if w.compact() {
            button.child(both)
        } else {
            button.hover_group().child(
                both.px(4.0)
                    .items_center()
                    .radius(6.0)
                    .fill(look.active)
                    .group_opacity(0.0, 1.0)
                    .pin(None, Some(0.0), Some(4.0), Some(0.0)),
            )
        };
    }
    button
}

fn small(
    w: &Window,
    key: String,
    icon: &'static rune::Icon,
    label: String,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .size(w.tap(22.0), w.tap(22.0))
        .center()
        .radius(5.0)
        .hover(look.hover)
        .on_press(press)
        .child(icons::draw(icon, 14.0, look.secondary))
}

/// Discord's soundboard in the call: the favourites, the call's server's
/// sounds, others', Discord's own, three to a row. A click plays one for
/// everyone; the pointer on one offers hearing it first and starring it.
/// While deafened, server muted or suppressed, why none plays.
pub fn soundboard(w: &Window) -> El {
    let voice = &w.client.state().voice;
    let server_muted = voice
        .participants
        .iter()
        .any(|person| person.local && person.server_muted);
    let note = if voice.deafened {
        Some(tr("Soundboard disabled when deafened"))
    } else if server_muted {
        Some(tr("Soundboard disabled when server muted"))
    } else if voice.speaking_blocked() {
        Some(tr("Soundboard disabled when suppressed"))
    } else {
        None
    };
    let groups = voice.soundboard.as_deref().unwrap_or(&[]);
    sound_board(w, tr("Soundboard"), groups, note, true, |w, id| {
        w.dispatch(Action::Voice(Command::Soundboard(id.to_owned())));
    })
}
