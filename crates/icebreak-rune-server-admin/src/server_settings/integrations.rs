//! Server Settings > Integrations: the webhooks, each renamed, moved, copied
//! and deleted from its card; the channels followed; and the bots, apps and
//! services with who added them and, under Manage, what they may do and
//! Remove. The three stand side by side on a wide page, their cards in
//! columns.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, IntegrationsPage, ServerExtraInput, ServerSettings, SettingsAction, WebhookDraft,
};
use icebreak_protocol::chat::{ServerPicture, ServerWebhook};
use icebreak_text::{
    clock,
    i18n::{fill, tr},
};
use rune::{El, SurfaceFit, col, el, row, text};

mod apps;
mod commands;
mod service;

use super::{
    Drop,
    chips::{across, grid},
    over,
    state::WindowServerSettingsState,
};
use icebreak_rune_kit::{
    form, icons,
    look::{Look, type_},
    pictures::image_fit,
    sheet,
    widgets::{Kind, avatar, button, small_button},
    window::Window,
};

/// The narrowest a card gets, and the room between cards and between the
/// page's parts.
const CARD: f32 = 360.0;
const GAP: f32 = 12.0;
const BETWEEN: f32 = 40.0;

/// A Channel Follower's webhook: its `kind`.
const FOLLOWER: u8 = 2;

fn send(input: ServerExtraInput) -> Action {
    Action::Settings(SettingsAction::ServerExtra(input))
}

/// When something was made, from its Discord id, in Unix seconds.
fn made(id: &str) -> u64 {
    super::people::created(id) / 1000
}

pub fn integrations(w: &Window, core: &ServerSettings, page: &IntegrationsPage) -> El {
    let look = &w.look;
    if page.webhooks.is_none() && page.integrations.is_none() {
        return form::note(
            look,
            tr("You do not have permission to manage integrations or webhooks here."),
        );
    }
    let room = sheet::wide_room(w);
    let channels = w.client.app.settings_channels(&core.server, false);
    let mut parts: Vec<Box<dyn Fn(f32) -> El + '_>> = Vec::new();
    let channels = &channels;
    if let Some(hooks) = &page.webhooks {
        parts.push(Box::new(move |room| {
            webhooks(w, page, hooks, channels, room)
        }));
        parts.push(Box::new(move |room| {
            followed(w, page, hooks, channels, room)
        }));
    }
    if let Some(list) = &page.integrations {
        parts.push(Box::new(move |room| apps::bots(w, core, page, list, room)));
    }
    let count = across(room, 460.0, BETWEEN).min(parts.len());
    if count < parts.len() {
        return col()
            .w_full()
            .gap(28.0)
            .children(parts.iter().map(|part| part(room)));
    }
    let width = (room - (count - 1) as f32 * BETWEEN) / count as f32;
    row()
        .w_full()
        .gap(BETWEEN)
        .items_start()
        .children(parts.iter().map(|part| col().w(width).child(part(width))))
}

/// A part of the page: its name and what it holds, over its cards.
fn section(look: &Look, title: &str, note: &str, cards: Vec<El>, room: f32, none: &str) -> El {
    let section = col()
        .w_full()
        .gap(12.0)
        .child(text(title.to_owned()).font(type_::TITLE).color(look.text))
        .child(form::note(look, note));
    if cards.is_empty() {
        return section.child(form::note(look, none));
    }
    let columns = across(room, CARD, GAP).min(cards.len());
    section.child(grid(cards, columns, GAP))
}

fn card(look: &Look, key: String) -> El {
    col()
        .key(key)
        .w_full()
        .padding(14.0)
        .gap(12.0)
        .radius(8.0)
        .fill(look.raised)
}

/// A card's picture, name and a line or two about it, with what's at its
/// end.
fn head(w: &Window, picture: Option<&str>, name: &str, about: Vec<String>) -> El {
    let look = &w.look;
    row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(avatar(w, picture, name, 44.0, None, look.raised))
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(2.0)
                .child(
                    text(name.to_owned())
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .children(about.into_iter().map(|line| {
                    text(line)
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .truncate()
                })),
        )
}

