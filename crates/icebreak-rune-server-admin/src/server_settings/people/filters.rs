//! Members' column headings, each with the filter Discord's member search
//! has for it: the heading's button opens its choices in a panel under the
//! headings, and what's chosen searches at once.

use icebreak_app_state::{MemberInput, MembersPage};
use icebreak_protocol::chat::{MemberSignal, MembersFilter};
use icebreak_rune_kit::{
    form, icons,
    look::{Look, type_},
    ui::server_settings::MemberColumn,
    widgets::{Kind, small_button},
    window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::{El, col, el, row, text};

use super::super::chips::pill;
use super::{
    columns::{Columns, GAP, SIDE},
    row::{Roles, select, tick},
    words,
};

/// How long ago someone joined, as the two dates' filters offer.
const DAYS: [u16; 6] = [1, 7, 14, 30, 90, 365];

/// The ways to join Discord's search tells apart: its `join_source_type`s.
const SOURCES: [(u8, &str); 9] = [
    (5, i18n::later("Invite")),
    (6, i18n::later("Vanity URL")),
    (3, i18n::later("Server Discovery")),
    (1, i18n::later("Bot Invite")),
    (2, i18n::later("Integration")),
    (4, i18n::later("Student Hub")),
    (7, i18n::later("Manual Verification")),
    (8, i18n::later("Linked Channel")),
    (0, i18n::later("Unknown")),
];

const SIGNALS: [MemberSignal; 4] = [
    MemberSignal::UnusualDms,
    MemberSignal::TimedOut,
    MemberSignal::Spammer,
    MemberSignal::Quarantined,
];

/// Whether a column's filter narrows the list.
fn narrows(filter: &MembersFilter, column: MemberColumn) -> bool {
    match column {
        MemberColumn::Joined => filter.joined_days.is_some(),
        MemberColumn::Created => filter.created_days.is_some(),
        MemberColumn::Method => {
            !filter.sources.is_empty()
                || !filter.invites.is_empty()
                || filter.rejoined
                || filter.pending
        }
        MemberColumn::Roles => !filter.roles.is_empty(),
        MemberColumn::Signals => !filter.signals.is_empty(),
    }
}

fn key(column: MemberColumn) -> &'static str {
    match column {
        MemberColumn::Joined => "joined",
        MemberColumn::Created => "created",
        MemberColumn::Method => "method",
        MemberColumn::Roles => "roles",
        MemberColumn::Signals => "signals",
    }
}

fn name(column: MemberColumn) -> &'static str {
    match column {
        MemberColumn::Joined => tr("Member Since"),
        MemberColumn::Created => tr("Joined Discord"),
        MemberColumn::Method => tr("Join Method"),
        MemberColumn::Roles => tr("Roles"),
        MemberColumn::Signals => tr("Signals"),
    }
}

/// A heading with its filter's button, lit while it narrows the list.
fn heading(w: &Window, page: &MembersPage, column: MemberColumn, width: f32) -> El {
    let look = &w.look;
    let lit = narrows(&page.filter, column) || w.server_settings_ui.filter == Some(column);
    let label = i18n::fill(tr("Filter by {}"), &[&name(column)]);
    row()
        .w(width)
        .gap(2.0)
        .items_center()
        .child(
            text(name(column))
                .font(type_::HEADING)
                .color(look.secondary)
                .min_w(0.0)
                .truncate(),
        )
        .child(icons::ghost_button(
            look,
            format!("server-settings/members-filter/{}", key(column)),
            &icons::FILTERS_HORIZONTAL,
            &label,
            (26.0, 15.0),
            if lit { look.accent } else { look.secondary },
            Some(move |w: &mut Window| {
                let open = &mut w.server_settings_ui.filter;
                *open = (*open != Some(column)).then_some(column);
            }),
        ))
}

