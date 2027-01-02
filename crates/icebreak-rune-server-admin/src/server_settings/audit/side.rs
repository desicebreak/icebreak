//! What Audit Log's loaded entries come to: how many a day, who did how
//! much and which kinds of action, each person and action a filter. It says
//! which entries each part counts, as only those loaded are.

use icebreak_app_state::{AuditDay, AuditInput, AuditLogPage};
use icebreak_rune_kit::{icons, look::type_, widgets::avatar, window::Window};
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{El, Transition, col, el, row, text};

use super::{action_icon, action_name, by_action, day_name, entries, list};
use crate::server_settings::{audit, panes};

/// The pane's padding, and the room between its two columns.
pub const PADDING: f32 = 16.0;
/// How tall the chart's tallest day is, and how wide a day is at most.
const CHART: f32 = 88.0;
const WIDEST: f32 = 32.0;

pub fn side(w: &Window, page: &AuditLogPage, two: bool) -> El {
    let actions = actions(w, page);
    let first = col()
        .gap(24.0)
        .child(activity(w, page))
        .child(people(w, page));
    if two {
        return row()
            .w_full()
            .padding(PADDING)
            .gap(PADDING)
            .items_start()
            .child(first.grow(1.0).w(0.0))
            .child(actions.grow(1.0).w(0.0));
    }
    col()
        .w_full()
        .padding(PADDING)
        .gap(24.0)
        .child(first.w_full())
        .child(actions.w_full())
}

/// A part's title over what it counts.
fn titled(w: &Window, title: &str, counts: String) -> El {
    let look = &w.look;
    col()
        .w_full()
        .gap(2.0)
        .child(panes::heading(look, title))
        .child(
            text(counts)
                .font(type_::SMALL)
                .color(look.secondary)
                .w_full()
                .wrap(),
        )
}

/// Entries a day as bars, over the days the list covers; a day scrolls the
/// list to it.
fn activity(w: &Window, page: &AuditLogPage) -> El {
    let look = &w.look;
    let now = clock::now_ms() / 1000;
    let count: u32 = page.days.iter().map(|day| day.entries).sum();
    let mut part = col().w_full().gap(10.0).child(titled(
        w,
        tr("Activity per day"),
        i18n::fill(tr("The {} in the list"), &[&entries(count)]),
    ));
    let (Some(first), Some(last)) = (page.days.first(), page.days.last()) else {
        return part;
    };
    let most = page.days.iter().map(|day| day.entries).max().unwrap_or(1);
    let bar = |day: &AuditDay| {
        let AuditDay { at, entries: count } = *day;
        let high = if count == 0 {
            2.0
        } else {
            (CHART * count as f32 / most.max(1) as f32).max(4.0)
        };
        let said = format!("{}: {}", day_name(at, now), entries(count));
        let bar = col()
            .key(format!("server-settings/audit-chart/{at}"))
            .label(said.as_str())
            .help(said)
            .grow(1.0)
            .w(0.0)
            .max_w(WIDEST)
            .h(CHART)
            .justify_end()
            .child(el().w_full().h(high).radius(2.0).fill(if count == 0 {
                look.line
            } else {
                look.accent
            }));
        if count == 0 {
            return bar;
        }
        bar.role("button")
            .on_press(move |_: &mut Window, tx: &mut rune::Tx| {
                tx.scroll_key_to(list::day_key(at), 0.0);
            })
    };
    let end = |words: String| text(words).font(type_::SMALL).color(look.secondary);
    part = part.child(
        row()
            .w_full()
            .h(CHART)
            .gap(3.0)
            .child_exit(Transition::none())
            .children(page.days.iter().map(bar)),
    );
    let mut days = row()
        .w_full()
        .gap(8.0)
        .child(end(day_name(first.at, now)).grow(1.0));
    if first.at != last.at {
        days = days.child(end(day_name(last.at, now)));
    }
    part.child(days).child(
        text(i18n::fill(tr("Most in a day: {}"), &[&most]))
            .font(type_::SMALL)
            .color(look.secondary),
    )
}

/// What the lists of people and actions count.
fn counted(page: &AuditLogPage) -> String {
    let now = clock::now_ms() / 1000;
    let summary = &page.summary;
    let (from, to) = (day_name(summary.from, now), day_name(summary.to, now));
    let days = if from == to {
        from
    } else {
        format!("{from} – {to}")
    };
    i18n::fill(
        tr("In the newest {0} loaded, {1}"),
        &[&entries(summary.entries), &days],
    )
}