fn channel_name(channels: &[(String, String)], id: Option<&str>) -> String {
    id.and_then(|id| channels.iter().find(|(known, _)| known == id))
        .map_or_else(
            || tr("Unknown channel").to_owned(),
            |(_, name)| format!("#{name}"),
        )
}

/// "Created on 2 March 2026 by bob".
fn made_by(look_for: &str, id: &str, by: Option<&str>, unknown: &str) -> String {
    let day = clock::day(made(id));
    match by {
        Some(name) => fill(look_for, &[&day, &name]),
        None => fill(unknown, &[&day]),
    }
}

/// Webhooks: a card that makes one, then each of those posting from
/// outside.
fn webhooks(
    w: &Window,
    page: &IntegrationsPage,
    hooks: &[ServerWebhook],
    channels: &[(String, String)],
    room: f32,
) -> El {
    let look = &w.look;
    let mut cards = Vec::new();
    if !channels.is_empty() {
        cards.push(new_webhook(w, page, channels));
    }
    let own = hooks.iter().filter(|hook| hook.kind != FOLLOWER);
    let count = own.clone().count();
    cards.extend(own.map(|hook| webhook(w, page, hook, channels)));
    section(
        look,
        &fill(tr("Webhooks ({0})"), &[&count]),
        tr("Webhooks post messages into a text channel from other apps or scripts."),
        cards,
        room,
        tr("No webhooks yet."),
    )
}

fn channel_choice(
    w: &Window,
    drop: Drop,
    channels: &[(String, String)],
    chosen: Option<&str>,
    input: fn(String) -> ServerExtraInput,
    enabled: bool,
) -> El {
    form::dropdown(
        w,
        drop,
        channels
            .iter()
            .map(|(_, name)| format!("#{name}"))
            .collect(),
        chosen
            .and_then(|id| channels.iter().position(|(known, _)| known == id))
            .unwrap_or(0),
        channels
            .iter()
            .map(|(id, _)| form::act(input(id.clone()), send))
            .collect(),
        enabled,
    )
}

fn new_webhook(w: &Window, page: &IntegrationsPage, channels: &[(String, String)]) -> El {
    let look = &w.look;
    card(look, "server-settings/integrations/new-webhook".to_owned())
        .child(form::heading(look, tr("New Webhook")))
        .child(form::field(
            look,
            &w.server_settings_ui.webhook_name.edit,
            "server-settings/integrations/webhook-name",
            tr("Webhook Name"),
            tr("Spidey Bot"),
            |w| &mut w.server_settings_ui.webhook_name.edit,
        ))
        .child(channel_choice(
            w,
            Drop::WebhookChannel,
            channels,
            page.new_channel.as_deref(),
            ServerExtraInput::WebhookChannel,
            !page.busy,
        ))
        .child(row().child(form::gated(
            !page.busy,
            look,
            "server-settings/integrations/create-webhook",
            if page.busy {
                tr("Working...")
            } else {
                tr("Create Webhook")
            },
            Kind::Primary,
            |w| w.dispatch(send(ServerExtraInput::CreateWebhook)),
        )))
}

