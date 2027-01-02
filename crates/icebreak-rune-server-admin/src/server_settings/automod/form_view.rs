//! A rule's form: what it looks for, what it does, and whom and where it
//! leaves alone, side by side.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{AutoModInput, RULE_TIMEOUTS, RuleDraft, ServerSettings, times_out};
use icebreak_model::chat::Permission;
use icebreak_protocol::chat::AutoModTrigger;
use icebreak_rune_kit::{form, icons, look::type_, window::Window};
use icebreak_text::i18n::{later, tr, trn};
use rune::{El, col, row, text};

use super::{pick, send};
use crate::server_settings::{Drop, columns};

/// Discord's own lists of words.
const PRESETS: [(u8, &str, &str); 3] = [
    (
        3,
        later("Insults and Slurs"),
        later("Personal insults or words that may be considered hate speech."),
    ),
    (
        2,
        later("Sexual Content"),
        later("Words that refer to sexually explicit behavior or activity."),
    ),
    (
        1,
        later("Severe Profanity"),
        later("Words that may be considered forms of swearing or cursing."),
    ),
];

const TIMEOUTS: [&str; 6] = [
    later("1 minute"),
    later("5 minutes"),
    later("10 minutes"),
    later("1 hour"),
    later("1 day"),
    later("1 week"),
];

pub(super) fn rule(w: &Window, core: &ServerSettings, draft: &RuleDraft, room: f32) -> El {
    let look = &w.look;
    let new = draft.original.is_none();
    let head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text(if new { tr("New rule") } else { tr("Edit rule") })
                .font(type_::CARD)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(icons::ghost_button(
            look,
            "server-settings/automod/close",
            &icons::X,
            tr("Close rule"),
            (32.0, 18.0),
            look.secondary,
            (!core.saving).then_some(|w: &mut Window| w.dispatch(send(AutoModInput::Close))),
        ));
    col()
        .key("server-settings/automod/form")
        .w_full()
        .gap(16.0)
        .child(head)
        .child(columns::within(
            w,
            room,
            vec![
                looks_for(w, draft),
                does(w, core, draft),
                leaves_alone(w, core, draft),
            ],
        ))
}

fn looks_for(w: &Window, draft: &RuleDraft) -> El {
    let look = &w.look;
    let ui = &w.server_settings_ui.managing;
    let mut part = col().w_full().gap(20.0).child(form::group([
        form::heading(look, tr("Rule name")),
        form::field(
            look,
            &ui.rule_name.edit,
            "server-settings/automod/name",
            tr("Rule name"),
            "",
            |w| &mut w.server_settings_ui.managing.rule_name.edit,
        ),
    ]));
    match draft.rule.trigger {
        AutoModTrigger::Words => {
            part = part
                .child(form::group([
                    form::heading(look, tr("Words or phrases")),
                    form::note(
                        look,
                        tr(
                            "Separate words or phrases with a comma or a new line. Use * at the start or end of a word for partial matches: cat* finds catch and cats.",
                        ),
                    ),
                    columns::area(
                        look,
                        &ui.words.edit,
                        "server-settings/automod/words",
                        tr("Words or phrases"),
                        tr("bad, words, like these"),
                        120.0,
                        |w| &mut w.server_settings_ui.managing.words.edit,
                    ),
                ]))
                .child(form::group([
                    form::heading(look, tr("Regex patterns")),
                    form::note(
                        look,
                        tr("One a line, up to 10. Discord uses Rust's kind of regular expressions."),
                    ),
                    columns::area(
                        look,
                        &ui.patterns.edit,
                        "server-settings/automod/patterns",
                        tr("Regex patterns"),
                        "b(a|@)d",
                        72.0,
                        |w| &mut w.server_settings_ui.managing.patterns.edit,
                    ),
                ]))
                .child(allowed(w));
        }
        AutoModTrigger::Flagged => {
            let mut lists = form::group([form::heading(look, tr("Word categories"))]);
            for (preset, title, words) in PRESETS {
                lists = lists.child(form::switch(
                    look,
                    format!("server-settings/automod/preset/{preset}"),
                    tr(title),
                    Some(tr(words)),
                    draft.rule.presets.contains(&preset),
                    Some(form::act(AutoModInput::Preset(preset), send)),
                ));
            }
            part = part.child(lists).child(allowed(w));
        }
        AutoModTrigger::Mentions => {
            let raids = draft.rule.mention_raids;
            part = part
                .child(form::group([
                    form::heading(look, tr("Mention limit")),
                    form::note(
                        look,
                        tr("The most people and roles one message may mention, from 1 to 50."),
                    ),
                    form::field(
                        look,
                        &ui.mentions.edit,
                        "server-settings/automod/mentions",
                        tr("Mention limit"),
                        "20",
                        |w| &mut w.server_settings_ui.managing.mentions.edit,
                    )
                    .max_w(140.0),
                ]))
                .child(form::switch(
                    look,
                    "server-settings/automod/mention-raids",
                    tr("Mention raid protection"),
                    Some(tr(
                        "Discord also watches for many mentions in a short time and blocks them.",
                    )),
                    raids,
                    Some(form::act(AutoModInput::MentionRaids(!raids), send)),
                ));
        }
        _ => {
            part = part.child(form::note(
                look,
                tr("Discord finds messages that look like spam others have reported. There's nothing to set."),
            ));
        }
    }
    part
}