/// The headings over the rows, in their widths.
pub fn headings(w: &Window, page: &MembersPage, columns: &Columns) -> El {
    let look = &w.look;
    let plain = |words: &str, width: f32| {
        text(words.to_owned())
            .font(type_::HEADING)
            .color(look.secondary)
            .w(width)
            .truncate()
    };
    let mut line = row()
        .w_full()
        .h(36.0)
        .px(SIDE)
        .gap(GAP)
        .items_center()
        .border_sides([1.0, 0.0, 1.0, 0.0], look.line)
        .child(tick(
            look,
            "server-settings/members-tick-all".to_owned(),
            tr("Select all"),
            page.all_selected(),
            MemberInput::SelectAll,
        ))
        .child(plain(tr("Name"), columns.name))
        .child(heading(w, page, MemberColumn::Joined, columns.joined))
        .child(heading(w, page, MemberColumn::Created, columns.created));
    if columns.method > 0.0 {
        line = line.child(heading(w, page, MemberColumn::Method, columns.method));
    }
    line = line.child(heading(w, page, MemberColumn::Roles, columns.roles));
    if columns.id > 0.0 {
        line = line.child(plain(tr("User ID"), columns.id));
    }
    line.child(heading(w, page, MemberColumn::Signals, columns.signals))
        .child(el().w(columns.actions))
}

/// The headings of the list beside the first, whose filters serve both.
pub fn names(w: &Window, columns: &Columns) -> El {
    let look = &w.look;
    let shown = [
        ("", columns.tick),
        (tr("Name"), columns.name),
        (tr("Member Since"), columns.joined),
        (tr("Joined Discord"), columns.created),
        (tr("Join Method"), columns.method),
        (tr("Roles"), columns.roles),
        (tr("User ID"), columns.id),
        (tr("Signals"), columns.signals),
    ];
    row()
        .h(36.0)
        .px(SIDE)
        .gap(GAP)
        .items_center()
        .border_sides([1.0, 0.0, 1.0, 0.0], look.line)
        .children(
            shown
                .into_iter()
                .filter(|(_, width)| *width > 0.0)
                .map(|(words, width)| {
                    text(words)
                        .font(type_::HEADING)
                        .color(look.secondary)
                        .w(width)
                        .truncate()
                }),
        )
}

fn narrow(w: &mut Window, filter: MembersFilter) {
    w.dispatch(select(MemberInput::Filter(filter)));
}

/// Filters by the invite typed, a code or a link.
fn add_invite(w: &mut Window) {
    let typed = w.server_settings_ui.invite_code.text.trim().to_owned();
    let code = typed.rsplit('/').next().unwrap_or_default().to_owned();
    let Some(mut filter) = super::page(w).map(|page| page.filter.clone()) else {
        return;
    };
    // Discord takes ten at most.
    if code.is_empty() || filter.invites.contains(&code) || filter.invites.len() >= 10 {
        return;
    }
    w.server_settings_ui.invite_code.replace_text(String::new());
    filter.invites.push(code);
    narrow(w, filter);
}

/// `list` with `value` put in, or taken out when it was there.
fn flip<T: Clone + PartialEq>(list: &[T], value: &T) -> Vec<T> {
    let mut list = list.to_vec();
    match list.iter().position(|known| known == value) {
        Some(at) => {
            list.remove(at);
        }
        None => list.push(value.clone()),
    }
    list
}

