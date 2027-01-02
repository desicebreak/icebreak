//! Server Settings > Stickers: what may be uploaded, the slots used and
//! left, and the stickers as tiles over the page's width, each with Edit and
//! Delete where this account may change it; and the dialogs over them.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, ExpressionRules, ServerSettings, SettingsAction, StickerInput, StickersPage,
};
use icebreak_protocol::chat::{ServerPicture, ServerSticker};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, el, row, text};

use super::{
    expressions::{tool, uploader},
    grid, over,
};
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::{Look, type_},
    pictures::image,
    widgets::{Kind, button, small_button},
    window::Window,
};

/// The narrowest a sticker's tile is, and its picture.
const TILE: f32 = 190.0;
const PICTURE: f32 = 112.0;

fn send(w: &mut Window, input: StickerInput) {
    w.dispatch(Action::Settings(SettingsAction::Stickers(input)));
}

pub fn stickers(w: &Window, core: &ServerSettings, page: &StickersPage) -> El {
    let look = &w.look;
    let rules = w.client.app.expression_rules(&core.server);
    let tiles = page
        .stickers
        .iter()
        .map(|sticker| tile(w, sticker, &rules))
        .collect();
    col()
        .w_full()
        .gap(20.0)
        .child(grid::upload(
            w,
            grid::Upload {
                icon: &icons::STICKER,
                title: if page.stickers.is_empty() {
                    tr("No stickers yet")
                } else {
                    tr("Add a sticker")
                },
                rules: tr(
                    "Drop a picture here, or choose one: PNG, JPG, GIF or APNG under 512 KB. It's made to fit 320 x 320 pixels; an APNG must be that size already.",
                ),
                key: "server-settings/stickers/upload",
                label: tr("Upload Sticker"),
                refused: page.full().then(|| tr("Every slot is used.").to_owned()),
                press: |w| send(w, StickerInput::Upload),
            },
        ))
        .child(grid::slots(
            look,
            tr("Stickers"),
            page.stickers.len(),
            page.slots(),
        ))
        .child(grid::tiles(w, TILE, tiles))
}

fn tile(w: &Window, sticker: &ServerSticker, rules: &ExpressionRules<'_>) -> El {
    let look = &w.look;
    let key = |part: &str| format!("server-settings/sticker/{}{part}", sticker.id);
    let picture = sticker
        .picture
        .as_deref()
        .and_then(|url| w.client.state().pictures.get(url))
        .and_then(|picture| image(picture))
        .unwrap_or_else(|| {
            row()
                .center()
                .radius(8.0)
                .fill(look.field)
                .child(icons::draw(&icons::STICKER, 28.0, look.secondary))
        })
        .size(PICTURE, PICTURE);
    let about = if sticker.form.description.is_empty() {
        sticker.form.tags.clone()
    } else {
        format!("{} · {}", sticker.form.tags, sticker.form.description)
    };
    let mut foot = row()
        .w_full()
        .h(30.0)
        .gap(4.0)
        .items_center()
        .children(sticker.user.as_ref().map(|user| uploader(w, user)))
        .child(el().grow(1.0));
    if !sticker.available {
        foot = foot.child(
            text(tr("Unavailable").to_owned())
                .font(type_::SMALL)
                .color(look.secondary),
        );
    }
    if rules.may_change(sticker.user_id.as_deref()) {
        let (edit, delete) = (sticker.id.clone(), sticker.id.clone());
        foot = foot
            .child(tool(
                look,
                key("/edit"),
                &icons::PENCIL,
                tr("Edit"),
                move |w| send(w, StickerInput::Edit(edit.clone())),
            ))
            .child(tool(
                look,
                key("/delete"),
                &icons::TRASH,
                tr("Delete"),
                move |w| send(w, StickerInput::Delete(delete.clone())),
            ));
    }
    grid::tile(look, key(""))
        .child(row().w_full().justify_center().child(picture))
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(
                    text(sticker.form.name.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .w_full()
                        .truncate(),
                )
                .child(
                    text(about)
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .w_full()
                        .truncate(),
                ),
        )
        .child(foot)
}

