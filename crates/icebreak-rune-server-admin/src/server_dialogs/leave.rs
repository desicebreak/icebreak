//! Asks before leaving a server or group DM, in red; a group's offers to
//! leave without telling its other members.

use icebreak_app_state::{Action, LeaveDialog, PlaceAction};
use icebreak_text::i18n::{self, tr};
use rune::{El, row, text};

use super::{WIDE, checkbox, frame};
use icebreak_rune_kit::{
    form,
    look::type_,
    widgets::{Kind, button},
    window::Window,
};

pub fn leave_modal(w: &Window, dialog: &LeaveDialog) -> El {
    let look = &w.look;
    let what = if dialog.group {
        tr("group")
    } else {
        tr("server")
    };
    let ready = !dialog.leaving;
    // Two texts, not one with the kind slotted in: a language may word
    // "this group" and "this server" differently.
    let ask = if dialog.group {
        tr(
            "Are you sure you want to leave {}? You won't be able to rejoin this group unless you are re-invited.",
        )
    } else {
        tr(
            "Are you sure you want to leave {}? You won't be able to rejoin this server unless you are re-invited.",
        )
    };
    let mut body = vec![form::note(look, &i18n::fill(ask, &[&dialog.name]))];
    if dialog.group {
        let mut silent = row()
            .key("leave/silent")
            .role("checkbox")
            .label(tr("Leave without notifying other members"))
            .focusable(ready)
            .w_full()
            .gap(10.0)
            .items_center()
            .child(checkbox(look, dialog.silent))
            .child(
                text(tr("Leave without notifying other members"))
                    .font(type_::ROW)
                    .color(look.secondary)
                    .grow(1.0)
                    .wrap(),
            );
        if ready {
            silent = silent.on_press(|w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::ToggleSilentLeave));
            });
        }
        body.push(silent);
    }
    if let Some(error) = &dialog.error {
        body.push(form::error(look, error));
    }
    let buttons = vec![
        button(
            look,
            "leave/cancel",
            tr("Cancel"),
            Kind::Plain,
            Some(|w| w.dispatch(Action::Place(PlaceAction::CloseLeave))),
        ),
        button(
            look,
            "leave/confirm",
            &i18n::fill(tr("Leave {}"), &[&what]),
            Kind::Danger,
            ready.then_some(|w: &mut Window| w.dispatch(Action::Place(PlaceAction::Leave))),
        ),
    ];
    frame(
        w,
        "leave/",
        WIDE,
        &i18n::fill(tr("Leave '{}'"), &[&dialog.name]),
        |w| w.dispatch(Action::Place(PlaceAction::CloseLeave)),
        body,
        buttons,
    )
}
