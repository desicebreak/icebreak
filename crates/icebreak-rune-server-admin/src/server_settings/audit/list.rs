//! Audit Log's entries under their days: a line each beside their details,
//! or cards that open where there's no room for them. Only the rows in view
//! are built, and older entries are asked for as the last come near.

use std::ops::Range;

use icebreak_app_state::{AuditInput, AuditItem, AuditLogPage, AuditRow, SettingsPage};
use icebreak_rune_kit::{
    icons,
    look::type_,
    motion,
    times::WindowTimes,
    widgets::{Kind, avatar, small_button},
    window::Window,
};
use icebreak_text::{clock, i18n::tr};
use rune::{El, Transition, col, el, row, text};

use super::{action_icon, action_name, day_name, entries, kind_colour, plain, when, words};
use crate::server_settings::audit;

/// A row's height beside its details, and near enough a card's.
const ROW: f32 = 44.0;
const CARD: f32 = 74.0;
/// From this width on a row also says what its first line does.
const PREVIEWED: f32 = 760.0;
/// How many lines before the end older entries are asked for.
const NEAR: usize = 15;

/// The rows' key, which a day of the chart scrolls.
pub const ROWS: &str = "server-settings/audit";

/// The key of the heading of the day that starts at `at`.
pub fn day_key(at: u64) -> String {
    format!("server-settings/audit-day/{at}")
}

pub fn wide(page: &AuditLogPage, width: f32) -> El {
    rows(page, ROW, move |w, page, row| {
        line(w, page, row, width >= PREVIEWED)
    })
    .px(8.0)
    .pb(8.0)
}

pub fn narrow(page: &AuditLogPage) -> El {
    rows(page, CARD, card)
}

fn open_page(w: &Window) -> Option<&AuditLogPage> {
    match w.client.state().server_settings.as_ref()?.page.as_ref()? {
        SettingsPage::AuditLog(page) => Some(page),
        _ => None,
    }
}

fn rows(
    page: &AuditLogPage,
    high: f32,
    draw: impl Fn(&Window, &AuditLogPage, &AuditRow) -> El + 'static,
) -> El {
    let foot = page.fetching() || page.older || page.failed;
    col()
        .key(ROWS)
        .child_exit(Transition::none())
        .w_full()
        .virtual_rows(
            page.items.len() + usize::from(foot),
            high,
            |w: &Window, index| {
                let Some(page) = open_page(w) else {
                    return "".into();
                };
                match page.items.get(index) {
                    Some(AuditItem::Day(at, _)) => day_key(*at).into(),
                    Some(AuditItem::Row(row)) => page
                        .rows
                        .get(*row as usize)
                        .map_or("".into(), |row| format!("{ROWS}-row/{}", row.id).into()),
                    None => "server-settings/audit-foot".into(),
                }
            },
            move |w: &Window, index| {
                let Some(page) = open_page(w) else {
                    return el();
                };
                match page.items.get(index) {
                    Some(AuditItem::Day(at, count)) => day(w, *at, *count),
                    Some(AuditItem::Row(row)) => page
                        .rows
                        .get(*row as usize)
                        .map_or_else(el, |row| draw(w, page, row)),
                    None => end(w, page),
                }
            },
        )
        .on_visible_rows(seen)
}

/// Lines `range` of the list are on screen.
fn seen(w: &mut Window, range: Range<usize>) -> bool {
    let near = open_page(w).is_some_and(|page| {
        page.older && !page.stopped && !page.fetching() && range.end + NEAR >= page.items.len()
    });
    if near {
        w.dispatch(audit(AuditInput::More));
    }
    near
}

/// A day's heading.
fn day(w: &Window, at: u64, count: u32) -> El {
    let look = &w.look;
    row()
        .w_full()
        .h(38.0)
        .px(8.0)
        .pt(12.0)
        .gap(10.0)
        .items_center()
        .child(
            text(day_name(at, clock::now_ms() / 1000))
                .font(type_::HEADING)
                .color(look.text),
        )
        .child(el().grow(1.0).h(1.0).fill(look.line))
        .child(
            text(entries(count))
                .font(type_::SMALL)
                .color(look.secondary),
        )
}

/// What's under the last entry: older ones coming, or Load More.
fn end(w: &Window, page: &AuditLogPage) -> El {
    let look = &w.look;
    let foot = row().w_full().h(ROW).px(8.0).gap(12.0).items_center();
    if page.fetching() {
        return foot.child(
            text(tr("Loading..."))
                .font(type_::SMALL)
                .color(look.secondary),
        );
    }
    let refused = page.failed || page.stopped;
    foot.children(refused.then(|| {
        text(tr("Discord didn't send the rest."))
            .font(type_::SMALL)
            .color(look.secondary)
    }))
    .child(small_button(
        look,
        "server-settings/audit-more",
        tr("Load More"),
        Kind::Plain,
        |w| w.dispatch(audit(AuditInput::More)),
    ))
}