pub fn confirm_delete_dialog(w: &Window, page: &StickersPage) -> El {
    let name = page
        .confirm
        .as_ref()
        .and_then(|id| page.stickers.iter().find(|sticker| &sticker.id == id))
        .map(|sticker| sticker.form.name.as_str())
        .unwrap_or_default();
    grid::question(
        w,
        "sticker-delete",
        tr("Delete Sticker"),
        &fill(
            tr("Are you sure you want to delete the sticker \"{0}\"?"),
            &[&name],
        ),
        |w| send(w, StickerInput::Cancel),
        |w| send(w, StickerInput::ConfirmDelete),
    )
}

/// A headed field of the sticker form.
fn labelled(look: &Look, heading: &str, field: El) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(form::heading(look, heading))
        .child(field)
}

pub fn sticker_dialog(w: &Window, page: &StickersPage) -> El {
    let look = &w.look;
    let Some(draft) = &page.draft else {
        return el();
    };
    let editing = draft.editing.is_some();
    let title = if editing {
        tr("Edit Sticker")
    } else {
        tr("Upload Sticker")
    };
    let mut card = col()
        .key("server-settings/sticker-dialog")
        .w(w.card_width(460.0))
        .padding(20.0)
        .gap(12.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, title));
    if !editing {
        let has_file = !draft.file_name.is_empty();
        let picked = if has_file {
            draft.file_name.as_str()
        } else {
            tr("File should be APNG, JPG, PNG or GIF (512 KB max)")
        };
        card = card.child(labelled(
            look,
            tr("FILE"),
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(small_button(
                    look,
                    "server-settings/sticker-dialog/pick",
                    tr("Browse"),
                    Kind::Plain,
                    |w| w.pick_server_picture(ServerPicture::Sticker),
                ))
                .child(
                    text(picked.to_owned())
                        .font(type_::SMALL)
                        .color(if has_file { look.text } else { look.secondary })
                        .grow(1.0)
                        .truncate(),
                ),
        ));
    }
    card = card
        .child(labelled(
            look,
            tr("Related emoji"),
            form::field(
                look,
                &w.server_settings_ui.sticker_tags.edit,
                "server-settings/sticker-dialog/tags",
                tr("Related Emoji"),
                tr("Type or paste an emoji"),
                |w| &mut w.server_settings_ui.sticker_tags.edit,
            ),
        ))
        .child(labelled(
            look,
            tr("Sticker name"),
            form::field(
                look,
                &w.server_settings_ui.sticker_name.edit,
                "server-settings/sticker-dialog/name",
                tr("Sticker Name"),
                tr("e.g.: cat hug"),
                |w| &mut w.server_settings_ui.sticker_name.edit,
            ),
        ))
        .child(
            labelled(
                look,
                tr("Description"),
                form::field(
                    look,
                    &w.server_settings_ui.sticker_desc.edit,
                    "server-settings/sticker-dialog/description",
                    tr("Description"),
                    "",
                    |w| &mut w.server_settings_ui.sticker_desc.edit,
                ),
            )
            .child(form::note(
                look,
                tr("Descriptions are optional but must be more than 1 character."),
            )),
        );
    if let Some(error) = &draft.error {
        card = card.child(form::error(look, error));
    }
    let ready = draft.ready();
    card = card.child(
        row()
            .w_full()
            .gap(8.0)
            .child(el().grow(1.0))
            .child(button(
                look,
                "server-settings/sticker-dialog/cancel",
                tr("Cancel"),
                Kind::Plain,
                Some(|w| {
                    w.dispatch(Action::Settings(SettingsAction::Stickers(
                        StickerInput::Cancel,
                    )));
                }),
            ))
            .child(button(
                look,
                "server-settings/sticker-dialog/save",
                if draft.saving {
                    tr("Saving...")
                } else if editing {
                    tr("Update")
                } else {
                    tr("Upload")
                },
                Kind::Primary,
                ready.then_some(|w: &mut Window| {
                    w.dispatch(Action::Settings(SettingsAction::Stickers(
                        StickerInput::Save,
                    )));
                }),
            )),
    );
    over(look, card)
}
