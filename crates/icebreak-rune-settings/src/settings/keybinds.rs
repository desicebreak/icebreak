//! User Settings' Keybinds page, and push to talk's key on Voice & Video:
//! each keybind's action, its keys (recorded by pressing them, which
//! `keybinds/record.rs` takes), whether it's on, and where keybinds work
//! as the desktop said.

use crate::keybinds::WindowKeybinds;
use crate::keybinds::record::WindowKeybindsRecord;
use std::sync::LazyLock;

use icebreak_protocol::keybinds::{Action, Binding};
use icebreak_text::i18n::tr;
use rune::{El, col, row, text};

use super::form;
use crate::keybinds::Target;
use icebreak_rune_kit::{
    look::{Look, type_},
    segments::{self, Segment},
    widgets::{Kind, small_button},
    window::Window,
};

/// The keys of `target` and the button that records them: what was
/// pressed so far while recording.
pub(super) fn keys_row(w: &Window, target: Target, keys: Option<String>) -> El {
    let look = &w.look;
    let recording = w
        .keybinds
        .recording
        .as_ref()
        .filter(|recording| recording.target == target);
    let key = match target {
        Target::Talk => "settings/keybind/talk".to_owned(),
        Target::Binding(id) => format!("settings/keybind/{id}"),
    };
    let empty = keys.is_none();
    let shown = match recording {
        Some(recording) if recording.shown().is_empty() => tr("Press a key...").to_owned(),
        Some(recording) => recording.shown(),
        // The Keybinds page capitalises it; Voice & Video's push to talk does not.
        None => keys.unwrap_or_else(|| {
            if target == Target::Talk {
                tr("No keybind set")
            } else {
                tr("No Keybind Set")
            }
            .to_owned()
        }),
    };
    let recorded = recording.is_some();
    // A custom keybind's row is compact: Record and
    // Stop; push to talk's says what it records.
    let compact = matches!(target, Target::Binding(_));
    let label = if recorded && compact {
        tr("Stop")
    } else if recorded {
        tr("Stop recording")
    } else if compact {
        tr("Record")
    } else if empty {
        tr("Record keybind")
    } else {
        tr("Edit keybind")
    };
    row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(
            text(shown)
                .font(type_::ROW)
                .color(if recording.is_some() {
                    look.accent
                } else {
                    look.text
                })
                .grow(1.0),
        )
        .child(small_button(
            look,
            format!("{key}/record"),
            label,
            if recorded { Kind::Danger } else { Kind::Plain },
            move |w: &mut Window| w.record((!recorded).then_some(target)),
        ))
}

/// The window's own shortcuts as the shared keymap lists them: the list's
/// own first, then each group's.
#[derive(serde::Deserialize)]
struct Keymap {
    help: (String, String),
    groups: Vec<Group>,
}

#[derive(serde::Deserialize)]
struct Group {
    heading: String,
    description: Option<String>,
    shortcuts: Vec<(String, String)>,
}

static DEFAULTS: LazyLock<Keymap> = LazyLock::new(|| {
    toml::from_str(include_str!("../../../../assets/keybinds/default.toml"))
        .expect("assets/keybinds/default.toml holds the built-in keymap")
});

