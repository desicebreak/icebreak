//! Server Settings > Emoji: what may be uploaded, then the static and the
//! animated emoji in a table each, with the uploader, inline rename and
//! delete, and the upload dialog.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, EmojiInput, EmojiPage, ExpressionRules, ServerSettings, SettingsAction,
};
use icebreak_protocol::chat::{ServerEmoji, ServerPicture};
use icebreak_text::i18n::{fill, tr, trn};
use rune::{El, col, el, row, text};

use super::over;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::{Look, type_},
    widgets::{Kind, avatar, button, small_button},
    window::Window,
};

/// How many slots are left, in Discord's words.
pub(super) fn slots(free: usize) -> String {
    match free {
        0 => tr("no slots available").to_owned(),
        free => trn("{n} slot available", "{n} slots available", free),
    }
}

pub fn emoji(w: &Window, core: &ServerSettings, page: &EmojiPage) -> El {
    let look = &w.look;
    let rules = w.client.app.expression_rules(&core.server);
    let can_upload = (rules.manage || rules.create)
        && (page.free(false) > 0 || page.free(true) > 0)
        && core.reading.is_none()
        && page.upload.is_none();

    let mut body = col()
        .w_full()
        .gap(16.0)
        .child(form::title(look, tr("Emoji")))
        .child(form::note(
            look,
            &fill(
                tr(
                    "Add up to {} custom emojis that anyone can use in this server. Animated GIF emojis may be used by members with Discord Nitro. Emoji names must be at least 2 characters long and can only contain alphanumeric characters and underscores. Emoji must be under 256 KB in size.",
                ),
                &[&page.slots()],
            ),
        ));
    if can_upload {
        body = body.child(small_button(
            look,
            "server-settings/emoji/upload",
            tr("Upload Emoji"),
            Kind::Primary,
            |w| w.pick_server_picture(ServerPicture::Emoji),
        ));
    }
    if page.emojis.is_empty() {
        return body.child(
            col()
                .w_full()
                .gap(6.0)
                .padding(24.0)
                .items_center()
                .child(text(tr("No Emoji")).font(type_::NAME).color(look.text))
                .child(
                    text(tr("Get the party started by uploading an emoji"))
                        .font(type_::ROW)
                        .color(look.secondary),
                ),
        );
    }
    for (animated, title) in [(false, tr("Emoji")), (true, tr("Animated Emoji"))] {
        // Newest first; a table without emoji isn't shown.
        let items: Vec<&ServerEmoji> = page
            .emojis
            .iter()
            .rev()
            .filter(|e| e.animated == animated)
            .collect();
        if !items.is_empty() {
            body = body.child(emoji_group(
                w,
                look,
                title,
                page.free(animated),
                &items,
                &rules,
            ));
        }
    }
    body
}

/// A column's name over a table.
fn column_name(look: &Look, name: &str) -> El {
    text(name.to_owned())
        .font(type_::SMALL)
        .color(look.secondary)
}

fn emoji_group(
    w: &Window,
    look: &Look,
    title: &str,
    free: usize,
    items: &[&ServerEmoji],
    rules: &ExpressionRules<'_>,
) -> El {
    let mut section = col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(text(title.to_owned()).font(type_::NAME).color(look.text))
                .child(
                    text(format!("– {}", slots(free)))
                        .font(type_::NAME)
                        .color(look.secondary),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .px(8.0)
                .child(el().w(32.0).child(column_name(look, tr("IMAGE"))))
                .child(el().grow(1.0).child(column_name(look, tr("NAME"))))
                .child(el().grow(1.0).child(column_name(look, tr("UPLOADED BY")))),
        );
    for item in items {
        section = section.child(emoji_row(w, look, item, rules));
    }
    section
}