fn webhook(
    w: &Window,
    page: &IntegrationsPage,
    hook: &ServerWebhook,
    channels: &[(String, String)],
) -> El {
    let look = &w.look;
    let key = format!("server-settings/webhook/{}", hook.id);
    let by = hook.user.as_ref().map(|user| user.name.as_str());
    let card = card(look, key.clone()).child(head(
        w,
        Some(&hook.avatar),
        &hook.name,
        vec![
            channel_name(channels, hook.channel_id.as_deref()),
            made_by(
                tr("Created on {0} by {1}"),
                &hook.id,
                by,
                tr("Created on {0}"),
            ),
        ],
    ));
    if let Some(draft) = page.editing.as_ref().filter(|draft| draft.id == hook.id) {
        return card.child(editing(w, page, draft, channels, &key));
    }
    let edited = hook.id.clone();
    let mut buttons = row().w_full().gap(8.0).items_center();
    // Only an incoming webhook has a token to post with.
    if let Some(token) = &hook.token {
        let url = format!("https://discord.com/api/webhooks/{}/{token}", hook.id);
        buttons = buttons.child(
            row()
                .key(format!("{key}/copy"))
                .role("button")
                .label(tr("Copy Webhook URL"))
                .focusable(true)
                .h(30.0)
                .px(10.0)
                .gap(6.0)
                .center()
                .radius(6.0)
                .fill(look.button())
                .hover(look.lift(look.button()))
                .child(icons::draw(&icons::COPY, 14.0, look.text))
                .child(
                    text(tr("Copy Webhook URL"))
                        .font(type_::SMALL)
                        .color(look.text),
                )
                .on_press(move |_: &mut Window, tx: &mut rune::Tx| tx.copy(url.clone())),
        );
    }
    card.child(
        buttons
            .child(el().grow(1.0))
            .child(icons::icon_button(
                look,
                format!("{key}/edit"),
                &icons::PENCIL,
                tr("Edit Webhook"),
                Kind::Plain,
                move |w| w.dispatch(send(ServerExtraInput::EditWebhook(Some(edited.clone())))),
            ))
            .child(delete(look, &key, &hook.id, tr("Delete Webhook"))),
    )
}

fn delete(look: &Look, key: &str, id: &str, label: &str) -> El {
    let id = id.to_owned();
    icons::icon_button(
        look,
        format!("{key}/delete"),
        &icons::TRASH,
        label,
        Kind::Danger,
        move |w| w.dispatch(send(ServerExtraInput::DeleteWebhook(id.clone()))),
    )
}

/// A webhook's fields, open in its card.
fn editing(
    w: &Window,
    page: &IntegrationsPage,
    draft: &WebhookDraft,
    channels: &[(String, String)],
    key: &str,
) -> El {
    let look = &w.look;
    col()
        .w_full()
        .gap(10.0)
        .child(picture(w, page, draft, key))
        .child(form::field(
            look,
            &w.server_settings_ui.webhook_rename.edit,
            "server-settings/integrations/webhook-rename",
            tr("Webhook Name"),
            tr("Webhook Name"),
            |w| &mut w.server_settings_ui.webhook_rename.edit,
        ))
        .child(channel_choice(
            w,
            Drop::WebhookMove,
            channels,
            Some(&draft.channel),
            ServerExtraInput::WebhookMove,
            !page.busy,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(small_button(
                    look,
                    format!("{key}/cancel"),
                    tr("Cancel"),
                    Kind::Plain,
                    |w| w.dispatch(send(ServerExtraInput::EditWebhook(None))),
                ))
                .child(form::gated(
                    page.edited() && !page.busy,
                    look,
                    format!("{key}/save"),
                    if page.busy {
                        tr("Saving...")
                    } else {
                        tr("Save Changes")
                    },
                    Kind::Primary,
                    |w| w.dispatch(send(ServerExtraInput::SaveWebhook)),
                )),
        )
}

/// The webhook's picture as it will be, with what changes it.
fn picture(w: &Window, page: &IntegrationsPage, draft: &WebhookDraft, key: &str) -> El {
    let look = &w.look;
    let own = page
        .webhook(&draft.id)
        .is_some_and(|hook| hook.avatar.contains("/avatars/") && !hook.avatar.contains("/embed/"));
    let (shown, has) = match &draft.picture {
        Some(Some(picked)) => (image_fit(&picked.preview, SurfaceFit::Fill), true),
        Some(None) => (None, false),
        None => (
            page.webhook(&draft.id)
                .and_then(|hook| w.icon(Some(&hook.avatar), 44.0, 22.0)),
            own,
        ),
    };
    let shown = shown.map_or_else(
        || avatar(w, None, &draft.name, 44.0, None, look.raised),
        |picture| picture.size(44.0, 44.0).radius(22.0),
    );
    let mut line = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(shown)
        .child(form::gated(
            !page.busy,
            look,
            format!("{key}/picture"),
            tr("Choose Image"),
            Kind::Plain,
            |w| w.pick_server_picture(ServerPicture::Webhook),
        ));
    if has {
        line = line.child(form::gated(
            !page.busy,
            look,
            format!("{key}/picture-remove"),
            tr("Remove Image"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::RemoveServerPicture(
                    ServerPicture::Webhook,
                )));
            },
        ));
    }
    line
}

