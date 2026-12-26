//! Discord's soundboard on the Sounds page: how loud its sounds play,
//! which Discord keeps, and the entrance sound, server by server.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, AppState};
use icebreak_audio::volume;
use icebreak_text::i18n::tr;
use rune::{El, col, row, text};

use super::super::{
    catalog::{Card, Key},
    dropdown, form,
};
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

pub(super) fn card(w: &Window) -> El {
    let state = w.client.state();
    let now = volume::to_slider(state.discord().soundboard_volume / 100.0)
        .round()
        .clamp(0.0, 100.0) as u32;
    let step = move |w: &mut Window, by: i32| {
        let next = (now as i32 + by).clamp(0, 100);
        w.dispatch(Action::SoundboardVolume(next as f32));
    };
    let rows = vec![
        form::setting(
            w,
            "settings/soundboard-volume",
            Key::SoundboardVolume,
            Some(
                form::stepper(
                    w,
                    "settings/soundboard-volume",
                    format!("{now}%"),
                    move |w| step(w, -10),
                    move |w| step(w, 10),
                )
                .label(tr("Soundboard volume")),
            ),
        ),
        entrance_sound(w, state),
    ];
    form::card(w, Card::Soundboard, rows)
}

/// The servers an entrance sound can be chosen for: every server (none),
/// then each Discord server by its own id, with their names.
fn servers(state: &AppState) -> Vec<(Option<String>, String)> {
    std::iter::once((None, tr("All servers").to_owned()))
        .chain(state.servers.iter().filter_map(|server| {
            icebreak_model::ids::split_server(&server.id)
                .map(|guild| (Some(guild.to_owned()), server.name.clone()))
        }))
        .collect()
}

/// The entrance sound: the server to choose one for, its sound, Choose
/// (which needs Nitro) with the sounds under it, and Remove.
fn entrance_sound(w: &Window, state: &AppState) -> El {
    let look = &w.look;
    let ui = &w.areas.settings.sounds;
    let servers = servers(state);
    let chosen = ui.entrance_server.min(servers.len() - 1);
    let server = servers[chosen].0.clone();
    let catalog = state.sound_catalog.as_deref();
    let sound = state
        .discord()
        .join_sounds
        .iter()
        .find(|join| join.server == server)
        .map(|join| {
            let named = catalog
                .into_iter()
                .flatten()
                .flat_map(|group| &group.sounds)
                .find(|sound| sound.id == join.sound && sound.guild == join.guild);
            match (named, catalog) {
                (Some(sound), _) => sound.name.clone(),
                (None, None) => tr("Loading...").to_owned(),
                (None, Some(_)) => tr("A sound that's gone").to_owned(),
            }
        });
    let items = servers
        .iter()
        .enumerate()
        .map(|(at, (_, name))| dropdown::Item {
            key: format!("settings/entrance/server/{at}"),
            name,
        });
    let places = dropdown::view(
        w,
        "settings/entrance/server",
        "entrance",
        items,
        Some(chosen),
        "",
        |w, at, _| {
            let ui = &mut w.areas.settings.sounds;
            ui.entrance_server = at;
            ui.choosing = false;
        },
    );
    let nitro = w.client.app.discord_nitro();
    let mut line = row().w_full().gap(8.0).items_center().child(
        text(sound.clone().unwrap_or_else(|| tr("None").to_owned()))
            .key("settings/entrance/sound")
            .font(type_::ROW)
            .color(if sound.is_some() {
                look.text
            } else {
                look.muted
            })
            .grow(1.0)
            .truncate(),
    );
    if nitro {
        line = line.child(small_button(
            look,
            "settings/entrance/choose",
            tr("Choose"),
            Kind::Plain,
            |w| {
                let ui = &mut w.areas.settings.sounds;
                ui.choosing = !ui.choosing;
                if ui.choosing && w.client.state().sound_catalog.is_none() {
                    w.dispatch(Action::LoadSoundCatalog);
                }
            },
        ));
    }
    if sound.is_some() {
        let server = server.clone();
        line = line.child(small_button(
            look,
            "settings/entrance/remove",
            tr("Remove"),
            Kind::Plain,
            move |w| {
                w.dispatch(Action::SetJoinSound {
                    server: server.clone(),
                    sound: None,
                });
            },
        ));
    }
    let mut below = col().w_full().gap(8.0).child(places).child(line);
    if !nitro {
        below = below.child(form::note(
            w,
            tr("Entrance sounds play to everyone as you join a voice channel. They need Nitro."),
        ));
    } else if ui.choosing {
        below = below.child(board(w, catalog, server));
    }
    form::setting_below(
        w,
        "settings/entrance",
        Key::EntranceSound,
        None,
        Some(below),
    )
}

/// Choose's sounds, group by group; a press makes one the entrance sound.
fn board(
    w: &Window,
    catalog: Option<&[icebreak_model::voice::SoundGroup]>,
    server: Option<String>,
) -> El {
    let look = &w.look;
    let mut out = col()
        .key("settings/entrance/board")
        .w_full()
        .gap(8.0)
        .padding(10.0)
        .radius(8.0)
        .fill(look.raised)
        .child(
            text(tr("Choose an entrance sound"))
                .font(type_::HEADING)
                .color(look.muted),
        );
    let Some(groups) = catalog else {
        return out.child(text(tr("Loading...")).font(type_::ROW).color(look.muted));
    };
    for group in groups {
        let mut sounds = row().w_full().gap(6.0).flex_wrap();
        for sound in &group.sounds {
            let id = sound.id.clone();
            let server = server.clone();
            let label = if sound.emoji.is_empty() {
                sound.name.clone()
            } else {
                format!("{} {}", sound.emoji, sound.name)
            };
            sounds = sounds.child(small_button(
                look,
                format!("settings/entrance/pick/{}", sound.id),
                label,
                Kind::Plain,
                move |w| {
                    w.areas.settings.sounds.choosing = false;
                    w.dispatch(Action::SetJoinSound {
                        server: server.clone(),
                        sound: Some(id.clone()),
                    });
                },
            ));
        }
        out = out
            .child(
                text(group.name.as_str())
                    .font(type_::SMALL)
                    .color(look.secondary),
            )
            .child(sounds);
    }
    out
}
