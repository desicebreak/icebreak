//! Audit Log, with Discord's words and colours: who did what, newest first
//! under its days. A wide page has three panes: the entries, the chosen
//! one's details, and what the loaded entries come to, whose people and
//! actions filter them. With less room the details stay beside the list and
//! the filters go over it; a narrow page is the list alone, a row opening
//! its numbered lines.

mod details;
mod list;
mod side;

use icebreak_app_state::{
    AUDIT_ACTIONS, AuditInput, AuditKind, AuditLogPage, AuditSpan, AuditWords,
};
use icebreak_rune_kit::{
    form, icons,
    look::{Look, rgb, type_},
    sheet,
    times::WindowTimes,
    window::Window,
};
use icebreak_text::{clock, i18n::tr};
use rune::{El, Icon, Span, col, rich, row};

use super::{
    Drop,
    moderation::{GREEN, empty},
    panes,
};

/// From this much room on, the filters and the summary have a pane, and
/// from this much, one of two columns.
const SUMMED: f32 = 1380.0;
const ULTRAWIDE: f32 = 2400.0;
/// The summary's columns.
const SIDE: f32 = 320.0;
/// How tall the filters over the list are, with the room under them.
const FILTERS: f32 = 82.0;

pub fn audit_log(w: &Window, page: &AuditLogPage) -> El {
    let look = &w.look;
    let room = sheet::wide_room(w);
    if !panes::beside(w) {
        let parts = col().w_full().gap(14.0).child(filters(w, page));
        return parts.child(nothing(w, page).unwrap_or_else(|| list::narrow(page)));
    }
    let summed = room >= SUMMED;
    let high = panes::height(w, if summed { 0.0 } else { FILTERS });
    let side = match room {
        room if room >= ULTRAWIDE => 2.0 * SIDE + 3.0 * side::PADDING,
        _ if summed => SIDE,
        _ => 0.0,
    };
    let details = (room * 0.3).clamp(340.0, 860.0);
    let listed = room - details - panes::GAP - if summed { side + panes::GAP } else { 0.0 };
    let mut across = row().w_full().gap(panes::GAP).items_start();
    across = match nothing(w, page) {
        Some(nothing) => across.child(col().grow(1.0).w(0.0).child(nothing)),
        None => across
            .child(
                panes::pane(
                    look,
                    "server-settings/audit-list",
                    "list",
                    high,
                    list::wide(page, listed),
                )
                .w(listed),
            )
            .child(
                panes::pane(
                    look,
                    "server-settings/audit-details",
                    &page.chosen().map_or(0, |entry| entry.id).to_string(),
                    high,
                    details::details(w, page),
                )
                .w(details),
            ),
    };
    if !summed {
        return col()
            .w_full()
            .gap(FILTERS - 64.0)
            .child(filters(w, page))
            .child(across);
    }
    across.child(
        panes::pane(
            look,
            "server-settings/audit-side",
            "side",
            high,
            side::side(w, page, room >= ULTRAWIDE),
        )
        .w(side),
    )
}

/// What shows in place of the entries while there are none.
fn nothing(w: &Window, page: &AuditLogPage) -> Option<El> {
    if !page.rows.is_empty() {
        return None;
    }
    let look = &w.look;
    if page.fetching() {
        return Some(form::note(look, tr("Loading...")));
    }
    let (title, words) = if page.failed {
        (
            tr("This is Awkward"),
            tr("We broke something. Come back later."),
        )
    } else if page.filtered() {
        (
            tr("No Logs Yet"),
            tr("Nothing in this server's log matches the filters."),
        )
    } else {
        (
            tr("No Logs Yet"),
            tr("Once moderators begin moderating, you can moderate the moderation here."),
        )
    };
    Some(empty(look, title, words))
}

/// Filter by User and Filter by Action, side by side.
fn filters(w: &Window, page: &AuditLogPage) -> El {
    let look = &w.look;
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
            .map(|id| form::act(AuditInput::User(id), super::audit))
            .collect(),
        true,
    );
    let filter = |label: &str, dropdown: El| {
        let filter = col().gap(4.0);
        if w.compact() {
            filter.grow(1.0).w(0.0)
        } else {
            filter.w(260.0)
        }
        .child(form::heading(look, label))
        .child(dropdown)
    };
    row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(filter(tr("Filter by User"), by_user))
        .child(filter(tr("Filter by Action"), by_action(w, page)))
}

