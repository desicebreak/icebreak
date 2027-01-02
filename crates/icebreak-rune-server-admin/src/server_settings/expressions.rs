//! Server Settings > Emoji: what may be uploaded, by choosing files or
//! dropping them, then the static and the animated emoji in as many columns
//! as fit, each with its name to change, its uploader and Delete; and the
//! dialogs over them.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, EmojiInput, EmojiPage, ExpressionRules, ServerSettings, SettingsAction,
};
use icebreak_protocol::chat::{RoleMember, ServerEmoji, ServerPicture};
use icebreak_text::i18n::{fill, tr, trn};
use rune::{El, col, el, row, text};

use super::{grid, over};
use icebreak_rune_kit::{form, icons};
use icebreak_rune_kit::{
    look::{Look, type_},
    pictures::image,
    sheet,
    widgets::{Kind, avatar, button},
    window::Window,
};

/// The narrowest an emoji's cell is: its picture, a name that can be read,
/// its uploader and Delete.
const CELL: f32 = 360.0;
/// Between the two lists side by side.
const BETWEEN: f32 = 32.0;

fn send(w: &mut Window, input: EmojiInput) {
    w.dispatch(Action::Settings(SettingsAction::Emoji(input)));
}

pub fn emoji(w: &Window, core: &ServerSettings, page: &EmojiPage) -> El {
    let look = &w.look;
    let rules = w.client.app.expression_rules(&core.server);
    let busy = core.reading.is_some() || !page.dropped.is_empty();
    let full = page.free(false) == 0 && page.free(true) == 0;
    let refused = if !page.dropped.is_empty() {
        Some(trn(
            "Uploading, {n} file left",
            "Uploading, {n} files left",
            page.dropped.len(),
        ))
    } else if busy {
        Some(tr("Reading the picture...").to_owned())
    } else if full {
        Some(tr("Every slot is used.").to_owned())
    } else {
        None
    };
    let mut body = col().w_full().gap(20.0).child(grid::upload(
        w,
        grid::Upload {
            icon: &icons::SMILE,
            title: if page.emojis.is_empty() {
                tr("No emoji yet")
            } else {
                tr("Add emoji")
            },
            rules: tr(
                "Drop pictures here, or choose one: PNG, JPG, GIF or WebP under 256 KB. Several at once are named after their files. A name has 2 to 32 letters, numbers or underscores.",
            ),
            key: "server-settings/emoji/upload",
            label: tr("Upload Emoji"),
            refused,
            press: |w| w.pick_server_picture(ServerPicture::Emoji),
        },
    ));
    for why in &page.refused {
        body = body.child(form::error(look, why));
    }
    // The two lists side by side once each has two columns or more.
    let room = sheet::wide_room(w);
    let half = ((room - BETWEEN) / 2.0).floor();
    let beside = half >= 2.0 * CELL + grid::GAP;
    let width = if beside { half } else { room };
    let list = |animated: bool, title: &str| {
        // Newest first.
        let cells: Vec<El> = page
            .emojis
            .iter()
            .rev()
            .filter(|emoji| emoji.animated == animated)
            .map(|emoji| cell(w, emoji, &rules))
            .collect();
        col()
            .w(width)
            .min_w(0.0)
            .gap(grid::GAP)
            .child(grid::slots(look, title, cells.len(), page.slots()))
            .child(grid::within(width, CELL, cells))
    };
    let lists = if beside {
        row().gap(BETWEEN).items_start()
    } else {
        col().gap(20.0)
    };
    body.child(
        lists
            .w_full()
            .child(list(false, tr("Emoji")))
            .child(list(true, tr("Animated Emoji"))),
    )
}

/// Who uploaded something: their avatar and name.
pub(super) fn uploader(w: &Window, user: &RoleMember) -> El {
    let by = fill(tr("Uploaded by {0}"), &[&user.name]);
    row()
        .label(by.as_str())
        .help(by.as_str())
        .max_w(110.0)
        .gap(6.0)
        .items_center()
        .child(avatar(
            w,
            Some(&user.avatar),
            &user.name,
            22.0,
            None,
            w.look.raised,
        ))
        .child(
            text(user.name.clone())
                .font(type_::SMALL)
                .color(w.look.secondary)
                .truncate(),
        )
}