/// A person or action, how much of the whole it is, and whether it filters.
struct Share<'a> {
    key: String,
    picture: El,
    name: &'a str,
    count: u32,
    most: u32,
    chosen: bool,
    press: AuditInput,
}

fn share(w: &Window, share: Share<'_>) -> El {
    let look = &w.look;
    let Share {
        key,
        picture,
        name,
        count,
        most,
        chosen,
        press,
    } = share;
    let part = (count as f32 / most.max(1) as f32).clamp(0.0, 1.0);
    let mut row_ = row()
        .key(key)
        .role("button")
        .label(format!("{name}, {}", entries(count)))
        .checked(chosen)
        .focusable(true)
        .w_full()
        .h(38.0)
        .px(6.0)
        .gap(10.0)
        .items_center()
        .radius(6.0)
        .hover(if chosen { look.active } else { look.hover })
        .on_press(move |w: &mut Window| w.dispatch(audit(press.clone())))
        .child(picture);
    if chosen {
        row_ = row_.fill(look.active);
    }
    row_.child(
        col()
            .grow(1.0)
            .w(0.0)
            .gap(4.0)
            .child(
                text(name.to_owned())
                    .font(type_::CONTEXT)
                    .color(look.text)
                    .truncate(),
            )
            .child(
                row()
                    .w_full()
                    .h(4.0)
                    .radius(2.0)
                    .fill(look.raised)
                    .child(el().grow(part).w(0.0).h(4.0).radius(2.0).fill(look.accent))
                    .child(el().grow(1.0 - part).w(0.0)),
            ),
    )
    .child(
        text(count.to_string())
            .font(type_::CONTEXT)
            .color(look.secondary),
    )
}

fn people(w: &Window, page: &AuditLogPage) -> El {
    let look = &w.look;
    let summary = &page.summary;
    // A person's bar is their part of them all, as All Users' is the whole.
    let most = summary.entries;
    let mut list = col().w_full().gap(2.0).child(share(
        w,
        Share {
            key: "server-settings/audit-by/all".into(),
            picture: row().size(24.0, 24.0).center().child(icons::draw(
                &icons::USERS,
                18.0,
                look.secondary,
            )),
            name: tr("All Users"),
            count: summary.entries,
            most: summary.entries,
            chosen: page.user.is_none(),
            press: AuditInput::User(None),
        },
    ));
    // Someone only a filter's entries name has none among those counted.
    let others = (0..page.actors.len() as u32)
        .filter(|index| !summary.people.iter().any(|(known, _)| known == index))
        .map(|index| (index, 0));
    for (index, count) in summary.people.iter().copied().chain(others) {
        let Some((id, user)) = page.actors.get(index as usize) else {
            continue;
        };
        let chosen = page.user.as_ref() == Some(id);
        list = list.child(share(
            w,
            Share {
                key: format!("server-settings/audit-by/{id}"),
                picture: avatar(
                    w,
                    Some(user.avatar.as_str()).filter(|url| !url.is_empty()),
                    &user.name,
                    24.0,
                    None,
                    look.chat,
                ),
                name: &user.name,
                count,
                most,
                chosen,
                // A second press lets go of the filter.
                press: AuditInput::User((!chosen).then(|| id.clone())),
            },
        ));
    }
    if summary.nobody > 0 {
        list = list.child(
            text(i18n::fill(
                tr("AutoMod and others without a name: {}"),
                &[&summary.nobody],
            ))
            .font(type_::SMALL)
            .color(look.secondary)
            .w_full()
            .wrap()
            .padding(6.0),
        );
    }
    col()
        .w_full()
        .gap(8.0)
        .child(titled(w, tr("Filter by User"), counted(page)))
        .child(list)
}

fn actions(w: &Window, page: &AuditLogPage) -> El {
    let look = &w.look;
    let most = page.summary.actions.first().map_or(1, |(_, count)| *count);
    let list = page.summary.actions.iter().map(|&(action, count)| {
        let chosen = page.action == Some(action);
        share(
            w,
            Share {
                key: format!("server-settings/audit-of/{action}"),
                picture: row().size(24.0, 24.0).center().child(icons::draw(
                    action_icon(action),
                    18.0,
                    look.secondary,
                )),
                name: &action_name(action),
                count,
                most,
                chosen,
                press: AuditInput::Action((!chosen).then_some(action)),
            },
        )
    });
    col()
        .w_full()
        .gap(8.0)
        .child(titled(w, tr("Filter by Action"), counted(page)))
        .child(by_action(w, page))
        .child(col().w_full().gap(2.0).children(list))
}
