//! Safety Setup, with Discord's words and colours: each choice goes to
//! Discord as it's made.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, SafetyChoice, SafetyPage, ServerSettings, SettingsAction, SettingsChoice,
};
use icebreak_text::i18n::{later, tr};
use rune::{El, col, row, text};

use super::Drop;
use icebreak_rune_kit::{form, form::Choice, icons, sheet};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    window::Window,
};

/// Discord's colours for the verification levels and content filters.
pub(super) const GREEN: u32 = 0x23a55a;
const YELLOW: u32 = 0xf0b232;
const ORANGE: u32 = 0xf57731;
const RED: u32 = 0xf23f43;

/// Discord's words for a choice a Community server can't make.
const NOT_FOR_COMMUNITY: &str = later("This option is not available for Community Servers.");

/// A choice of Safety Setup's: its value, title, meaning and colour.
type Level = (u8, &'static str, &'static str, Option<u32>);

const LEVELS: [Level; 5] = [
    (0, later("None"), later("Unrestricted"), None),
    (
        1,
        later("Low"),
        later("Must have a verified email on their Discord account."),
        Some(GREEN),
    ),
    (
        2,
        later("Medium"),
        later("Must also be registered on Discord for longer than 5 minutes."),
        Some(YELLOW),
    ),
    (
        3,
        later("High"),
        later("Must also be a member of this server for longer than 10 minutes."),
        Some(ORANGE),
    ),
    (
        4,
        later("Highest"),
        later("Must have a verified phone on their Discord account."),
        Some(RED),
    ),
];

const FILTERS: [Level; 3] = [
    (
        2,
        later("Filter messages from all members"),
        later("All messages will be filtered for sensitive image-based media."),
        Some(RED),
    ),
    (
        1,
        later("Filter messages from server members without roles"),
        later(
            "Messages from server members without a role will be filtered for sensitive image-based media.",
        ),
        Some(YELLOW),
    ),
    (
        0,
        later("Do not filter"),
        later("Messages will not be filtered for sensitive image-based media."),
        None,
    ),
];

const MODERATORS: &str = later(
    "Moderators must have two-factor authentication enabled to ban, kick, or timeout members and delete messages.",
);

fn choices(levels: &[Level], offered: impl Fn(u8) -> bool, ready: bool) -> Vec<Choice> {
    levels
        .iter()
        .map(|(value, title, meaning, colour)| {
            let offered = offered(*value);
            Choice {
                title: tr(title).to_owned(),
                meaning: Some(if offered {
                    tr(meaning).to_owned()
                } else {
                    tr(NOT_FOR_COMMUNITY).to_owned()
                }),
                colour: colour.map(rgb),
                action: (ready && offered).then(|| {
                    let choice = if levels.len() == 5 {
                        SafetyChoice::Verification(*value)
                    } else {
                        SafetyChoice::ContentFilter(*value)
                    };
                    safe(choice)
                }),
            }
        })
        .collect()
}

/// The least a column of Safety Setup is, and the room between two.
const NARROWEST: f32 = 420.0;
const BETWEEN: f32 = 20.0;

/// Safety Setup: the verification level, the content filter, the switches
/// and Activity Alerts, each saved as it's chosen, in as many columns as
/// there's room for.
pub fn safety(w: &Window, core: &ServerSettings, page: &SafetyPage) -> El {
    let ready = !core.saving && page.choosing.is_none();
    let parts = [
        levels(w, page, ready),
        filters(w, page, ready),
        switches(w, core, page, ready),
        alerts(w, core, page, ready),
    ];
    let room = sheet::wide_room(w);
    let columns = if w.compact() {
        1
    } else {
        ((room + BETWEEN) / (NARROWEST + BETWEEN)) as usize
    };
    // Which column each part is in, so that the columns are near even.
    let places: [usize; 4] = match columns {
        0 | 1 => [0, 0, 0, 0],
        2 => [0, 1, 0, 1],
        3 => [0, 1, 2, 1],
        _ => [0, 1, 2, 3],
    };
    let count = places.iter().max().map_or(1, |last| last + 1);
    let mut sorted: Vec<Vec<El>> = (0..count).map(|_| Vec::new()).collect();
    for (part, place) in parts.into_iter().zip(places) {
        sorted[place].push(part);
    }
    row().w_full().gap(BETWEEN).items_start().children(
        sorted
            .into_iter()
            .map(|parts| col().grow(1.0).w(0.0).gap(BETWEEN).children(parts)),
    )
}

/// A part of the page, on its own card where there's a column of them.
fn part(w: &Window, children: impl IntoIterator<Item = El>) -> El {
    let part = col().w_full().gap(10.0).children(children);
    if w.compact() {
        return part;
    }
    part.padding(20.0).radius(10.0).border(1.0, w.look.line)
}

fn safe(choice: SafetyChoice) -> form::Press {
    form::act(SettingsChoice::Safety(choice), |value| {
        Action::Settings(SettingsAction::ChooseServerSetting(value))
    })
}

fn levels(w: &Window, page: &SafetyPage, ready: bool) -> El {
    let look = &w.look;
    let shown = page.verification();
    part(
        w,
        [
            form::heading(look, tr("Verification level")),
            form::note(
                look,
                if page.community() {
                    tr(
                        "Members of the server must meet the following criteria before they can send messages. If a member has an assigned role and server onboarding is not enabled, this does not apply.",
                    )
                } else {
                    tr(
                        "Members of the server must meet the following criteria before they can send messages in text channels or initiate a direct message conversation. If a member has an assigned role and server onboarding is not enabled, this does not apply. We recommend setting a verification level for a Community Server.",
                    )
                },
            ),
            form::options(
                look,
                "server-settings/verification",
                choices(&LEVELS, |value| page.offers_verification(value), ready),
                LEVELS.iter().position(|level| level.0 == shown),
            ),
        ],
    )
}

