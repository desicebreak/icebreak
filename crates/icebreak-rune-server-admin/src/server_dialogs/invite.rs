//! The invite to a server or channel: the friends it can go to, the link with
//! Copy, how long it lasts and how often it works, and, once asked for, the
//! choices for a new one.

use icebreak_app_state::{Action, INVITE_AGES, INVITE_USES, InviteDialog, PlaceAction};
use icebreak_text::i18n::{self, later, tr};
use rune::{El, row, text};

use super::{WIDE, choices, frame, invite_friends};
use icebreak_rune_kit::{
    form,
    look::type_,
    widgets::{Kind, button},
    window::Window,
};

/// The choices for a new invite link, as Discord's dialog words them, in
/// the order of `INVITE_AGES` and `INVITE_USES`.
const AGES: [&str; 7] = [
    later("30 min"),
    later("1 hr"),
    later("6 hr"),
    later("12 hr"),
    later("1 day"),
    later("7 days"),
    later("Never"),
];
const USES: [&str; 7] = [later("No limit"), "1", "5", "10", "25", "50", "100"];

pub fn invite_modal(w: &Window, dialog: &InviteDialog) -> El {
    let look = &w.look;
    let ui = &w.areas.servers;
    let place = if dialog.voice {
        dialog.channel.clone()
    } else {
        format!("#{}", dialog.channel)
    };
    let link = dialog.link.as_deref().unwrap_or_default();
    let copied = !link.is_empty() && ui.invite_copied.as_deref() == Some(link);
    let shown = if dialog.making {
        text(tr("Making a link..."))
            .font(type_::ROW)
            .color(look.muted)
    } else {
        text(link.to_owned())
            .font(type_::ROW)
            .color(look.text)
            .selectable(true)
    };
    let copy_text = if copied { tr("Copied") } else { tr("Copy") };
    let mut copy = row()
        .key("invite/copy")
        .role("button")
        .label(copy_text)
        .focusable(!link.is_empty())
        .h(30.0)
        .px(12.0)
        .center()
        .radius(6.0)
        .fill(if copied { look.raised } else { look.accent })
        .child(text(copy_text).font(type_::SMALL).color(if copied {
            look.text
        } else {
            look.on_accent
        }));
    if !link.is_empty() {
        let link = link.to_owned();
        copy = copy.on_press(move |w: &mut Window, tx: &mut rune::Tx| {
            tx.copy(link.clone());
            w.areas.servers.invite_copied = Some(link.clone());
        });
    }
    let link_box = row()
        .key("invite/link")
        .w_full()
        .h(44.0)
        .pl(12.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .fill(look.field)
        .child(row().grow(1.0).min_w(0.0).child(shown.truncate()))
        .child(copy.mr(4.0));
    let mut body = vec![form::note(
        look,
        &i18n::fill(tr("They'll land in {}."), &[&place]),
    )];
    body.extend(invite_friends::list(w, dialog));
    body.extend([form::heading(look, tr("INVITE LINK")), link_box]);
    let editing = ui.invite_edit;
    if dialog.link.is_some() {
        let says = i18n::fill(
            tr("This link {0}{1}."),
            &[&lasts(dialog.max_age), &works(dialog.max_uses)],
        );
        let mut line = row()
            .w_full()
            .gap(6.0)
            .flex_wrap()
            .child(text(says).font(type_::SMALL).color(look.muted));
        if !editing {
            line = line.child(
                row()
                    .key("invite/edit")
                    .role("button")
                    .label(tr("Edit invite link"))
                    .focusable(true)
                    .on_press(|w: &mut Window| w.areas.servers.invite_edit = true)
                    .child(
                        text(tr("Edit invite link"))
                            .font(type_::SMALL)
                            .color(look.link()),
                    ),
            );
        }
        body.push(line);
    }
    if let Some(error) = &dialog.error {
        body.push(form::error(look, error));
    }
    // The choices for another link show once asked for, or when none was made.
    let editing = editing || (dialog.link.is_none() && !dialog.making);
    if editing {
        let ages = AGES.map(tr);
        let uses = USES.map(tr);
        body.extend([
            form::heading(look, tr("EXPIRE AFTER")),
            choices(look, "invite/age", &ages, ui.invite_age, |w, index| {
                w.areas.servers.invite_age = index;
            }),
            form::heading(look, tr("MAX NUMBER OF USES")),
            choices(look, "invite/uses", &uses, ui.invite_uses, |w, index| {
                w.areas.servers.invite_uses = index;
            }),
        ]);
    }
    let mut buttons = vec![button(
        look,
        "invite/done",
        tr("Done"),
        Kind::Plain,
        Some(|w| w.dispatch(Action::Place(PlaceAction::CloseInvite))),
    )];
    if editing {
        buttons.push(button(
            look,
            "invite/remake",
            tr("Generate a new link"),
            Kind::Primary,
            (!dialog.making).then_some(|w: &mut Window| {
                let ui = &w.areas.servers;
                let action = Action::Place(PlaceAction::MakeInvite {
                    max_age: INVITE_AGES[ui.invite_age.min(INVITE_AGES.len() - 1)],
                    max_uses: INVITE_USES[ui.invite_uses.min(INVITE_USES.len() - 1)],
                });
                w.dispatch(action);
            }),
        ));
    }
    frame(
        w,
        "invite/",
        WIDE,
        &i18n::fill(tr("Invite friends to {}"), &[&dialog.server]),
        |w| w.dispatch(Action::Place(PlaceAction::CloseInvite)),
        body,
        buttons,
    )
}

/// How long an invite link lasts, as the dialog says it.
pub(super) fn lasts(age: u32) -> String {
    match age {
        0 => tr("never expires").to_owned(),
        1800 => tr("expires in 30 minutes").to_owned(),
        3600 => tr("expires in an hour").to_owned(),
        86_400 => tr("expires in a day").to_owned(),
        age if age % 86_400 == 0 => i18n::trn(
            "expires in {n} day",
            "expires in {n} days",
            (age / 86_400) as usize,
        ),
        age => i18n::trn(
            "expires in {n} hour",
            "expires in {n} hours",
            (age / 3600) as usize,
        ),
    }
}

/// How often it works, after how long it lasts.
pub(super) fn works(uses: u32) -> String {
    match uses {
        0 => String::new(),
        1 => tr(" and works once").to_owned(),
        uses => i18n::trn(" and works {n} time", " and works {n} times", uses as usize),
    }
}
