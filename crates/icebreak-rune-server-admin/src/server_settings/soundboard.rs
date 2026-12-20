//! Server Settings > Soundboard: list server sounds, upload new MP3/OGG
//! sounds, edit name/volume/emoji, and delete with confirmation.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, ServerSettings, SettingsAction, SoundInput, SoundboardPage};
use icebreak_text::i18n::{fill, tr, trn};
use rune::{El, col, el, row, text};

use super::over;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, button, small_button},
    window::Window,
};

/// How many slots are left, in Discord's words: "Level 2 - 3 Slots of 36
/// available", without the level before the first.
fn slots_left(level: u8, free: usize, slots: usize) -> String {
    let free = trn("{n} Slot", "{n} Slots", free);
    match level {
        0 => fill(tr("{0} of {1} available"), &[&free, &slots]),
        level => fill(
            tr("Level {0} - {1} of {2} available"),
            &[&level, &free, &slots],
        ),
    }
}

/// A headed field of the sound form.
fn labelled(look: &icebreak_rune_kit::look::Look, heading: &str, field: El) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(form::heading(look, heading))
        .child(field)
}

pub fn soundboard(w: &Window, core: &ServerSettings, page: &SoundboardPage) -> El {
    let look = &w.look;
    let rules = w.client.app.expression_rules(&core.server);
    let can_upload = (rules.manage || rules.create) && !page.full();

    let mut header = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(form::title(look, tr("Soundboard")))
        .child(el().grow(1.0));
    if can_upload {
        header = header.child(small_button(
            look,
            "server-settings/soundboard/upload",
            tr("Upload Sound"),
            Kind::Primary,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::Soundboard(
                    SoundInput::Upload,
                )));
            },
        ));
    }

    let mut body = col().w_full().gap(20.0).child(header).child(form::note(
        look,
        "Upload custom sound reactions that anyone in this server can use. Nitro members will be able to access these sounds in any server on Discord.",
    ));

    if page.sounds.is_empty() {
        body = body.child(
            col()
                .w_full()
                .gap(4.0)
                .padding(12.0)
                .child(text(tr("No Sounds")).font(type_::NAME).color(look.text))
                .child(
                    text(tr("Get the party started by uploading a sound"))
                        .font(type_::ROW)
                        .color(look.muted),
                ),
        );
    } else {
        body = body.child(
            text(slots_left(
                page.settings.premium_tier.min(3),
                page.free(),
                page.slots(),
            ))
            .font(type_::NAME)
            .color(look.text),
        );
        for sound in &page.sounds {
            let editable = rules.may_change(sound.user_id.as_deref());
            let emoji_el = sound
                .emoji_picture
                .as_deref()
                .and_then(|url| w.icon(Some(url), 24.0, 4.0))
                .unwrap_or_else(|| {
                    text(sound.form.emoji_name.clone().unwrap_or_else(|| "♪".into()))
                        .font(type_::ROW)
                        .color(look.text)
                });
            let mut r = row()
                .key(format!("server-settings/sound/{}", sound.id))
                .w_full()
                .padding(10.0)
                .gap(10.0)
                .items_center()
                .radius(6.0)
                .fill(look.rail)
                .child(row().size(28.0, 28.0).center().child(emoji_el))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(sound.form.name.clone())
                                .font(type_::NAME)
                                .color(look.text)
                                .truncate(),
                        )
                        .child(
                            text(fill(tr("Volume: {0}%"), &[&sound.form.volume_pct]))
                                .font(type_::SMALL)
                                .color(look.muted),
                        ),
                );
            if editable {
                let edit_id = sound.id.clone();
                let del_id = sound.id.clone();
                r = r
                    .child(small_button(
                        look,
                        format!("server-settings/sound/{}/edit", sound.id),
                        tr("Edit"),
                        Kind::Plain,
                        move |w| {
                            w.dispatch(Action::Settings(SettingsAction::Soundboard(
                                SoundInput::Edit(edit_id.clone()),
                            )));
                        },
                    ))
                    .child(small_button(
                        look,
                        format!("server-settings/sound/{}/delete", sound.id),
                        tr("Delete"),
                        Kind::Danger,
                        move |w| {
                            w.dispatch(Action::Settings(SettingsAction::Soundboard(
                                SoundInput::Delete(del_id.clone()),
                            )));
                        },
                    ));
            }
            body = body.child(r);
        }
    }
    body
}