fn filters(w: &Window, page: &SafetyPage, ready: bool) -> El {
    let look = &w.look;
    let shown = page.content_filter();
    part(
        w,
        [
            form::heading(look, tr("Sensitive content filters")),
            form::note(
                look,
                tr(
                    "Choose if server members can share image-based media detected by Discord's sensitive content filters. This setting will apply to channels that are not age-restricted.",
                ),
            ),
            form::options(
                look,
                "server-settings/content-filter",
                choices(&FILTERS, |value| page.offers_filter(value), ready),
                FILTERS.iter().position(|level| level.0 == shown),
            ),
        ],
    )
}

/// A switch, and under it why it can't move, if it can't.
fn switch(
    w: &Window,
    key: &str,
    (label, meaning): (&str, &str),
    on: bool,
    lock: Option<&'static str>,
    press: Option<SafetyChoice>,
) -> El {
    let look = &w.look;
    let press = press.filter(|_| lock.is_none()).map(safe);
    let switch = form::switch(look, key, label, Some(meaning), on, press);
    col()
        .w_full()
        .gap(6.0)
        .child(switch)
        .children(lock.map(|lock| {
            row()
                .w_full()
                .gap(8.0)
                .px(10.0)
                .py(8.0)
                .items_center()
                .radius(6.0)
                .fill(look.raised)
                .child(icons::draw(&icons::LOCK, 14.0, look.secondary))
                .child(
                    text(tr(lock))
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .grow(1.0)
                        .w(0.0)
                        .wrap(),
                )
        }))
}

/// Show Members in Channel List, the moderators' 2FA and who may prune.
fn switches(w: &Window, core: &ServerSettings, page: &SafetyPage, ready: bool) -> El {
    let look = &w.look;
    let rule = w.client.app.mfa_rule(&core.server);
    let (members, mfa, prune) = (
        page.shows_members(),
        page.requires_mfa(),
        page.prune_admins(),
    );
    let line = || icebreak_rune_kit::widgets::line(look);
    part(
        w,
        [
            switch(
                w,
                "server-settings/show-members",
                (
                    tr("Show Members in Channel List"),
                    tr(
                        "Enabling this will show the members page in the channel list, allowing you to see quickly who's recently joined your server and find any users flagged for unusual activity.",
                    ),
                ),
                members,
                page.members_lock(),
                ready.then_some(SafetyChoice::ShowMembers(!members)),
            ),
            line(),
            switch(
                w,
                "server-settings/require-mfa",
                (tr("Require 2FA for moderator actions"), tr(MODERATORS)),
                mfa,
                page.mfa_lock(rule),
                ready.then_some(SafetyChoice::RequireMfa(!mfa)),
            ),
            line(),
            switch(
                w,
                "server-settings/prune-admins",
                (
                    tr("Restrict member prune to admins"),
                    tr(
                        "Only administrators and the server owner can prune inactive members when this setting is enabled.",
                    ),
                ),
                prune,
                page.prune_lock(rule),
                ready.then_some(SafetyChoice::PruneAdmins(!prune)),
            ),
        ],
    )
}

/// Activity Alerts and the channel they go to.
fn alerts(w: &Window, core: &ServerSettings, page: &SafetyPage, ready: bool) -> El {
    let look = &w.look;
    let on = page.alerts();
    let channels = w.client.app.settings_channels(&core.server, false);
    let ids: Vec<u64> = channels
        .iter()
        .filter_map(|(id, _)| id.parse().ok())
        .collect();
    let chosen = page.alerts_channel();
    let place = chosen.and_then(|chosen| ids.iter().position(|id| *id == chosen));
    let mut labels: Vec<String> = channels
        .iter()
        .map(|(_, name)| format!("#{name}"))
        .collect();
    let mut actions: Vec<form::Press> = ids
        .iter()
        .map(|id| safe(SafetyChoice::AlertsChannel(*id)))
        .collect();
    // What the closed list says while none of them is chosen; choosing it
    // changes nothing.
    if place.is_none() {
        labels.insert(
            0,
            tr(if chosen.is_some() {
                "A channel you can't see"
            } else {
                "Select..."
            })
            .to_owned(),
        );
        actions.insert(0, safe(SafetyChoice::Alerts(on)));
    }
    part(
        w,
        [
            switch(
                w,
                "server-settings/alerts",
                (
                    tr("Activity Alerts"),
                    tr(
                        "Receive notifications for DM or join activity that exceeds usual numbers for your server. Each notification will contain information about the activity, including time period and approximate number of joins or DMs.",
                    ),
                ),
                on,
                page.alerts_lock(),
                ready.then_some(SafetyChoice::Alerts(!on)),
            ),
            form::heading(look, tr("Safety Notifications Channel")),
            form::dropdown(
                w,
                Drop::AlertsChannel,
                labels,
                place.unwrap_or(0),
                actions,
                ready,
            ),
            form::note(
                look,
                tr(
                    "Anyone with access to this text channel will be able to see the notifications.",
                ),
            ),
        ],
    )
}

/// An empty list's title and words, in the middle.
pub(super) fn empty(look: &Look, title: &str, words: &str) -> El {
    col()
        .w_full()
        .py(40.0)
        .gap(8.0)
        .items_center()
        .child(text(title.to_owned()).font(type_::TITLE).color(look.text))
        .child(
            text(words.to_owned())
                .font(type_::BODY)
                .color(look.muted)
                .w_full()
                .wrap()
                .align(rune::Align::Center),
        )
}
