//! Server Settings > Soundboard: what may be uploaded, the slots used and
//! left, and the sounds as tiles over the page's width, each with its emoji,
//! volume, uploader, Edit and Delete; and the dialogs over them.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, ExpressionRules, ServerSettings, SettingsAction, SoundInput, SoundboardPage,
};
use icebreak_protocol::chat::ServerSound;
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, el, row, text};

use super::{
    expressions::{tool, uploader},
    grid, over,
};
use icebreak_rune_kit::{form, icons};
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, button, small_button},
    window::Window,
};

/// The narrowest a sound's tile is.
const TILE: f32 = 340.0;

fn send(w: &mut Window, input: SoundInput) {
    w.dispatch(Action::Settings(SettingsAction::Soundboard(input)));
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
    let tiles = page
        .sounds
        .iter()
        .map(|sound| tile(w, sound, &rules))
        .collect();
    col()
        .w_full()
        .gap(20.0)
        .child(grid::upload(
            w,
            grid::Upload {
                icon: &icons::SOUNDBOARD,
                title: if page.sounds.is_empty() {
                    tr("No sounds yet")
                } else {
                    tr("Add a sound")
                },
                rules: tr(
                    "Drop an MP3 or OGG file here, or choose one: under 512 KB and short. Anyone in this server can play it in a call.",
                ),
                key: "server-settings/soundboard/upload",
                label: tr("Upload Sound"),
                refused: page.full().then(|| tr("Every slot is used.").to_owned()),
                press: |w| send(w, SoundInput::Upload),
            },
        ))
        .child(grid::slots(
            look,
            tr("Sounds"),
            page.sounds.len(),
            page.slots(),
        ))
        .child(grid::tiles(w, TILE, tiles))
}

fn tile(w: &Window, sound: &ServerSound, rules: &ExpressionRules<'_>) -> El {
    let look = &w.look;
    let key = |part: &str| format!("server-settings/sound/{}{part}", sound.id);
    let emoji = sound
        .emoji_picture
        .as_deref()
        .and_then(|url| w.icon(Some(url), 24.0, 4.0))
        .unwrap_or_else(|| match &sound.form.emoji_name {
            Some(emoji) => text(emoji.clone()).font(type_::TITLE).color(look.text),
            None => icons::draw(&icons::MUSIC, 20.0, look.secondary),
        });
    let volume = fill(tr("Volume: {0}%"), &[&sound.form.volume_pct]);
    let mut tile = row()
        .key(key(""))
        .h(60.0)
        .px(12.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .fill(look.raised)
        .child(row().size(32.0, 32.0).center().child(emoji))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(sound.form.name.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .w_full()
                        .truncate(),
                )
                .child(
                    text(if sound.available {
                        volume
                    } else {
                        format!("{volume} · {}", tr("Unavailable"))
                    })
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .w_full()
                    .truncate(),
                ),
        )
        .children(sound.user.as_ref().map(|user| uploader(w, user)));
    if rules.may_change(sound.user_id.as_deref()) {
        let (edit, delete) = (sound.id.clone(), sound.id.clone());
        tile = tile.child(
            row()
                .child(tool(
                    look,
                    key("/edit"),
                    &icons::PENCIL,
                    tr("Edit"),
                    move |w| send(w, SoundInput::Edit(edit.clone())),
                ))
                .child(tool(
                    look,
                    key("/delete"),
                    &icons::TRASH,
                    tr("Delete"),
                    move |w| send(w, SoundInput::Delete(delete.clone())),
                )),
        );
    }
    tile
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
            tr("Sound name"),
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
            tr("Related emoji"),
            form::field(
                look,
                &w.server_settings_ui.sound_emoji.edit,
                "server-settings/sound-dialog/emoji",
                tr("Related Emoji"),
                tr("Optional emoji"),
                |w| &mut w.server_settings_ui.sound_emoji.edit,
            ),
        ))
        .child(form::heading(look, tr("Sound volume")))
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
    let name = page
        .confirm
        .as_deref()
        .and_then(|id| page.sound(id))
        .map(|sound| sound.form.name.as_str())
        .unwrap_or_default();
    grid::question(
        w,
        "sound-delete",
        tr("Delete Sound"),
        &fill(
            tr("Are you sure you want to delete sound \"{0}\"?"),
            &[&name],
        ),
        |w| send(w, SoundInput::Cancel),
        |w| send(w, SoundInput::ConfirmDelete),
    )
}
