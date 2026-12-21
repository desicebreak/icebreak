//! Server Settings > Server Template: generate a template from the server,
//! inspect/sync it when dirty, copy its link, or delete it with confirmation.

use icebreak_app_state::{Action, ServerExtraInput, SettingsAction, TemplatePage};
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, row, text};

use super::over;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, button, small_button},
    window::Window,
};

pub fn template(w: &Window, page: &TemplatePage) -> El {
    let look = &w.look;
    let mut body = col()
        .w_full()
        .gap(20.0)
        .child(form::title(look, tr("Server Template")))
        .child(form::note(
            look,
            tr("Templates capture channels, categories, roles, and settings so others can start a server with the same layout."),
        ));

    if let Some(existing) = &page.template {
        let link = format!("https://discord.new/{}", existing.code);
        let mut card = col()
            .key("server-settings/template/card")
            .w_full()
            .padding(16.0)
            .gap(10.0)
            .radius(8.0)
            .fill(look.rail)
            .child(
                text(existing.name.clone())
                    .font(type_::NAME)
                    .color(look.text),
            );
        if !existing.description.is_empty() {
            card = card.child(form::note(look, &existing.description));
        }
        let meta = fill(
            tr("Created by {0} · Used {1} times"),
            &[&existing.creator_name, &existing.usage_count],
        );
        card = card.child(form::note(look, &meta));
        if existing.is_dirty {
            card = card.child(
                text(tr("Out of sync with current server settings.").to_owned())
                    .font(type_::SMALL)
                    .color(look.danger),
            );
        }
        let link_copy = link.clone();
        card = card.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .padding(8.0)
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
                        .focusable(true)
                        .h(28.0)
                        .px(10.0)
                        .center()
                        .radius(6.0)
                        .fill(look.raised)
                        .hover(look.hover)
                        .on_press(move |_w: &mut Window, tx: &mut rune::Tx| {
                            tx.copy(link_copy.clone());
                        })
                        .child(text(tr("Copy")).font(type_::SMALL).color(look.text)),
                ),
        );
        let mut actions = row().w_full().gap(8.0);
        if existing.is_dirty {
            actions = actions.child(small_button(
                look,
                "server-settings/template/sync",
                if page.busy {
                    tr("Syncing...")
                } else {
                    tr("Sync Template")
                },
                Kind::Primary,
                |w| {
                    w.dispatch(Action::Settings(SettingsAction::ServerExtra(
                        ServerExtraInput::SyncTemplate,
                    )));
                },
            ));
        }
        actions = actions.child(small_button(
            look,
            "server-settings/template/delete",
            tr("Delete Template"),
            Kind::Danger,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::ServerExtra(
                    ServerExtraInput::DeleteTemplate,
                )));
            },
        ));
        body = body.child(card.child(actions));
    } else {
        let ready = page.ready();
        let create_btn = button(
            look,
            "server-settings/template/create",
            if page.busy {
                tr("Generating...")
            } else {
                tr("Generate Template")
            },
            Kind::Primary,
            ready.then_some(|w: &mut Window| {
                w.dispatch(Action::Settings(SettingsAction::ServerExtra(
                    ServerExtraInput::CreateTemplate,
                )));
            }),
        );
        body = body.child(
            col()
                .w_full()
                .gap(12.0)
                .child(form::group([
                    form::heading(look, tr("Template Title")),
                    form::field(
                        look,
                        &w.server_settings_ui.template_name.edit,
                        "server-settings/template/name",
                        tr("Template Title"),
                        tr("Community Template"),
                        |w| &mut w.server_settings_ui.template_name.edit,
                    ),
                ]))
                .child(form::group([
                    form::heading(look, tr("Template Description")),
                    form::field(
                        look,
                        &w.server_settings_ui.template_desc.edit,
                        "server-settings/template/description",
                        tr("Template Description"),
                        tr("Describe how this template is set up"),
                        |w| &mut w.server_settings_ui.template_desc.edit,
                    ),
                ]))
                .child(row().w_full().child(create_btn)),
        );
    }
    body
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