/// Channels Followed: the announcement channels of other servers whose
/// posts come here.
fn followed(
    w: &Window,
    page: &IntegrationsPage,
    hooks: &[ServerWebhook],
    channels: &[(String, String)],
    room: f32,
) -> El {
    let look = &w.look;
    let cards: Vec<El> = hooks
        .iter()
        .filter(|hook| hook.kind == FOLLOWER)
        .map(|hook| {
            let key = format!("server-settings/webhook/{}", hook.id);
            let from = match &hook.source {
                Some((server, channel)) => format!("{server} #{channel}"),
                None => hook.name.clone(),
            };
            let by = hook.user.as_ref().map(|user| user.name.as_str());
            let to = channel_name(channels, hook.channel_id.as_deref());
            let editing = page.editing.as_ref().filter(|draft| draft.id == hook.id);
            let card = card(look, key.clone()).child(
                head(
                    w,
                    Some(&hook.avatar),
                    &from,
                    vec![
                        fill(tr("Posts to {}"), &[&to]),
                        made_by(
                            tr("Followed on {0} by {1}"),
                            &hook.id,
                            by,
                            tr("Followed on {0}"),
                        ),
                    ],
                )
                .children(editing.is_none().then(|| {
                    let id = hook.id.clone();
                    icons::icon_button(
                        look,
                        format!("{key}/edit"),
                        &icons::PENCIL,
                        tr("Edit followed channel"),
                        Kind::Plain,
                        move |w| w.dispatch(send(ServerExtraInput::EditWebhook(Some(id.clone())))),
                    )
                }))
                .children(
                    editing
                        .is_none()
                        .then(|| delete(look, &key, &hook.id, tr("Unfollow"))),
                ),
            );
            match editing {
                Some(draft) => card.child(self::editing(w, page, draft, channels, &key)),
                None => card,
            }
        })
        .collect();
    section(
        look,
        &fill(tr("Channels Followed ({0})"), &[&cards.len()]),
        tr(
            "Follow an announcement channel in another server, and what it publishes is posted here.",
        ),
        cards,
        room,
        tr("No channels followed yet."),
    )
}

pub fn confirm_delete_dialog(w: &Window, page: &IntegrationsPage) -> El {
    let look = &w.look;
    let hook = page.confirm.as_deref().and_then(|id| page.webhook(id));
    let (title, question, confirm) = if page.removing {
        let app = page.managed();
        let name = app.map_or("", |app| app.name.as_str());
        let question = if app.is_some_and(|app| app.bot.is_some()) {
            tr(
                "Are you sure you want to remove {0}? Its bot leaves the server and its webhooks are deleted.",
            )
        } else {
            tr("Are you sure you want to remove {0}? Its webhooks are deleted with it.")
        };
        (
            tr("Remove Integration"),
            fill(question, &[&name]),
            tr("Remove Integration"),
        )
    } else if hook.is_some_and(|hook| hook.kind == FOLLOWER) {
        let name = hook.map_or("", |hook| hook.name.as_str());
        (
            tr("Unfollow"),
            fill(tr("Are you sure you want to unfollow {0}?"), &[&name]),
            tr("Unfollow"),
        )
    } else {
        let name = hook.map_or("", |hook| hook.name.as_str());
        (
            tr("Delete Webhook"),
            fill(
                tr("Are you sure you want to delete webhook \"{0}\"?"),
                &[&name],
            ),
            tr("Delete Webhook"),
        )
    };
    let card = col()
        .key("server-settings/webhook-delete-dialog")
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(14.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, title))
        .child(form::note(look, &question))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(button(
                    look,
                    "server-settings/webhook-delete/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w: &mut Window| w.dispatch(send(ServerExtraInput::Cancel))),
                ))
                .child(button(
                    look,
                    "server-settings/webhook-delete/confirm",
                    confirm,
                    Kind::Danger,
                    Some(|w: &mut Window| w.dispatch(send(ServerExtraInput::ConfirmDelete))),
                )),
        );
    over(look, card)
}