fn emoji_row(w: &Window, look: &Look, item: &ServerEmoji, rules: &ExpressionRules<'_>) -> El {
    let uploader = item.user.as_ref();
    let editable = rules.may_change(uploader.map(|u| u.id.as_str()));
    let icon = w
        .icon(Some(&item.picture), 32.0, 4.0)
        .unwrap_or_else(|| el().size(32.0, 32.0).radius(4.0).fill(look.field));
    let mut by = row().grow(1.0).min_w(0.0).gap(8.0).items_center();
    if let Some(user) = uploader {
        by = by
            .child(avatar(
                w,
                Some(&user.avatar),
                &user.name,
                24.0,
                None,
                look.rail,
            ))
            .child(
                text(user.name.clone())
                    .font(type_::ROW)
                    .color(look.text)
                    .truncate(),
            );
    }
    let mut r = row()
        .key(format!("server-settings/emoji/{}", item.id))
        .w_full()
        .padding(8.0)
        .gap(10.0)
        .items_center()
        .radius(6.0)
        .fill(look.rail)
        .child(el().w(32.0).child(icon));
    let name = text(format!(":{}:", item.name))
        .font(type_::ROW)
        .color(look.text)
        .truncate();
    if editable {
        let id_save = item.id.clone();
        let id_del = item.id.clone();
        let id_edit = item.id.clone();
        let edit = w
            .server_settings_ui
            .emoji_renames
            .get(&item.id)
            .map(|t| &t.edit);
        if let Some(edit) = edit {
            r = r.child(
                rune::text_input(edit, type_::ROW)
                    .key(format!("server-settings/emoji/{}/name", item.id))
                    .label(tr("Emoji name"))
                    .color(look.text)
                    .grow(1.0)
                    .h(32.0)
                    .align_y(rune::Align::Center)
                    .px(8.0)
                    .radius(4.0)
                    .fill(look.field)
                    .on_edit(move |w: &mut Window| {
                        &mut w
                            .server_settings_ui
                            .emoji_renames
                            .entry(id_edit.clone())
                            .or_default()
                            .edit
                    }),
            );
        } else {
            r = r.child(el().grow(1.0).min_w(0.0).child(name));
        }
        r = r.child(by);
        if !item.available {
            r = r.child(text(tr("Unavailable")).font(type_::SMALL).color(look.muted));
        }
        r.child(small_button(
            look,
            format!("server-settings/emoji/{}/rename", item.id),
            tr("Save"),
            Kind::Plain,
            move |w| {
                let name = w
                    .server_settings_ui
                    .emoji_renames
                    .get(&id_save)
                    .map(|t| t.edit.text.clone())
                    .unwrap_or_default();
                w.dispatch(Action::Settings(SettingsAction::Emoji(
                    EmojiInput::Rename {
                        id: id_save.clone(),
                        name,
                    },
                )));
            },
        ))
        .child(small_button(
            look,
            format!("server-settings/emoji/{}/delete", item.id),
            tr("Delete"),
            Kind::Danger,
            move |w| {
                w.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Delete(
                    id_del.clone(),
                ))));
            },
        ))
    } else {
        r = r.child(el().grow(1.0).min_w(0.0).child(name)).child(by);
        if !item.available {
            r = r.child(text(tr("Unavailable")).font(type_::SMALL).color(look.muted));
        }
        r
    }
}

pub fn emoji_upload_dialog(w: &Window, page: &EmojiPage) -> El {
    let look = &w.look;
    let Some(upload) = &page.upload else {
        return el();
    };
    let mut card = col()
        .key("server-settings/emoji-upload-dialog")
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(14.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, tr("Upload Emoji")))
        .child(form::field(
            look,
            &w.server_settings_ui.emoji_upload_name.edit,
            "server-settings/emoji-upload/name",
            tr("Emoji Name"),
            tr("emoji_name"),
            |w| &mut w.server_settings_ui.emoji_upload_name.edit,
        ));
    if let Some(error) = &upload.error {
        card = card.child(form::error(look, error));
    }
    card = card.child(
        row()
            .w_full()
            .gap(8.0)
            .child(el().grow(1.0))
            .child(button(
                look,
                "server-settings/emoji-upload/cancel",
                tr("Cancel"),
                Kind::Plain,
                Some(|w| w.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Cancel)))),
            ))
            .child(button(
                look,
                "server-settings/emoji-upload/finish",
                if upload.saving {
                    tr("Uploading...")
                } else {
                    tr("Upload")
                },
                Kind::Primary,
                (!upload.saving).then_some(|w: &mut Window| {
                    w.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Finish)));
                }),
            )),
    );
    over(look, card)
}