/// A bare icon button for an item, red once it's for deleting it.
pub(super) fn tool(
    look: &Look,
    key: String,
    icon: &'static rune::Icon,
    label: &str,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    icons::ghost_button(
        look,
        key,
        icon,
        label,
        (30.0, 17.0),
        look.secondary,
        Some(press),
    )
}

fn rename(w: &mut Window, id: &str) {
    let typed = w.server_settings_ui.emoji_renames.get(id);
    if let Some(name) = typed.map(|typed| typed.edit.text.clone()) {
        let id = id.to_owned();
        send(w, EmojiInput::Rename { id, name });
    }
}

fn cell(w: &Window, item: &ServerEmoji, rules: &ExpressionRules<'_>) -> El {
    let look = &w.look;
    let key = |part: &str| format!("server-settings/emoji/{}{part}", item.id);
    let editable = rules.may_change(item.user.as_ref().map(|user| user.id.as_str()));
    let picture = w
        .client
        .state()
        .pictures
        .get(&item.picture)
        .and_then(|picture| image(picture))
        .unwrap_or_else(|| el().radius(4.0).fill(look.field))
        .size(36.0, 36.0);
    let edit = w
        .server_settings_ui
        .emoji_renames
        .get(&item.id)
        .map(|typed| &typed.edit)
        .filter(|_| editable);
    let mut cell = row()
        .key(key(""))
        .h(52.0)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .fill(look.raised)
        .child(picture);
    let mut changed = false;
    cell = match edit {
        Some(edit) => {
            changed = edit.text != item.name;
            let (find, submit) = (item.id.clone(), item.id.clone());
            cell.child(
                rune::text_input(edit, type_::ROW)
                    .key(key("/name"))
                    .label(tr("Emoji name"))
                    .color(look.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .h(34.0)
                    .align_y(rune::Align::Center)
                    .px(8.0)
                    .radius(6.0)
                    .fill(look.field)
                    .on_edit(move |w: &mut Window| {
                        &mut w
                            .server_settings_ui
                            .emoji_renames
                            .entry(find.clone())
                            .or_default()
                            .edit
                    })
                    .on_submit(move |w: &mut Window, _| rename(w, &submit)),
            )
        }
        None => cell.child(
            text(format!(":{}:", item.name))
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        ),
    };
    if !item.available {
        cell = cell.child(
            text(tr("Unavailable").to_owned())
                .font(type_::SMALL)
                .color(look.secondary),
        );
    }
    if changed {
        let id = item.id.clone();
        cell = cell.child(tool(
            look,
            key("/rename"),
            &icons::CHECK,
            tr("Save name"),
            move |w| rename(w, &id),
        ));
    }
    cell = cell.children(item.user.as_ref().map(|user| uploader(w, user)));
    if editable {
        let id = item.id.clone();
        cell = cell.child(tool(
            look,
            key("/delete"),
            &icons::TRASH,
            tr("Delete"),
            move |w| send(w, EmojiInput::Delete(id.clone())),
        ));
    }
    cell
}

pub fn confirm_delete_dialog(w: &Window, page: &EmojiPage) -> El {
    let name = page
        .confirm
        .as_ref()
        .and_then(|id| page.emojis.iter().find(|emoji| &emoji.id == id))
        .map(|emoji| emoji.name.as_str())
        .unwrap_or_default();
    grid::question(
        w,
        "emoji-delete",
        tr("Delete Emoji"),
        &fill(tr("Are you sure you want to delete :{0}:?"), &[&name]),
        |w| send(w, EmojiInput::Cancel),
        |w| send(w, EmojiInput::ConfirmDelete),
    )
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
        .children(
            upload
                .picture
                .as_ref()
                .and_then(|picked| image(&picked.preview))
                .map(|shown| shown.size(64.0, 64.0)),
        )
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
