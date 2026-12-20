//! The custom status's dialog: an emoji, words, and when it clears.

use icebreak_core::{
    application::{Action, ClearAfter},
    i18n::{later, tr},
};
use rune::{El, TextEdit, row, text};

use crate::{
    look::type_,
    view::{
        kit::{Kind, button},
        profile_kit::{choices, modal, panel},
        server_settings::form,
    },
    window::Window,
};

/// What Clear After offers, as minutes where it's a time.
const CLEAR: [&str; 5] = [
    later("Never"),
    later("30 min"),
    later("1 hour"),
    later("4 hours"),
    later("Today"),
];

/// What the dialog holds while it's open: the core keeps only its saving.
pub struct Draft {
    /// A Unicode emoji, or a custom one's `name:id`.
    pub emoji: Option<String>,
    pub clear: usize,
}

/// Takes in the core's dialog: opening it starts from the status there is,
/// and closing it drops the draft. True when it changed.
pub fn sync(w: &mut Window) -> bool {
    let open = w.client.state().status_editor.is_some();
    match (open, w.areas.profile.status.is_some()) {
        (true, false) => {
            let current = w.client.state().custom_status.as_ref();
            w.areas.profile.status_text = TextEdit::new(
                current
                    .map(|status| status.text.clone())
                    .unwrap_or_default(),
            );
            let draft = Draft {
                emoji: current.and_then(|status| match (&status.emoji, &status.emoji_id) {
                    (Some(name), Some(id)) => Some(format!("{name}:{id}")),
                    (Some(emoji), None) => Some(emoji.clone()),
                    _ => None,
                }),
                clear: 0,
            };
            w.areas.profile.status = Some(draft);
            true
        }
        (false, true) => {
            w.areas.profile.status = None;
            true
        }
        _ => false,
    }
}

fn save(w: &mut Window) {
    let Some(draft) = &w.areas.profile.status else {
        return;
    };
    let action = Action::SetCustomStatus {
        emoji: draft.emoji.clone(),
        text: w.areas.profile.status_text.text.clone(),
        clear_after: match draft.clear {
            1 => ClearAfter::Minutes(30),
            2 => ClearAfter::Minutes(60),
            3 => ClearAfter::Minutes(240),
            4 => ClearAfter::Today,
            _ => ClearAfter::Never,
        },
    };
    w.dispatch(action);
}

fn cancel(w: &mut Window) {
    w.dispatch(Action::CloseStatusEditor);
}

/// Escape cancels the dialog.
pub fn escape(w: &mut Window) -> bool {
    if w.client.state().status_editor.is_some() {
        cancel(w);
        true
    } else {
        false
    }
}

pub fn dialog(w: &Window) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    let editor = state.status_editor.as_ref()?;
    let draft = w.areas.profile.status.as_ref()?;
    let mut field = row().w_full().gap(8.0).items_center();
    if let Some(emoji) = &draft.emoji {
        field = field.child(
            row()
                .key("status/emoji")
                .role("button")
                .label(tr("Remove"))
                .focusable(true)
                .size(40.0, 40.0)
                .center()
                .radius(6.0)
                .fill(look.field)
                .hover(look.hover)
                .on_press(|w: &mut Window| {
                    if let Some(draft) = &mut w.areas.profile.status {
                        draft.emoji = None;
                    }
                })
                .child(
                    text(emoji.split(':').next().unwrap_or_default().to_owned())
                        .font(type_::TITLE)
                        .color(look.text),
                ),
        );
    }
    field = field.child(
        form::field(
            look,
            &w.areas.profile.status_text,
            "status/text",
            tr("What's happening?"),
            tr("What's happening?"),
            |w| &mut w.areas.profile.status_text,
        )
        .grow(1.0)
        .on_submit(|w: &mut Window, _| save(w)),
    );
    let labels = CLEAR.map(tr);
    let mut parts = vec![
        field,
        text(tr("CLEAR AFTER"))
            .font(type_::HEADING)
            .color(look.muted),
        choices(look, "status/clear", &labels, draft.clear, |w, index| {
            if let Some(draft) = &mut w.areas.profile.status {
                draft.clear = index;
            }
        }),
    ];
    if let Some(error) = &editor.error {
        parts.push(form::error(look, error));
    }
    let mut foot = row().w_full().gap(8.0).items_center();
    if state.custom_status.is_some() {
        foot = foot.child(button(
            look,
            "status/clear-status",
            tr("Clear status"),
            Kind::Plain,
            (!editor.saving).then_some(
                (|w: &mut Window| w.dispatch(Action::ClearCustomStatus)) as fn(&mut Window),
            ),
        ));
    }
    foot = foot
        .child(rune::el().grow(1.0))
        .child(button(
            look,
            "status/cancel",
            tr("Cancel"),
            Kind::Plain,
            Some(cancel),
        ))
        .child(button(
            look,
            "status/save",
            if editor.saving {
                tr("Saving...")
            } else {
                tr("Save")
            },
            Kind::Primary,
            (!editor.saving).then_some(save as fn(&mut Window)),
        ));
    parts.push(foot);
    Some(modal(
        "status/dialog",
        460.0,
        panel(
            look,
            tr("Set a custom status"),
            "status/close",
            cancel,
            parts,
        ),
        cancel,
    ))
}