fn allowed(w: &Window) -> El {
    let look = &w.look;
    form::group([
        form::heading(look, tr("Allow words or phrases")),
        form::note(
            look,
            tr("Messages with these get through. Separate them with a comma or a new line."),
        ),
        columns::area(
            look,
            &w.server_settings_ui.managing.allowed.edit,
            "server-settings/automod/allowed",
            tr("Allow words or phrases"),
            "",
            72.0,
            |w| &mut w.server_settings_ui.managing.allowed.edit,
        ),
    ])
}

/// The responses: blocking with a message, an alert to a channel, and a
/// timeout.
fn does(w: &Window, core: &ServerSettings, draft: &RuleDraft) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let rule = &draft.rule;
    let mut part = col()
        .w_full()
        .gap(12.0)
        .child(form::heading(look, tr("Choose your response")));
    let block = rule.block;
    part = part.child(form::switch(
        look,
        "server-settings/automod/block",
        tr("Block message"),
        Some(tr(
            "Prevent the message from being posted, and tell its author why.",
        )),
        block,
        Some(form::act(AutoModInput::Block(!block), send)),
    ));
    if block {
        part = part.child(form::field(
            look,
            &w.server_settings_ui.managing.block_message.edit,
            "server-settings/automod/block-message",
            tr("Custom message"),
            tr("Custom message (optional)"),
            |w| &mut w.server_settings_ui.managing.block_message.edit,
        ));
    }
    let channels = app.settings_channels(&core.server, false);
    let first = channels.first().map(|(id, _)| id.clone());
    part = part.child(form::switch(
        look,
        "server-settings/automod/alert",
        tr("Send an alert"),
        Some(tr(
            "Post the message and its author in a channel for your moderators.",
        )),
        rule.alert.is_some(),
        match &rule.alert {
            Some(_) => Some(form::act(AutoModInput::Alert(None), send)),
            None => first.map(|id| form::act(AutoModInput::Alert(Some(id)), send)),
        },
    ));
    if let Some(alert) = &rule.alert {
        let chosen = channels.iter().position(|(id, _)| id == alert);
        let mut labels: Vec<String> = channels
            .iter()
            .map(|(_, name)| format!("#{name}"))
            .collect();
        // One this account can't see.
        if chosen.is_none() {
            labels.push(tr("Unknown channel").to_owned());
        }
        part = part.child(form::dropdown(
            w,
            Drop::RuleAlert,
            labels,
            chosen.unwrap_or(channels.len()),
            channels
                .iter()
                .map(|(id, _)| id)
                .chain(chosen.is_none().then_some(alert))
                .map(|id| form::act(AutoModInput::Alert(Some(id.clone())), send))
                .collect(),
            true,
        ));
    }
    if times_out(rule.trigger) {
        part = part.child(timeout(w, core, rule.timeout));
    }
    part
}

fn timeout(w: &Window, core: &ServerSettings, seconds: Option<u32>) -> El {
    let look = &w.look;
    let moderates = w.client.app.may(&core.server, Permission::Moderate);
    let on = seconds.is_some();
    let mut part = form::group([form::switch(
        look,
        "server-settings/automod/timeout",
        tr("Time out member"),
        Some(if moderates {
            tr("They can't talk or react in the server for a while.")
        } else {
            tr("This takes the Time out members permission.")
        }),
        on,
        (moderates || on).then(|| {
            form::act(
                AutoModInput::Timeout((!on).then_some(RULE_TIMEOUTS[0])),
                send,
            )
        }),
    )]);
    if let Some(seconds) = seconds {
        let chosen = RULE_TIMEOUTS.iter().position(|known| *known == seconds);
        let mut labels: Vec<String> = TIMEOUTS.iter().map(|name| tr(name).to_owned()).collect();
        let mut times = RULE_TIMEOUTS.to_vec();
        if chosen.is_none() {
            labels.push(trn("{n} second", "{n} seconds", seconds as usize));
            times.push(seconds);
        }
        part = part.child(form::dropdown(
            w,
            Drop::RuleTimeout,
            labels,
            chosen.unwrap_or(RULE_TIMEOUTS.len()),
            times
                .into_iter()
                .map(|time| form::act(AutoModInput::Timeout(Some(time)), send))
                .collect(),
            moderates,
        ));
    }
    part
}

fn leaves_alone(w: &Window, core: &ServerSettings, draft: &RuleDraft) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let roles: Vec<(String, String)> = app
        .server_roles(&core.server)
        .into_iter()
        .map(|role| (role.id, role.name))
        .collect();
    let channels: Vec<(String, String)> = [false, true]
        .into_iter()
        .flat_map(|voice| {
            app.settings_channels(&core.server, voice)
                .into_iter()
                .map(move |(id, name)| (id, if voice { name } else { format!("#{name}") }))
        })
        .collect();
    col()
        .w_full()
        .gap(20.0)
        .child(form::group([
            form::heading(look, tr("Allow certain roles")),
            form::note(
                look,
                tr("The rule doesn't apply to members with these roles."),
            ),
            pick::pick(
                w,
                Drop::RuleRoles,
                tr("Choose roles"),
                &roles,
                &draft.rule.exempt_roles,
                AutoModInput::Role,
            ),
        ]))
        .child(form::group([
            form::heading(look, tr("Allow certain channels")),
            form::note(look, tr("The rule doesn't apply in these channels.")),
            pick::pick(
                w,
                Drop::RuleChannels,
                tr("Choose channels"),
                &channels,
                &draft.rule.exempt_channels,
                AutoModInput::Channel,
            ),
        ]))
}
