//! Audit Log, with Discord's words and colours: who did what, newest first,
//! filtered by user and action, a row opening its numbered lines, older
//! entries loading at the list's end.

use icebreak_app_state::{
    AUDIT_ACTIONS, Action, AuditInput, AuditKind, AuditLogPage, AuditSpan, AuditWords,
    SettingsAction,
};
use icebreak_rune_kit::icons;
use icebreak_text::{clock, i18n::tr};
use rune::{El, Span, col, el, rich, row, text};

use super::{
    Drop, audit,
    moderation::{GREEN, empty},
};
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    widgets::{Kind, avatar, small_button},
    window::Window,
};

/// Audit Log: who did what, filtered by user and action, with Load More.
pub fn audit_log(w: &Window, page: &AuditLogPage) -> El {
    let look = &w.look;
    // Discord's client ignores a filter while it's fetching.
    let fetching = page.fetching();
    let users = std::iter::once(tr("All Users").to_owned())
        .chain(page.actors.iter().map(|(_, user)| user.name.clone()))
        .collect();
    let user = page
        .user
        .as_ref()
        .and_then(|chosen| page.actors.iter().position(|(id, _)| id == chosen))
        .map_or(0, |index| index + 1);
    let by_user = form::dropdown(
        w,
        Drop::AuditUser,
        users,
        user,
        std::iter::once(None)
            .chain(page.actors.iter().map(|(id, _)| Some(id.clone())))
            .map(|id| {
                form::act(AuditInput::User(id), |value| {
                    Action::Settings(SettingsAction::AuditLog(value))
                })
            })
            .collect(),
        !fetching,
    );
    let actions = std::iter::once(tr("All Actions").to_owned())
        .chain(AUDIT_ACTIONS.iter().map(|(_, name)| tr(name).to_owned()))
        .collect();
    let chosen = page
        .action
        .and_then(|chosen| {
            AUDIT_ACTIONS
                .iter()
                .position(|(number, _)| *number == chosen)
        })
        .map_or(0, |index| index + 1);
    let by_action = form::dropdown(
        w,
        Drop::AuditAction,
        actions,
        chosen,
        std::iter::once(None)
            .chain(AUDIT_ACTIONS.iter().map(|(number, _)| Some(*number)))
            .map(|number| {
                form::act(AuditInput::Action(number), |value| {
                    Action::Settings(SettingsAction::AuditLog(value))
                })
            })
            .collect(),
        !fetching,
    );
    let filter = |label: &str, dropdown: El| {
        let filter = col().gap(4.0);
        if w.compact() {
            filter.grow(1.0).w(0.0)
        } else {
            filter.w(220.0)
        }
        .child(form::heading(look, label))
        .child(dropdown)
    };
    let mut parts = col().w_full().gap(14.0).child(
        row()
            .w_full()
            .gap(12.0)
            .child(filter(tr("Filter by User"), by_user))
            .child(filter(tr("Filter by Action"), by_action)),
    );
    if page.rows.is_empty() && fetching {
        return parts.child(form::note(look, tr("Loading...")));
    }
    if page.rows.is_empty() {
        let (title, words) = if page.failed {
            (
                tr("This is Awkward"),
                tr("We broke something. Come back later."),
            )
        } else {
            (
                tr("No Logs Yet"),
                tr("Once moderators begin moderating, you can moderate the moderation here."),
            )
        };
        return parts.child(empty(look, title, words));
    }
    let now = clock::now_ms() / 1000;
    let mut list = col().key("server-settings/audit").w_full().gap(8.0);
    for index in 0..page.rows.len() {
        list = list.child(audit_row(w, page, index, now));
    }
    parts = parts.child(list);
    if page.older {
        parts = parts.child(small_button(
            look,
            "server-settings/audit-more",
            if fetching {
                tr("Loading...")
            } else {
                tr("Load More")
            },
            Kind::Plain,
            move |w| {
                if !fetching {
                    w.dispatch(audit(AuditInput::More));
                }
            },
        ));
    }
    parts
}

/// An entry: who did it, what, when, and its numbered lines when open.
fn audit_row(w: &Window, page: &AuditLogPage, index: usize, now: u64) -> El {
    let look = &w.look;
    let entry = &page.rows[index];
    let when = |seconds: u64| clock::calendar(seconds, now, false);
    let (start, end) = (when(entry.start), when(entry.end));
    // A row of several entries gives when the first and the last were, as
    // Discord's does.
    let time = if start == end {
        start
    } else {
        format!("{start}—{end}")
    };
    let actor = entry
        .actor
        .and_then(|at| page.actors.get(at as usize))
        .map(|(_, user)| user);
    let expandable = !entry.lines.is_empty();
    let open = page.open == Some(index);
    let face = actor
        .map(|user| user.avatar.as_str())
        .filter(|url| !url.is_empty());
    let mut head = row()
        .key(format!("server-settings/audit/{index}"))
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .child(avatar(
            w,
            face,
            actor.map_or("", |user| user.name.as_str()),
            36.0,
            None,
            look.chat,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(words(look, &entry.title, look.secondary, now).w_full())
                .child(text(time).font(type_::SMALL).color(look.muted)),
        );
    if expandable {
        head = head
            .role("button")
            .label(tr("Audit Log"))
            .focusable(true)
            .hover(look.hover)
            .on_press(move |w: &mut Window| w.dispatch(audit(AuditInput::Toggle(index))))
            .child(
                rune::icon(
                    if open {
                        &icons::CHEVRON_DOWN
                    } else {
                        &icons::CHEVRON_RIGHT
                    },
                    16.0,
                )
                .color(look.muted),
            );
    }
    let mut card = col().w_full().radius(8.0).fill(look.raised).child(head);
    if open {
        let colour = match entry.kind {
            AuditKind::Create => rgb(GREEN),
            AuditKind::Delete => look.danger,
            AuditKind::Update => look.accent,
        };
        let mut lines = col().w_full().gap(4.0).padding(12.0);
        for (number, line) in entry.lines.iter().enumerate() {
            lines = lines.child(
                row()
                    .w_full()
                    .gap(6.0)
                    .child(
                        text(format!("{:02}—", number + 1))
                            .font(type_::NAME)
                            .color(colour),
                    )
                    .child(
                        words(look, &line.words, look.secondary, now)
                            .grow(1.0)
                            .min_w(0.0),
                    ),
            );
            for item in &line.items {
                lines = lines.child(
                    text(item.clone())
                        .font(type_::SMALL)
                        .color(look.muted)
                        .pl(32.0),
                );
            }
        }
        card = card
            .child(el().w_full().h(1.0).fill(look.line))
            .child(lines);
    }
    card
}

/// A sentence of Audit Log's in `ink`, its names and times in bold in the
/// text's ink.
fn words(look: &Look, sentence: &AuditWords, ink: rune::Color, now: u64) -> El {
    let mut whole = String::new();
    let mut spans = Vec::new();
    for piece in sentence.spans() {
        let (part, bold) = match piece {
            AuditSpan::Text(part) => (part.to_owned(), false),
            AuditSpan::Bold("") => continue,
            AuditSpan::Bold(part) => (part.to_owned(), true),
            AuditSpan::Time(seconds) => (clock::calendar(seconds, now, false), true),
        };
        if bold {
            spans.push(
                Span::new(whole.len(), whole.len() + part.len())
                    .bold()
                    .color(look.text),
            );
        }
        whole.push_str(&part);
    }
    rich(whole, spans).font(type_::ROW).color(ink).wrap()
}