pub(super) fn keybinds_page(w: &Window) -> El {
    let look = &w.look;
    let note = w
        .keybinds
        .status
        .as_ref()
        .map(|status| status.page_note())
        .filter(|note| !note.is_empty())
        .unwrap_or_else(|| {
            tr("Keybinds mute, deafen or talk from any app. Add one, choose what it does, and record its keys.")
                .to_owned()
        });
    let add = small_button(
        look,
        "settings/keybind/add",
        tr("Add a Keybind"),
        Kind::Plain,
        |w: &mut Window| {
            w.prefs.add_keybind();
        },
    );
    let mut custom = col().w_full().gap(8.0).child(
        row()
            .w_full()
            .items_center()
            .child(
                text(tr("Custom keybinds"))
                    .font(type_::CARD)
                    .color(look.text)
                    .grow(1.0),
            )
            .child(add),
    );
    custom = custom.child(form::note_flush(w, note));
    let mut bindings = w
        .prefs
        .voice
        .keybinds
        .iter()
        .filter(|b| b.plugin.is_none())
        .peekable();
    if bindings.peek().is_none() {
        custom = custom.child(form::note_flush(
            w,
            tr("You haven't added any custom keybinds yet."),
        ));
    }
    for binding in bindings {
        custom = custom.child(binding_card(w, binding));
    }
    let defaults = &*DEFAULTS;
    let mut page = col().w_full().gap(14.0).child(custom).child(form::titled(
        w,
        tr("Default keybinds"),
        vec![shortcut(w, &defaults.help.0, &defaults.help.1)],
    ));
    for group in &defaults.groups {
        let mut rows = Vec::new();
        if let Some(description) = &group.description {
            rows.push(form::note(w, description.as_str()));
        }
        rows.extend(
            group
                .shortcuts
                .iter()
                .map(|(label, keys)| shortcut(w, label, keys)),
        );
        page = page.child(form::titled(w, &group.heading, rows));
    }
    page
}

/// A shortcut's row: its name and its keys as keycaps, with a plain word
/// between keys that do the same.
fn shortcut(w: &Window, label: &str, keys: &str) -> El {
    let look = &w.look;
    let word = |word: &str| {
        text(word.to_owned())
            .font(type_::SMALL)
            .color(look.muted)
            .px(2.0)
    };
    let mut caps = row().gap(4.0).items_center();
    for (at, keys) in keys.split(" or ").enumerate() {
        if at > 0 {
            caps = caps.child(word(tr("or")));
        }
        for pressed in keys.split(" + ") {
            for (at, key) in pressed.split(" / ").enumerate() {
                if at > 0 {
                    caps = caps.child(word("/"));
                }
                caps = caps.child(keycap(look, key));
            }
        }
    }
    row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(10.0)
        .items_center()
        .child(
            text(label)
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .wrap(),
        )
        .child(caps)
}

fn binding_card(w: &Window, binding: &Binding) -> El {
    let look = &w.look;
    let id = binding.id;
    let actions = segments::bar(
        w,
        Action::OFFERED.into_iter().map(|action| {
            Segment::new(
                format!("settings/keybind/{id}/{action:?}"),
                tr(action.label()),
                binding.action == action,
            )
        }),
        move |w, at| {
            w.prefs
                .change_keybind(id, |binding| binding.action = Action::OFFERED[at]);
            w.watch_keybinds();
        },
    );
    col()
        .key(format!("settings/keybind/{id}"))
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(8.0)
        .fill(look.raised)
        .child(actions)
        .child(
            text(tr(binding.action.description()))
                .font(type_::SMALL)
                .color(look.muted)
                .w_full()
                .wrap(),
        )
        .child(keys_row(
            w,
            Target::Binding(id),
            binding.keys.as_ref().map(|keys| keys.name()),
        ))
        .child(form::toggle_row(
            w,
            &format!("settings/keybind/{id}/enabled"),
            tr("Enabled"),
            "",
            binding.enabled,
            move |w: &mut Window| {
                w.prefs
                    .change_keybind(id, |binding| binding.enabled = !binding.enabled);
                w.watch_keybinds();
            },
        ))
        .child(small_button(
            look,
            format!("settings/keybind/{id}/remove"),
            tr("Remove Keybind"),
            Kind::Plain,
            move |w: &mut Window| {
                if w.keybinds
                    .recording
                    .as_ref()
                    .is_some_and(|r| r.target == Target::Binding(id))
                {
                    w.record(None);
                }
                w.prefs.remove_keybind(id);
                w.watch_keybinds();
            },
        ))
}

fn keycap(look: &Look, key: &str) -> El {
    let cap = match key {
        "Up" => "↑".to_owned(),
        "Down" => "↓".to_owned(),
        "Left" => "←".to_owned(),
        "Right" => "→".to_owned(),
        _ => key.to_uppercase(),
    };
    row()
        .h(22.0)
        .min_w(22.0)
        .px(6.0)
        .center()
        .radius(4.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(text(cap).font(type_::SMALL).color(look.text))
}
