//! Server Settings > Server Template: what a template copies beside making
//! one from the server, or the one it has: its link, Sync once the server
//! has changed since, and Delete, which asks first.

use icebreak_app_state::{Action, ServerExtraInput, SettingsAction, TemplatePage};
use icebreak_protocol::chat::ServerTemplate;
use icebreak_text::i18n::{fill, later, tr};
use rune::{Color, El, Icon, col, row, text};

use super::{columns, over};
use icebreak_rune_kit::{
    form, icons,
    look::{Look, rgb, type_},
    widgets::{Kind, button, button_with},
    window::Window,
};

/// A template's description, as Discord caps it.
const DESCRIPTION: i64 = 120;

const COPIED: [&str; 3] = [
    later("Channels and channel topics"),
    later("Roles and permissions"),
    later("Default server settings"),
];
const NOT_COPIED: [&str; 3] = [
    later("Messages or any content"),
    later("Members or bots"),
    later("Your server icon, Boosts or other perks"),
];

fn send(input: ServerExtraInput) -> Action {
    Action::Settings(SettingsAction::ServerExtra(input))
}

pub fn template(w: &Window, page: &TemplatePage) -> El {
    let own = match &page.template {
        Some(existing) => card(w, page, existing),
        None => making(w, page),
    };
    columns::across(w, vec![about(&w.look), own])
}

fn about(look: &Look) -> El {
    let list = |title: &str, icon: &'static Icon, ink: Color, lines: [&'static str; 3]| {
        let mut list = col()
            .grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .gap(12.0)
            .child(form::heading(look, title));
        for line in lines {
            list = list.child(
                row()
                    .w_full()
                    .gap(10.0)
                    .child(icons::draw(icon, 18.0, ink))
                    .child(
                        text(tr(line))
                            .font(type_::ROW)
                            .color(look.text)
                            .grow(1.0)
                            .wrap(),
                    ),
            );
        }
        list
    };
    col()
        .w_full()
        .gap(20.0)
        .child(form::note(
            look,
            tr(
                "A server template is an easy way to share your server setup and help anyone create a server instantly. When someone uses your server template link, they create a new server pre-filled with the same channels, roles, permissions and settings as yours.",
            ),
        ))
        .child(
            row()
                .w_full()
                .gap(24.0)
                .items_start()
                .child(list(
                    tr("Templates will copy:"),
                    &icons::CHECK,
                    rgb(super::moderation::GREEN),
                    COPIED,
                ))
                .child(list(
                    tr("Templates will not copy:"),
                    &icons::X,
                    look.danger,
                    NOT_COPIED,
                )),
        )
}

fn making(w: &Window, page: &TemplatePage) -> El {
    let look = &w.look;
    let left = DESCRIPTION - page.new_description.chars().count() as i64;
    col()
        .w_full()
        .gap(20.0)
        .child(form::group([
            form::heading(look, tr("Template Title")),
            form::note(look, tr("Who is this server for?")),
            form::field(
                look,
                &w.server_settings_ui.template_name.edit,
                "server-settings/template/name",
                tr("Template Title"),
                tr("E.g. School Club, Artists' Community"),
                |w| &mut w.server_settings_ui.template_name.edit,
            ),
        ]))
        .child(form::group([
            form::heading(look, tr("Template Description")),
            columns::area(
                look,
                &w.server_settings_ui.template_desc.edit,
                "server-settings/template/description",
                tr("Template Description"),
                tr("What can people do in this server?"),
                88.0,
                |w| &mut w.server_settings_ui.template_desc.edit,
            ),
            form::left(look, left),
        ]))
        .child(
            row().w_full().child(button(
                look,
                "server-settings/template/create",
                if page.busy {
                    tr("Generating...")
                } else {
                    tr("Generate Template")
                },
                Kind::Primary,
                page.ready()
                    .then_some(|w: &mut Window| w.dispatch(send(ServerExtraInput::CreateTemplate))),
            )),
        )
}

fn card(w: &Window, page: &TemplatePage, existing: &ServerTemplate) -> El {
    let look = &w.look;
    let link = format!("https://discord.new/{}", existing.code);
    let mut card = col()
        .key("server-settings/template/card")
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .radius(8.0)
        .fill(look.raised)
        .child(
            text(existing.name.clone())
                .font(type_::TITLE)
                .color(look.text)
                .w_full()
                .wrap(),
        );
    if !existing.description.is_empty() {
        card = card.child(
            text(existing.description.clone())
                .font(type_::BODY)
                .color(look.secondary)
                .w_full()
                .wrap(),
        );
    }
    card = card.child(form::note(
        look,
        &fill(
            tr("Created by {0} · Used {1} times"),
            &[&existing.creator_name, &existing.usage_count],
        ),
    ));
    let copied = link.clone();
    card = card.child(
        row()
            .w_full()
            .h(40.0)
            .pl(12.0)
            .pr(4.0)
            .gap(8.0)
            .items_center()
            .radius(6.0)
            .fill(look.field)
            .child(
                text(link)
                    .font(type_::ROW)
                    .color(look.text)
                    .grow(1.0)
                    .truncate(),
            )
            .child(
                row()
                    .key("server-settings/template/copy")
                    .role("button")
                    .label(tr("Copy"))
                    .help(tr("Copy the template's link"))
                    .focusable(true)
                    .size(32.0, 32.0)
                    .center()
                    .radius(6.0)
                    .hover(look.hover)
                    .on_press(move |_w: &mut Window, tx: &mut rune::Tx| {
                        tx.copy(copied.clone());
                    })
                    .child(icons::draw(&icons::COPY, 16.0, look.secondary)),
            ),
    );
    let mut actions = row().w_full().gap(8.0).items_center();
    if existing.is_dirty {
        card = card.child(
            text(tr("Out of sync with current server settings."))
                .font(type_::SMALL)
                .color(look.danger)
                .w_full()
                .wrap(),
        );
        actions = actions.child(button_with(
            look,
            "server-settings/template/sync",
            if page.busy {
                tr("Syncing...")
            } else {
                tr("Sync Template")
            },
            Kind::Primary,
            !page.busy,
            |w| w.dispatch(send(ServerExtraInput::SyncTemplate)),
        ));
    } else {
        card = card.child(form::note(
            look,
            tr("The template has everything the server has now."),
        ));
    }
    card.child(actions.child(button_with(
        look,
        "server-settings/template/delete",
        tr("Delete Template"),
        Kind::Danger,
        !page.busy,
        |w| w.dispatch(send(ServerExtraInput::DeleteTemplate)),
    )))
}

pub fn confirm_delete_dialog(w: &Window, page: &TemplatePage) -> El {
    let look = &w.look;
    let name = page
        .template
        .as_ref()
        .map(|t| t.name.as_str())
        .unwrap_or_default();
    let card = col()
        .key("server-settings/template-delete-dialog")
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(14.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, tr("Delete Template")))
        .child(form::note(
            look,
            &fill(
                tr("Are you sure you want to delete template \"{0}\"?"),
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
                    "server-settings/template-delete/cancel",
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
                    "server-settings/template-delete/confirm",
                    tr("Delete Template"),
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