/// What was done to what, as an icon with a mark for making, changing or
/// removing it.
fn mark(w: &Window, entry: &AuditRow) -> El {
    use icebreak_app_state::AuditKind;
    let look = &w.look;
    let sign = match entry.kind {
        AuditKind::Create => &icons::ADD,
        AuditKind::Update => &icons::PENCIL,
        AuditKind::Delete => &icons::MINUS,
    };
    el().size(26.0, 24.0)
        .help(action_name(entry.action))
        .child(icons::draw(action_icon(entry.action), 18.0, look.secondary).absolute(0.0, 2.0))
        .child(icons::draw(sign, 13.0, kind_colour(look, entry.kind)).absolute(14.0, 11.0))
}

fn face(w: &Window, page: &AuditLogPage, entry: &AuditRow, side: f32) -> El {
    let user = page.actor(entry).map(|(_, user)| user);
    avatar(
        w,
        user.map(|user| user.avatar.as_str())
            .filter(|url| !url.is_empty()),
        user.map_or("", |user| user.name.as_str()),
        side,
        None,
        w.look.chat,
    )
}

/// An entry on one line: what, who, the sentence, the first thing its
/// details say, and when.
fn line(w: &Window, page: &AuditLogPage, entry: &AuditRow, previewed: bool) -> El {
    let look = &w.look;
    let now = clock::now_ms() / 1000;
    let chosen = page.chosen().is_some_and(|row| row.id == entry.id);
    let id = entry.id;
    let sentence = words(w, &entry.title, look.secondary, now);
    let mut line = row()
        .key(format!("{ROWS}/{id}"))
        .role("button")
        .label(plain(w, &entry.title, now))
        .checked(chosen)
        .focusable(true)
        .w_full()
        .min_h(ROW)
        .px(8.0)
        .py(6.0)
        .gap(10.0)
        .items_center()
        .radius(6.0)
        .hover(if chosen { look.active } else { look.hover })
        .on_press(move |w: &mut Window| w.dispatch(audit(AuditInput::Choose(id))))
        .child(mark(w, entry))
        .child(face(w, page, entry, 28.0));
    if chosen {
        line = line.fill(look.active);
    }
    line = if previewed {
        let first = entry
            .lines
            .first()
            .map(|first| {
                let said = plain(w, &first.words, now);
                match entry.lines.len() - 1 {
                    0 => said,
                    more => format!("{said}  +{more}"),
                }
            })
            .unwrap_or_default();
        line.child(sentence.truncate().grow(1.0).w(0.0)).child(
            text(first)
                .font(type_::CONTEXT)
                .color(look.secondary)
                .truncate()
                .grow(1.0)
                .w(0.0),
        )
    } else {
        line.child(sentence.wrap().grow(1.0).w(0.0))
    };
    let line = line.child(
        text(when(w, entry.start, entry.end, clock::time_on))
            .font(type_::SMALL)
            .color(look.secondary)
            .align(rune::Align::End)
            .w(if w.twelve_hour() { 130.0 } else { 84.0 }),
    );
    // The list gives the element it holds a key of its own.
    col().w_full().child(line)
}

/// An entry on a narrow page: who did it, what, when, and its numbered
/// lines once it's pressed.
fn card(w: &Window, page: &AuditLogPage, entry: &AuditRow) -> El {
    let look = &w.look;
    let now = clock::now_ms() / 1000;
    let id = entry.id;
    let open = page.open == Some(id) && !entry.lines.is_empty();
    let time = when(w, entry.start, entry.end, |seconds, twelve_hour| {
        clock::calendar(seconds, now, twelve_hour)
    });
    let mut head = row()
        .key(format!("{ROWS}/{id}"))
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .child(face(w, page, entry, 36.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(words(w, &entry.title, look.secondary, now).wrap().w_full())
                .child(text(time).font(type_::SMALL).color(look.muted)),
        );
    if !entry.lines.is_empty() {
        head = head
            .role("button")
            .label(tr("Audit Log"))
            .focusable(true)
            .hover(look.hover)
            .on_press(move |w: &mut Window| w.dispatch(audit(AuditInput::Toggle(id))))
            .child(motion::chevron(open, 16.0, look.muted));
    }
    let mut card = col().w_full().radius(8.0).fill(look.raised).child(head);
    if open {
        let colour = kind_colour(look, entry.kind);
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
                        words(w, &line.words, look.secondary, now)
                            .wrap()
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
    // The room to the next card.
    col().w_full().pb(8.0).child(card)
}
