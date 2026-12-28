//! Server Settings > Integrations: incoming webhooks (with create and delete
//! confirmation) and connected bots/apps.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, IntegrationsPage, ServerExtraInput, ServerSettings, SettingsAction,
};
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, row, text};

use super::{Drop, over};
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::{Look, type_},
    widgets::{Kind, button, line, small_button},
    window::Window,
};

/// What an integration is of, whose names aren't translated but Discord's own.
fn integration_kind(kind: &str) -> &str {
    match kind {
        "discord" => tr("Application"),
        "twitch" => "Twitch",
        "youtube" => "YouTube",
        other => other,
    }
}

fn webhook_kind(kind: u8) -> &'static str {
    match kind {
        1 => tr("Incoming"),
        2 => tr("Channel Follower"),
        3 => tr("Application"),
        _ => tr("Webhook"),
    }
}

pub fn integrations(w: &Window, core: &ServerSettings, page: &IntegrationsPage) -> El {
    let look = &w.look;
    let mut body = col().w_full().gap(20.0);

    if let Some(webhooks) = &page.webhooks {
        body = body.child(webhooks_section(w, core, page, webhooks));
    }
    if let Some(list) = &page.integrations {
        body = body.child(bots_section(look, list));
    }
    if page.webhooks.is_none() && page.integrations.is_none() {
        body = body.child(form::note(
            look,
            tr("You do not have permission to manage integrations or webhooks here."),
        ));
    }
    body
}

fn webhooks_section(
    w: &Window,
    core: &ServerSettings,
    page: &IntegrationsPage,
    webhooks: &[icebreak_protocol::chat::ServerWebhook],
) -> El {
    let look = &w.look;
    let channels = w.client.app.settings_channels(&core.server, false);
    let mut section = col()
        .w_full()
        .gap(12.0)
        .child(form::heading(
            look,
            &fill(tr("Webhooks ({0})"), &[&webhooks.len()]),
        ))
        .child(form::note(
            look,
            tr("Webhooks post messages into a text channel from other apps or scripts."),
        ));

    if !channels.is_empty() {
        let labels: Vec<String> = channels
            .iter()
            .map(|(_, name)| format!("#{name}"))
            .collect();
        let chosen = page
            .new_channel
            .as_deref()
            .and_then(|id| channels.iter().position(|(c, _)| c == id))
            .unwrap_or(0);
        let actions: Vec<form::Press> = channels
            .iter()
            .map(|(id, _)| {
                form::act(ServerExtraInput::WebhookChannel(id.clone()), |value| {
                    Action::Settings(SettingsAction::ServerExtra(value))
                })
            })
            .collect();
        section = section.child(
            col()
                .w_full()
                .gap(10.0)
                .child(form::heading(look, tr("New Webhook")))
                .child(form::field(
                    look,
                    &w.server_settings_ui.webhook_name.edit,
                    "server-settings/integrations/webhook-name",
                    tr("Webhook Name"),
                    tr("Spidey Bot"),
                    |w| &mut w.server_settings_ui.webhook_name.edit,
                ))
                .child(form::dropdown(
                    w,
                    Drop::WebhookChannel,
                    labels,
                    chosen,
                    actions,
                    !page.busy,
                ))
                .child(row().w_full().child(small_button(
                    look,
                    "server-settings/integrations/create-webhook",
                    if page.busy {
                        tr("Working...")
                    } else {
                        tr("New Webhook")
                    },
                    Kind::Primary,
                    |w| {
                        w.dispatch(Action::Settings(SettingsAction::ServerExtra(
                            ServerExtraInput::CreateWebhook,
                        )));
                    },
                ))),
        );
    }

    if webhooks.is_empty() {
        section = section.child(form::note(look, tr("No webhooks yet.")));
    } else {
        for hook in webhooks {
            let channel_name = hook
                .channel_id
                .as_deref()
                .and_then(|id| channels.iter().find(|(c, _)| c == id))
                .map(|(_, name)| format!("#{name}"))
                .unwrap_or_else(|| tr("Unknown channel").to_owned());
            let delete_id = hook.id.clone();
            let meta = format!("{} · {}", webhook_kind(hook.kind), channel_name);
            section = section.child(
                row()
                    .key(format!("server-settings/webhook/{}", hook.id))
                    .w_full()
                    .padding(12.0)
                    .gap(12.0)
                    .items_center()
                    .radius(8.0)
                    .fill(look.raised)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(
                                text(hook.name.clone())
                                    .font(type_::NAME)
                                    .color(look.text)
                                    .truncate(),
                            )
                            .child(text(meta).font(type_::SMALL).color(look.muted).truncate()),
                    )
                    .child(small_button(
                        look,
                        format!("server-settings/webhook/{}/delete", hook.id),
                        tr("Delete"),
                        Kind::Danger,
                        move |w| {
                            w.dispatch(Action::Settings(SettingsAction::ServerExtra(
                                ServerExtraInput::DeleteWebhook(delete_id.clone()),
                            )));
                        },
                    )),
            );
        }
    }
    section
}

fn bots_section(look: &Look, list: &[icebreak_protocol::chat::ServerIntegration]) -> El {
    let mut section = col()
        .w_full()
        .gap(10.0)
        .child(line(look))
        .child(form::heading(
            look,
            &fill(tr("Bots & Apps ({0})"), &[&list.len()]),
        ));
    if list.is_empty() {
        return section.child(form::note(look, tr("No integrations connected.")));
    }
    for item in list {
        let mut details = integration_kind(&item.kind).to_owned();
        if let Some(account) = &item.account_name
            && *account != item.name
        {
            details.push_str(" · ");
            details.push_str(account);
        }
        details.push_str(" · ");
        details.push_str(if item.enabled {
            tr("Enabled")
        } else {
            tr("Disabled")
        });
        section = section.child(
            col()
                .key(format!("server-settings/integration/{}", item.id))
                .w_full()
                .padding(12.0)
                .gap(2.0)
                .radius(8.0)
                .fill(look.raised)
                .child(
                    text(item.name.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(details)
                        .font(type_::SMALL)
                        .color(look.muted)
                        .truncate(),
                ),
        );
    }
    section
}

pub fn confirm_delete_dialog(w: &Window, page: &IntegrationsPage) -> El {
    let look = &w.look;
    let name = page
        .confirm
        .as_deref()
        .and_then(|id| page.webhook(id))
        .map(|hook| hook.name.as_str())
        .unwrap_or_default();
    let card = col()
        .key("server-settings/webhook-delete-dialog")
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(14.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, tr("Delete Webhook")))
        .child(form::note(
            look,
            &fill(
                tr("Are you sure you want to delete webhook \"{0}\"?"),
                &[&name],
            ),
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(rune::el().grow(1.0))
                .child(button(
                    look,
                    "server-settings/webhook-delete/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| {
                        w.dispatch(Action::Settings(SettingsAction::ServerExtra(
                            ServerExtraInput::Cancel,
                        )));
                    }),
                ))
                .child(button(
                    look,
                    "server-settings/webhook-delete/confirm",
                    tr("Delete Webhook"),
                    Kind::Danger,
                    Some(|w| {
                        w.dispatch(Action::Settings(SettingsAction::ServerExtra(
                            ServerExtraInput::ConfirmDelete,
                        )));
                    }),
                )),
        );
    over(look, card)
}
