//! Server Settings > Stickers: Discord's four boost cards, each holding its
//! stickers with Edit and Delete where this account may change one, an
//! Upload Sticker tile where the next sticker goes, and the sticker form.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, ExpressionRules, LEVEL_BOOSTS, ServerSettings, SettingsAction, StickerInput,
    StickersPage,
};
use icebreak_protocol::chat::{ServerPicture, ServerSticker};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, el, row, text};

use super::over;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::{Look, type_},
    widgets::{Kind, button, small_button},
    window::Window,
};

pub fn stickers(w: &Window, core: &ServerSettings, page: &StickersPage) -> El {
    let look = &w.look;
    let rules = w.client.app.expression_rules(&core.server);
    let may_upload = (rules.manage || rules.create) && !page.full();

    let mut body = col()
        .w_full()
        .gap(20.0)
        .child(form::title(look, tr("Stickers")))
        .child(form::note(
            look,
            tr(
                "Stickers can be static (JPG, PNG) or animated (APNG, GIF). Stickers must be exactly 320 x 320 pixels and no larger than 512 KB. We will automatically resize static JPG, PNG and animated GIF stickers for you.",
            ),
        ));

    for card in page.cards() {
        let title = match card.level {
            0 => tr("Free Slots").to_owned(),
            level => fill(tr("Level {}"), &[&level]),
        };
        let status = if card.unlocked {
            let free = card.slots.saturating_sub(card.stickers.len());
            fill(
                if card.slots == 1 {
                    tr("{0} of {1} slot available")
                } else {
                    tr("{0} of {1} slots available")
                },
                &[&free, &card.slots],
            )
        } else {
            fill(tr("{} Boosts"), &[&LEVEL_BOOSTS[card.level]])
        };
        let head = row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(
                text(if card.unlocked {
                    title
                } else {
                    format!("🔒 {title}")
                })
                .font(type_::NAME)
                .color(look.text)
                .grow(1.0),
            )
            .child(text(status).font(type_::SMALL).color(look.secondary));
        let mut group = col()
            .w_full()
            .padding(12.0)
            .gap(8.0)
            .radius(8.0)
            .fill(look.rail)
            .child(head);
        for sticker in card.stickers {
            group = group.child(sticker_row(w, look, sticker, &rules));
        }
        if card.next && may_upload {
            group = group.child(small_button(
                look,
                "server-settings/stickers/upload",
                tr("Upload Sticker"),
                Kind::Primary,
                |w| {
                    w.dispatch(Action::Settings(SettingsAction::Stickers(
                        StickerInput::Upload,
                    )));
                },
            ));
        }
        body = body.child(group);
    }
    body
}

fn sticker_row(
    w: &Window,
    look: &Look,
    sticker: &ServerSticker,
    rules: &ExpressionRules<'_>,
) -> El {
    let editable = rules.may_change(sticker.user_id.as_deref());
    let preview = sticker
        .picture
        .as_deref()
        .and_then(|url| w.icon(Some(url), 40.0, 6.0))
        .unwrap_or_else(|| {
            row()
                .size(40.0, 40.0)
                .radius(6.0)
                .fill(look.field)
                .center()
                .child(rune::icon(&icons::STAR_FILLED, 16.0).color(look.muted))
        });
    let uploader = sticker
        .user
        .as_ref()
        .map(|user| user.name.as_str())
        .unwrap_or_default();
    let mut r = row()
        .key(format!("server-settings/sticker/{}", sticker.id))
        .w_full()
        .padding(8.0)
        .gap(10.0)
        .items_center()
        .radius(6.0)
        .fill(look.chat)
        .child(preview)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(sticker.form.name.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(if sticker.form.description.is_empty() {
                        sticker.form.tags.clone()
                    } else {
                        format!("{} · {}", sticker.form.tags, sticker.form.description)
                    })
                    .font(type_::SMALL)
                    .color(look.muted)
                    .truncate(),
                ),
        )
        .child(
            text(uploader.to_owned())
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate(),
        );
    if editable {
        let edit_id = sticker.id.clone();
        let del_id = sticker.id.clone();
        r = r
            .child(small_button(
                look,
                format!("server-settings/sticker/{}/edit", sticker.id),
                tr("Edit"),
                Kind::Plain,
                move |w| {
                    w.dispatch(Action::Settings(SettingsAction::Stickers(
                        StickerInput::Edit(edit_id.clone()),
                    )));
                },
            ))
            .child(small_button(
                look,
                format!("server-settings/sticker/{}/delete", sticker.id),
                tr("Delete"),
                Kind::Danger,
                move |w| {
                    w.dispatch(Action::Settings(SettingsAction::Stickers(
                        StickerInput::Delete(del_id.clone()),
                    )));
                },
            ));
    }
    r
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
            tr("RELATED EMOJI"),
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
            tr("STICKER NAME"),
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
                tr("DESCRIPTION"),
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