/// The open filter's choices.
pub fn panel(w: &Window, page: &MembersPage, roles: &Roles) -> Option<El> {
    let column = w.server_settings_ui.filter?;
    let look = &w.look;
    let filter = &page.filter;
    let mut pills = row().w_full().gap(8.0).flex_wrap();
    let at = |part: &dyn std::fmt::Display| {
        format!("server-settings/members-filter/{}/{part}", key(column))
    };
    match column {
        MemberColumn::Joined | MemberColumn::Created => {
            let joined = column == MemberColumn::Joined;
            let chosen = if joined {
                filter.joined_days
            } else {
                filter.created_days
            };
            for days in DAYS {
                let on = chosen == Some(days);
                let mut next = filter.clone();
                let field = if joined {
                    &mut next.joined_days
                } else {
                    &mut next.created_days
                };
                *field = (!on).then_some(days);
                let label = match days {
                    1 => tr("Past 24 hours").to_owned(),
                    365 => tr("Past year").to_owned(),
                    days => i18n::fill(tr("Past {} days"), &[&days]),
                };
                pills = pills.child(pill(look, at(&days), &label, on, move |w| {
                    narrow(w, next.clone());
                }));
            }
        }
        MemberColumn::Method => {
            for (source, label) in SOURCES {
                let mut next = filter.clone();
                next.sources = flip(&filter.sources, &source);
                let on = filter.sources.contains(&source);
                pills = pills.child(pill(look, at(&source), tr(label), on, move |w| {
                    narrow(w, next.clone());
                }));
            }
            let rejoined = MembersFilter {
                rejoined: !filter.rejoined,
                ..filter.clone()
            };
            let pending = MembersFilter {
                pending: !filter.pending,
                ..filter.clone()
            };
            for (name, label, on, next) in [
                (
                    "rejoined",
                    tr("Left and rejoined"),
                    filter.rejoined,
                    rejoined,
                ),
                ("pending", tr("Not verified yet"), filter.pending, pending),
            ] {
                pills = pills.child(pill(look, at(&name), label, on, move |w| {
                    narrow(w, next.clone());
                }));
            }
            // Each code typed is a pill, which takes it out again.
            for code in &filter.invites {
                let mut next = filter.clone();
                next.invites.retain(|known| known != code);
                let label = i18n::fill(tr("Invite {}"), &[code]);
                pills = pills.child(pill(
                    look,
                    at(&format_args!("invite/{code}")),
                    &label,
                    true,
                    move |w| narrow(w, next.clone()),
                ));
            }
            pills = pills.child(
                el().w(220.0).child(
                    form::field(
                        look,
                        &w.server_settings_ui.invite_code,
                        "server-settings/members-filter/invite-code",
                        tr("Invite code"),
                        tr("Invite code, then Enter"),
                        |w| &mut w.server_settings_ui.invite_code,
                    )
                    .h(30.0)
                    .on_submit(|w: &mut Window, _| add_invite(w)),
                ),
            );
        }
        MemberColumn::Roles => {
            for role in &roles.list {
                let on = filter.roles.contains(&role.id);
                let mut next = filter.clone();
                next.roles = flip(&filter.roles, &role.id);
                // Discord takes ten at most.
                if next.roles.len() > 10 {
                    next.roles.remove(0);
                }
                pills = pills.child(pill(look, at(&role.id), &role.name, on, move |w| {
                    narrow(w, next.clone());
                }));
            }
        }
        MemberColumn::Signals => {
            for (index, signal) in SIGNALS.into_iter().enumerate() {
                let mut next = filter.clone();
                next.signals = flip(&filter.signals, &signal);
                let on = filter.signals.contains(&signal);
                pills = pills.child(pill(
                    look,
                    at(&index),
                    words::signal(signal),
                    on,
                    move |w| {
                        narrow(w, next.clone());
                    },
                ));
            }
        }
    }
    Some(
        col()
            .key("server-settings/members-filter/panel")
            .w_full()
            .padding(12.0)
            .gap(10.0)
            .fill(look.raised)
            .radius(8.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .child(
                        form::heading(look, &i18n::fill(tr("Filter by {}"), &[&name(column)]))
                            .grow(1.0)
                            .w(0.0),
                    )
                    .child(icons::ghost_button(
                        look,
                        "server-settings/members-filter/close",
                        &icons::X,
                        tr("Close"),
                        (26.0, 16.0),
                        look.secondary,
                        Some(|w: &mut Window| w.server_settings_ui.filter = None),
                    )),
            )
            .child(pills),
    )
}

/// The filters' buttons by themselves, where there are no headings, and
/// Clear while any narrows the list.
pub fn bar(w: &Window, page: &MembersPage, method: bool, all: bool) -> Option<El> {
    let look = &w.look;
    let mut bar = row().w_full().gap(8.0).flex_wrap().items_center();
    let columns = [
        MemberColumn::Joined,
        MemberColumn::Created,
        MemberColumn::Method,
        MemberColumn::Roles,
        MemberColumn::Signals,
    ];
    if all {
        for column in columns {
            if column == MemberColumn::Method && !method {
                continue;
            }
            bar = bar.child(pill(
                look,
                format!("server-settings/members-filter/{}", key(column)),
                name(column),
                narrows(&page.filter, column),
                move |w| {
                    let open = &mut w.server_settings_ui.filter;
                    *open = (*open != Some(column)).then_some(column);
                },
            ));
        }
    }
    if !page.filter.is_empty() {
        bar = bar.child(small_button(
            look,
            "server-settings/members-filter/clear",
            tr("Clear filters"),
            Kind::Plain,
            |w| {
                w.server_settings_ui.filter = None;
                narrow(w, MembersFilter::default());
            },
        ));
    } else if !all {
        return None;
    }
    Some(bar)
}

/// A group of choices under its heading, in a dialog.
pub fn choices(look: &Look, heading: &str, pills: impl IntoIterator<Item = El>) -> El {
    form::group([
        form::heading(look, heading),
        row().w_full().gap(8.0).flex_wrap().children(pills),
    ])
}