pub fn sound_dialog(w: &Window, page: &SoundboardPage) -> El {
    let look = &w.look;
    let Some(draft) = &page.draft else {
        return el();
    };
    let editing = draft.editing.is_some();
    let mut card = col()
        .key("server-settings/sound-dialog")
        .w(w.card_width(460.0))
        .padding(20.0)
        .gap(12.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(
            look,
            if editing {
                tr("Edit Sound")
            } else {
                tr("Upload a Sound")
            },
        ));
    if !editing {
        let has_file = draft.file.is_some();
        let picked = if draft.reading.is_some() {
            tr("Reading audio file...")
        } else if has_file {
            draft.file_name.as_str()
        } else {
            tr("Choose a file")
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
                    "server-settings/sound-dialog/pick",
                    tr("Browse"),
                    Kind::Plain,
                    |w| w.pick_server_sound(),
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
    let vol = draft.form.volume_pct;
    let dec = vol.saturating_sub(10);
    let inc = vol.saturating_add(10).min(100);
    card = card
        .child(labelled(
            look,
            tr("SOUND NAME"),
            form::field(
                look,
                &w.server_settings_ui.sound_name.edit,
                "server-settings/sound-dialog/name",
                tr("Sound Name"),
                tr("e.g.: Airhorn"),
                |w| &mut w.server_settings_ui.sound_name.edit,
            ),
        ))
        .child(labelled(
            look,
            tr("RELATED EMOJI"),
            form::field(
                look,
                &w.server_settings_ui.sound_emoji.edit,
                "server-settings/sound-dialog/emoji",
                tr("Related Emoji"),
                tr("Optional emoji"),
                |w| &mut w.server_settings_ui.sound_emoji.edit,
            ),
        ))
        .child(form::heading(look, tr("SOUND VOLUME")))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    text(format!("{vol}%"))
                        .font(type_::ROW)
                        .color(look.text)
                        .grow(1.0),
                )
                .child(small_button(
                    look,
                    "server-settings/sound-dialog/vol-down",
                    "-10%",
                    Kind::Plain,
                    move |w| {
                        w.dispatch(Action::Settings(SettingsAction::Soundboard(
                            SoundInput::Volume(dec),
                        )));
                    },
                ))
                .child(small_button(
                    look,
                    "server-settings/sound-dialog/vol-up",
                    "+10%",
                    Kind::Plain,
                    move |w| {
                        w.dispatch(Action::Settings(SettingsAction::Soundboard(
                            SoundInput::Volume(inc),
                        )));
                    },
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
                "server-settings/sound-dialog/cancel",
                tr("Cancel"),
                Kind::Plain,
                Some(|w| {
                    w.dispatch(Action::Settings(SettingsAction::Soundboard(
                        SoundInput::Cancel,
                    )));
                }),
            ))
            .child(button(
                look,
                "server-settings/sound-dialog/save",
                if draft.saving {
                    tr("Saving...")
                } else {
                    tr("Save")
                },
                Kind::Primary,
                ready.then_some(|w: &mut Window| {
                    w.dispatch(Action::Settings(SettingsAction::Soundboard(
                        SoundInput::Save,
                    )));
                }),
            )),
    );
    over(look, card)
}

pub fn confirm_delete_dialog(w: &Window, page: &SoundboardPage) -> El {
    let look = &w.look;
    let name = page
        .confirm
        .as_deref()
        .and_then(|id| page.sound(id))
        .map(|s| s.form.name.as_str())
        .unwrap_or_default();
    let card = col()
        .key("server-settings/sound-delete-dialog")
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(14.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, tr("Delete Sound")))
        .child(form::note(
            look,
            &fill(
                tr("Are you sure you want to delete sound \"{0}\"?"),
                &[&name],
            ),
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(button(
                    look,
                    "server-settings/sound-delete/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| {
                        w.dispatch(Action::Settings(SettingsAction::Soundboard(
                            SoundInput::Cancel,
                        )));
                    }),
                ))
                .child(button(
                    look,
                    "server-settings/sound-delete/confirm",
                    tr("Delete Sound"),
                    Kind::Danger,
                    Some(|w| {
                        w.dispatch(Action::Settings(SettingsAction::Soundboard(
                            SoundInput::ConfirmDelete,
                        )));
                    }),
                )),
        );
    over(look, card)
}