/// Every action Discord records, in its order.
fn by_action(w: &Window, page: &AuditLogPage) -> El {
    let chosen = page
        .action
        .and_then(|chosen| {
            AUDIT_ACTIONS
                .iter()
                .position(|(number, _)| *number == chosen)
        })
        .map_or(0, |index| index + 1);
    form::dropdown(
        w,
        Drop::AuditAction,
        std::iter::once(tr("All Actions").to_owned())
            .chain(AUDIT_ACTIONS.iter().map(|(_, name)| tr(name).to_owned()))
            .collect(),
        chosen,
        std::iter::once(None)
            .chain(AUDIT_ACTIONS.iter().map(|(number, _)| Some(*number)))
            .map(|number| form::act(AuditInput::Action(number), super::audit))
            .collect(),
        true,
    )
}

/// An action's name as Discord's filter has it.
fn action_name(action: u16) -> String {
    AUDIT_ACTIONS
        .iter()
        .find(|(number, _)| *number == action)
        .map_or_else(
            || icebreak_text::i18n::fill(tr("Action {}"), &[&action]),
            |(_, name)| tr(name).to_owned(),
        )
}

/// The icon of what an action is done to.
fn action_icon(action: u16) -> &'static Icon {
    use icebreak_app_state::state::server_settings::audit_log::{Target, target};
    match action {
        72..=75 => return &icons::DM,
        20 | 21 => return &icons::USER_MINUS,
        22 | 23 => return &icons::BAN,
        26 | 27 => return &icons::VOICE,
        143..=146 => return &icons::BOT,
        _ => {}
    }
    match target(action) {
        Target::Guild | Target::Profile => &icons::SETTINGS,
        Target::Channel | Target::Overwrite => &icons::HASH,
        Target::User => &icons::USERS,
        Target::Role => &icons::SHIELD,
        Target::Invite => &icons::CHAIN,
        Target::Webhook => &icons::CODE,
        Target::Emoji => &icons::SMILE,
        Target::Sticker => &icons::STICKER,
        Target::Integration => &icons::PLUGINS,
        Target::Stage => &icons::STAGE,
        Target::Event | Target::EventException => &icons::CALENDAR,
        Target::Thread => &icons::THREAD,
        Target::Command => &icons::SLASH,
        Target::Soundboard => &icons::SOUNDBOARD,
        Target::AutoMod => &icons::BOT,
        Target::VoiceStatus => &icons::VOICE,
        Target::Verification => &icons::USER_CHECK,
        Target::Prompt | Target::Onboarding | Target::Home | Target::HomeSettings => {
            &icons::COMPASS
        }
    }
}

/// The colour of making, changing and removing.
fn kind_colour(look: &Look, kind: AuditKind) -> rune::Color {
    match kind {
        AuditKind::Create => rgb(GREEN),
        AuditKind::Delete => look.danger,
        AuditKind::Update => look.accent,
    }
}

/// When a row's entries were, as Discord's client says it: of several, the
/// first and the last.
fn when(w: &Window, start: u64, end: u64, say: impl Fn(u64, bool) -> String) -> String {
    let twelve_hour = w.twelve_hour();
    let (start, end) = (say(start, twelve_hour), say(end, twelve_hour));
    if start == end {
        start
    } else {
        format!("{start}—{end}")
    }
}

/// A sentence of Audit Log's in `ink`, its names and times in bold in the
/// text's ink.
fn words(w: &Window, sentence: &AuditWords, ink: rune::Color, now: u64) -> El {
    let mut whole = String::new();
    let mut spans = Vec::new();
    for piece in sentence.spans() {
        let (part, bold) = match piece {
            AuditSpan::Text(part) => (part.to_owned(), false),
            AuditSpan::Bold("") => continue,
            AuditSpan::Bold(part) => (part.to_owned(), true),
            AuditSpan::Time(seconds) => (clock::calendar(seconds, now, w.twelve_hour()), true),
        };
        if bold {
            spans.push(
                Span::new(whole.len(), whole.len() + part.len())
                    .bold()
                    .color(w.look.text),
            );
        }
        whole.push_str(&part);
    }
    rich(whole, spans).font(type_::ROW).color(ink)
}

/// A sentence as plain text.
fn plain(w: &Window, sentence: &AuditWords, now: u64) -> String {
    sentence
        .spans()
        .map(|piece| match piece {
            AuditSpan::Text(part) | AuditSpan::Bold(part) => part.to_owned(),
            AuditSpan::Time(seconds) => clock::calendar(seconds, now, w.twelve_hour()),
        })
        .collect()
}

/// A day's name: today, yesterday, or its date.
fn day_name(at: u64, now: u64) -> String {
    let days = clock::date(at)
        .zip(clock::date(now))
        .map(|(day, today)| (today - day).num_days());
    match days {
        Some(0) => tr("Today").to_owned(),
        Some(1) => tr("Yesterday").to_owned(),
        _ => icebreak_rune_kit::times::day(at),
    }
}

/// How many entries, in words.
fn entries(count: u32) -> String {
    icebreak_text::i18n::trn("{n} entry", "{n} entries", count as usize)
}
