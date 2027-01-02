//! Integrations' bots, apps and services: who added each and when, what it
//! is, and Manage with what it may do, its settings and Remove.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{IntegrationsPage, ServerExtraInput, ServerSettings};
use icebreak_protocol::chat::ServerIntegration;
use icebreak_rune_kit::{
    form, icons,
    look::{Look, type_},
    widgets::{Kind, small_button},
    window::Window,
};
use icebreak_text::{
    clock,
    i18n::{fill, tr},
};
use rune::{El, col, row, text};

use super::{card, commands, head, made_by, section, send, service};

/// What an integration is of, whose names aren't translated but Discord's own.
fn integration_kind(kind: &str) -> &str {
    match kind {
        "discord" => tr("Application"),
        "twitch" => "Twitch",
        "youtube" => "YouTube",
        "guild_subscription" => tr("Role subscriptions"),
        other => other,
    }
}

fn badge(look: &Look, icon: &'static rune::Icon, words: &str) -> El {
    row()
        .h(26.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(5.0)
        .fill(look.field)
        .child(icons::draw(icon, 14.0, look.secondary))
        .child(text(words.to_owned()).font(type_::SMALL).color(look.text))
}

/// Bots and Apps, and the services connected.
pub fn bots(
    w: &Window,
    core: &ServerSettings,
    page: &IntegrationsPage,
    apps: &[ServerIntegration],
    room: f32,
) -> El {
    section(
        &w.look,
        &fill(tr("Bots and Apps ({0})"), &[&apps.len()]),
        tr("Apps and services this server uses, and who added them."),
        apps.iter()
            .map(|app| bot(w, core, page, app))
            .chain(
                page.connectable()
                    .map(|account| service::connect(w, page, account)),
            )
            .collect(),
        room,
        tr("No integrations connected."),
    )
}

fn bot(w: &Window, core: &ServerSettings, page: &IntegrationsPage, app: &ServerIntegration) -> El {
    let look = &w.look;
    let key = format!("server-settings/integration/{}", app.id);
    let by = app.user.as_ref().map(|user| user.name.as_str());
    let open = page.managing.as_deref() == Some(app.id.as_str());
    let id = app.id.clone();
    let mut badges = row().w_full().gap(8.0).flex_wrap();
    if app.bot.is_some() {
        badges = badges.child(badge(
            look,
            &icons::BOT,
            if app.verified {
                tr("Verified Bot")
            } else {
                tr("Bot")
            },
        ));
    } else {
        badges = badges.child(badge(look, &icons::APPS, integration_kind(&app.kind)));
    }
    if app.has_commands() {
        badges = badges.child(badge(look, &icons::SLASH, tr("Commands")));
    }
    if !app.enabled {
        badges = badges.child(badge(look, &icons::PAUSE, tr("Disabled")));
    }
    let card = card(look, key.clone())
        .child(
            head(
                w,
                app.icon.as_deref(),
                &app.name,
                vec![made_by(
                    tr("Added on {0} by {1}"),
                    &app.id,
                    by,
                    tr("Added on {0}"),
                )],
            )
            .child(small_button(
                look,
                format!("{key}/manage"),
                if open { tr("Close") } else { tr("Manage") },
                Kind::Plain,
                move |w| {
                    w.dispatch(send(ServerExtraInput::Manage((!open).then(|| id.clone()))));
                },
            )),
        )
        .child(badges);
    if open {
        card.child(manage(w, core, page, app, &key))
    } else {
        card
    }
}

/// What an app says of itself and was authorized for, or a service's
/// account and subscribers, then Remove.
fn manage(
    w: &Window,
    core: &ServerSettings,
    page: &IntegrationsPage,
    app: &ServerIntegration,
    key: &str,
) -> El {
    let look = &w.look;
    let fact = |name: &str, value: String| {
        row()
            .w_full()
            .gap(12.0)
            .items_start()
            .child(
                text(name.to_owned())
                    .font(type_::SMALL)
                    .color(look.muted)
                    .w(120.0),
            )
            .child(
                text(value)
                    .font(type_::SMALL)
                    .color(look.text)
                    .grow(1.0)
                    .w(0.0)
                    .wrap(),
            )
    };
    let mut facts = col()
        .w_full()
        .pt(12.0)
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], look.line);
    if !app.description.is_empty() {
        facts = facts.child(
            text(app.description.clone())
                .font(type_::CONTEXT)
                .color(look.text)
                .w_full()
                .wrap(),
        );
    }
    if let Some(account) = app.account_name.as_ref().filter(|name| **name != app.name) {
        facts = facts.child(fact(tr("Account"), account.clone()));
    }
    if let Some(bot) = &app.bot {
        facts = facts.child(fact(tr("Bot's user ID"), bot.clone()));
    }
    if !app.scopes.is_empty() {
        facts = facts.child(fact(tr("Authorized for"), app.scopes.join(", ")));
    }
    if let Some(count) = app.subscribers {
        facts = facts.child(fact(tr("Subscribers"), count.to_string()));
    }
    let role = app.role.as_ref().and_then(|id| {
        let roles = w.client.app.server_roles(&core.server);
        roles.into_iter().find(|role| role.id == *id)
    });
    if let Some(role) = role {
        facts = facts.child(fact(tr("Subscribers' role"), role.name));
    }
    if let Some(at) = app.synced {
        facts = facts.child(fact(tr("Last synced"), clock::day(at / 1000)));
    }
    if let Some(rules) = app.rules {
        facts = facts.child(service::rules(w, page, rules, key));
    }
    if app.has_commands() {
        facts = facts.child(commands::commands(w, core, page, app));
    }
    facts.child(row().w_full().justify_end().child(form::gated(
        !page.busy,
        look,
        format!("{key}/remove"),
        tr("Remove Integration"),
        Kind::Danger,
        |w| w.dispatch(send(ServerExtraInput::RemoveIntegration)),
    )))
}
