//! The chosen entry of Audit Log in full: who, what and when, the reason,
//! each change with its value before and after, and the ids to copy.

use icebreak_app_state::{AuditInput, AuditLine, AuditLogPage, AuditRow, AuditSpan};
use icebreak_rune_kit::{
    icons,
    look::type_,
    widgets::{Kind, avatar, small_button},
    window::Window,
};
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{El, col, el, row, text};

use super::{action_name, entries, kind_colour, when, words};
use crate::server_settings::{audit, panes};

pub fn details(w: &Window, page: &AuditLogPage) -> El {
    let Some(entry) = page.chosen() else {
        return el();
    };
    let look = &w.look;
    let now = clock::now_ms() / 1000;
    let actor = page.actor(entry);
    let user = actor.map(|(_, user)| user);
    let full = when(w, entry.start, entry.end, |seconds, twelve_hour| {
        format!(
            "{}, {}",
            icebreak_rune_kit::times::day(seconds),
            clock::time_on(seconds, twelve_hour)
        )
    });
    let head = row()
        .w_full()
        .gap(14.0)
        .items_center()
        .child(avatar(
            w,
            user.map(|user| user.avatar.as_str())
                .filter(|url| !url.is_empty()),
            user.map_or("", |user| user.name.as_str()),
            48.0,
            None,
            look.chat,
        ))
        .child(
            words(w, &entry.title, look.secondary, now)
                .font(type_::TITLE)
                .wrap()
                .grow(1.0)
                .w(0.0),
        );
    let mut facts = row()
        .w_full()
        .flex_wrap()
        .gap(16.0)
        .child(panes::fact(look, tr("Action"), action_name(entry.action)))
        .child(panes::fact(look, tr("When"), full));
    if !entry.about.is_empty() {
        facts = facts.child(panes::fact(look, tr("Target"), &*entry.about));
    }
    if entry.entries > 1 {
        facts = facts.child(panes::fact(
            look,
            tr("Grouped"),
            entries(u32::from(entry.entries)),
        ));
    }
    let mut parts = col()
        .w_full()
        .padding(20.0)
        .gap(22.0)
        .child(head)
        .child(facts);
    let reasons: Vec<String> = entry
        .lines
        .iter()
        .filter(|line| line.reason)
        .map(said)
        .collect();
    parts = parts.child(
        col()
            .w_full()
            .gap(8.0)
            .child(panes::heading(look, tr("Reason")))
            .child(if reasons.is_empty() {
                panes::reason(look, tr("No reason provided"), false)
            } else {
                panes::reason(look, &reasons.join("\n"), true)
            }),
    );
    let changes: Vec<&AuditLine> = entry.lines.iter().filter(|line| !line.reason).collect();
    if !changes.is_empty() {
        let mut list = col()
            .w_full()
            .gap(14.0)
            .child(panes::heading(look, tr("Changes")));
        for (number, line) in changes.into_iter().enumerate() {
            list = list.child(change(w, entry, number, line, now));
        }
        parts = parts.child(list);
    }
    parts
        .child(narrowing(w, page, entry))
        .child(ids(w, page, entry))
}

/// A reason's own words, without "With reason".
fn said(line: &AuditLine) -> String {
    line.words
        .spans()
        .filter_map(|piece| match piece {
            AuditSpan::Bold(part) => Some(part),
            _ => None,
        })
        .collect()
}

/// A change: Discord's sentence, its value before and after where it has
/// both, and what it lists.
fn change(w: &Window, entry: &AuditRow, number: usize, line: &AuditLine, now: u64) -> El {
    let look = &w.look;
    let mut told = col()
        .grow(1.0)
        .w(0.0)
        .gap(8.0)
        .child(words(w, &line.words, look.secondary, now).wrap().w_full());
    if let Some(sides) = &line.sides {
        let side = |label: &str, value: &str, ink| {
            col()
                .grow(1.0)
                .w(0.0)
                .padding(10.0)
                .gap(3.0)
                .radius(8.0)
                .fill(look.raised)
                .child(
                    text(label.to_owned())
                        .font(type_::SMALL)
                        .color(look.secondary),
                )
                .child(
                    text(value.to_owned())
                        .font(type_::ROW)
                        .color(ink)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
        };
        told = told.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(side(tr("Before"), &sides.was, look.secondary))
                .child(icons::draw(&icons::ARROW_RIGHT, 16.0, look.secondary))
                .child(side(tr("After"), &sides.now, look.text)),
        );
    }
    if !line.items.is_empty() {
        told = told.child(
            row()
                .w_full()
                .flex_wrap()
                .gap(6.0)
                .children(line.items.iter().map(|item| {
                    row()
                        .px(8.0)
                        .py(4.0)
                        .radius(6.0)
                        .fill(look.raised)
                        .child(text(item.clone()).font(type_::CONTEXT).color(look.text))
                })),
        );
    }
    row()
        .w_full()
        .gap(8.0)
        .items_start()
        .child(
            text(format!("{:02}", number + 1))
                .font(type_::NAME)
                .color(kind_colour(look, entry.kind)),
        )
        .child(told)
}

/// The filters this entry would be found with.
fn narrowing(w: &Window, page: &AuditLogPage, entry: &AuditRow) -> El {
    let look = &w.look;
    let mut buttons = row().w_full().flex_wrap().gap(8.0);
    if let Some((id, user)) = page.actor(entry)
        && page.user.is_none()
    {
        let id = id.clone();
        buttons = buttons.child(small_button(
            look,
            "server-settings/audit-only-user",
            i18n::fill(tr("Only {}"), &[&user.name]),
            Kind::Plain,
            move |w| w.dispatch(audit(AuditInput::User(Some(id.clone())))),
        ));
    }
    if page.action.is_none() {
        let action = entry.action;
        buttons = buttons.child(small_button(
            look,
            "server-settings/audit-only-action",
            i18n::fill(tr("Only {}"), &[&action_name(action)]),
            Kind::Plain,
            move |w| w.dispatch(audit(AuditInput::Action(Some(action)))),
        ));
    }
    buttons
}

fn ids(w: &Window, page: &AuditLogPage, entry: &AuditRow) -> El {
    let look = &w.look;
    let id = entry.id.to_string();
    let known = [
        (
            "user",
            tr("User ID"),
            page.actor(entry).map(|(id, _)| id.as_str()),
        ),
        ("target", tr("Target ID"), entry.target.as_deref()),
        ("channel", tr("Channel ID"), entry.channel.as_deref()),
        ("entry", tr("Entry ID"), Some(id.as_str())),
    ];
    let shown = known.into_iter().filter_map(|(key, label, id)| {
        let id = id.filter(|id| !id.is_empty())?;
        let key = format!("server-settings/audit-copy/{key}");
        Some(panes::id(look, &key, label, id))
    });
    row().w_full().flex_wrap().gap(16.0).children(shown)
}
