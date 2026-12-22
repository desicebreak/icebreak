//! Discord's Display Name Style window, opened from the editor's tile: the
//! name's font, its effect and its colours (Discord's presets for each
//! effect, or one's own as a hex code, a gradient's two and a prism's five
//! each on a handle), with how the name looks. Apply hands the style to the
//! core (`Action::ChooseNameStyle`), which keeps it with the profile's other
//! edits until they're saved.
//!
//! A style's colours are kept as Discord's are written: hex joined by
//! commas.

use icebreak_app_state::Action;
use icebreak_text::i18n::{later, tr};
use rune::{El, TextEdit, TextStyle, col, el, row, text};

pub use icebreak_rune_kit::ui::name_style::StyleDraft;
pub use icebreak_rune_kit::ui::name_style::handles;
pub use icebreak_rune_kit::ui::name_style::parse;
pub use icebreak_rune_kit::ui::name_style::presets;
use icebreak_rune_kit::{
    fonts,
    look::{Look, rgb, type_},
    window::Window,
};
use icebreak_rune_kit::{
    form,
    profile_kit::modal,
    widgets::{Kind, small_button},
};

const WIDTH: f32 = 560.0;
const TILE: f32 = 116.0;
const SWATCH: f32 = 32.0;
const CODE: &str = "name-style/code";

/// Discord's fonts, by `font_id`, with the names their tiles show.
const FACES: [(u8, &str); 12] = [
    (11, later("Default")),
    (12, later("Tempo")),
    (3, later("Sakura")),
    (4, later("Jellybean")),
    (6, later("Modern")),
    (7, later("Medieval")),
    (8, later("8Bit")),
    (10, later("Vampyre")),
    (13, later("Monkey Bars")),
    (14, later("Mainframe")),
    (15, later("Headbang")),
    (16, later("Journal")),
];
/// Discord's effects, by `effect_id`, in its order.
const EFFECTS: [(u8, &str); 7] = [
    (1, later("Solid")),
    (2, later("Gradient")),
    (3, later("Neon")),
    (4, later("Toon")),
    (5, later("Pop")),
    (8, later("Gummy")),
    (7, later("Prism")),
];

/// Opens the window on the style the core's editor has.
pub fn open(w: &mut Window) {
    let Some(core) = w.client.state().profile_editor.as_ref() else {
        return;
    };
    let key = core
        .name_colours
        .iter()
        .map(|colour| format!("{colour:06x}"))
        .collect::<Vec<_>>()
        .join(",");
    let draft = StyleDraft::new(core.name_font.unwrap_or(11), core.name_effect, key);
    let ui = &mut w.areas.profile.editor;
    ui.stop();
    ui.style_code = TextEdit::new(draft.code());
    ui.style = Some(draft);
}

/// Takes the typed code into the colour it's for. True when it changed.
pub fn sync(w: &mut Window) -> bool {
    let ui = &mut w.areas.profile.editor;
    let Some(draft) = ui.style.as_mut() else {
        return false;
    };
    let typed = ui.style_code.text.clone();
    if typed == draft.told {
        return false;
    }
    draft.told.clone_from(&typed);
    if let Some(rgb) = parse(&typed) {
        let slot = draft.slot;
        draft.paint(slot, rgb);
    }
    true
}

/// Shows the code of `slot`, and puts the field on it.
fn aim(w: &mut Window, slot: usize) {
    let ui = &mut w.areas.profile.editor;
    if let Some(draft) = ui.style.as_mut() {
        draft.slot = slot;
        let code = draft.code();
        draft.told.clone_from(&code);
        ui.style_code.replace_text(code);
    }
}

fn choose(w: &mut Window, change: impl FnOnce(&mut StyleDraft)) {
    if let Some(draft) = w.areas.profile.editor.style.as_mut() {
        change(draft);
    }
    aim(w, 0);
}

fn surprise(w: &mut Window) {
    let tick = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as usize);
    choose(w, |draft| {
        draft.font = FACES[tick % FACES.len()].0;
        draft.effect = EFFECTS[(tick / 7) % EFFECTS.len()].0;
        let list = presets(draft.effect);
        list[(tick / 53) % list.len()].clone_into(&mut draft.key);
    });
}

fn apply(w: &mut Window) {
    if let Some(draft) = w.areas.profile.editor.style.take() {
        w.dispatch(Action::ChooseNameStyle {
            font: draft.font,
            effect: draft.effect,
            colours: draft.key,
        });
    }
}

/// Escape ends the window.
pub fn escape(w: &mut Window) -> bool {
    w.areas.profile.editor.style.take().is_some()
}

/// A tile of the choices: raised, the chosen one in the accent's edge.
fn tile(
    look: &Look,
    key: String,
    label: &str,
    chosen: bool,
    face: TextStyle,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w(TILE)
        .h(44.0)
        .center()
        .radius(6.0)
        .fill(look.raised)
        .border(if chosen { 2.0 } else { 0.0 }, look.accent)
        .hover(look.hover)
        .on_press(press)
        .child(
            text(label.to_owned())
                .font(face)
                .color(look.text)
                .truncate(),
        )
}

fn grid(tiles: Vec<El>) -> El {
    let mut grid = row().w_full().gap(8.0).flex_wrap();
    for tile in tiles {
        grid = grid.child(tile);
    }
    grid
}

fn swatch(
    look: &Look,
    key: String,
    label: &str,
    colour: u32,
    chosen: bool,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .size(SWATCH, SWATCH)
        .radius(SWATCH / 2.0)
        .fill(rgb(colour))
        .border(
            if chosen { 3.0 } else { 1.0 },
            if chosen { look.accent } else { look.line },
        )
        .on_press(press)
}

fn label(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::HEADING)
        .color(look.secondary)
}

/// The window over the editor, while it's open.
pub fn window(w: &Window) -> Option<El> {
    let draft = w.areas.profile.editor.style.as_ref()?;
    let look = &w.look;
    let faces = FACES.iter().map(|&(font, name)| {
        tile(
            look,
            format!("name-style/font/{font}"),
            &fonts::shown_name(font, tr(name)),
            draft.font == font,
            type_::ROW.family(fonts::name_family(font)),
            move |w| {
                choose(w, |draft| draft.font = font);
            },
        )
    });
    let effects = EFFECTS.iter().map(|&(effect, name)| {
        tile(
            look,
            format!("name-style/effect/{effect}"),
            tr(name),
            draft.effect == effect,
            type_::ROW,
            move |w| {
                choose(w, |draft| {
                    draft.effect = effect;
                    presets(effect)[0].clone_into(&mut draft.key);
                });
            },
        )
    });
    let mut colours = row().w_full().gap(8.0).flex_wrap();
    for (index, &preset) in presets(draft.effect).iter().enumerate() {
        let first = preset.split(',').next().and_then(parse).unwrap_or(0);
        colours = colours.child(swatch(
            look,
            format!("name-style/preset/{index}"),
            preset,
            first,
            draft.key == preset,
            move |w| choose(w, |draft| preset.clone_into(&mut draft.key)),
        ));
    }
    let own = handles(draft.effect);
    let mut mine = col().w_full().gap(8.0);
    if own > 1 {
        let mut handle_row = row().gap(8.0);
        for slot in 0..own {
            handle_row = handle_row.child(swatch(
                look,
                format!("name-style/handle/{slot}"),
                tr("Colour"),
                draft.colour(slot),
                draft.slot == slot,
                move |w| aim(w, slot),
            ));
        }
        mine = mine.child(handle_row);
    }
    if own > 0 {
        mine = mine.child(form::field(
            look,
            &w.areas.profile.editor.style_code,
            CODE,
            tr("Colour"),
            "rrggbb",
            |w| &mut w.areas.profile.editor.style_code,
        ));
    }
    let name = w
        .client
        .state()
        .profile_editor
        .as_ref()
        .and_then(|core| core.profile.as_ref())
        .map(|profile| profile.fallback.name.clone())
        .unwrap_or_default();
    let ink = rgb(draft.colour(0));
    let sample = col()
        .key("name-style/sample")
        .w_full()
        .padding(16.0)
        .gap(6.0)
        .radius(10.0)
        .fill(look.chat)
        .child(fonts::name_text(draft.font, tr("Gg"), type_::HERO).color(ink))
        .child(
            fonts::name_text(draft.font, &name, type_::TITLE)
                .color(ink)
                .truncate(),
        )
        .child(form::note(
            look,
            tr("Colours and effects don't show in servers, and may look different across Discord."),
        ));
    let changed = draft.changed();
    let body = col()
        .w_full()
        .padding(24.0)
        .gap(12.0)
        .fill(look.sidebar)
        .radius(16.0)
        .child(
            text(tr("Change Display Name Style").to_owned())
                .font(type_::HERO)
                .color(look.text),
        )
        .child(label(look, tr("Font")))
        .child(grid(faces.collect()))
        .child(label(look, tr("Effect")))
        .child(grid(effects.collect()))
        .child(label(look, tr("Colour")))
        .child(colours)
        .child(mine)
        .child(sample)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(small_button(
                    look,
                    "name-style/surprise",
                    tr("Surprise Me"),
                    Kind::Plain,
                    surprise,
                ))
                .child(small_button(
                    look,
                    "name-style/close",
                    tr("Close"),
                    Kind::Plain,
                    |w| {
                        w.areas.profile.editor.style = None;
                    },
                ))
                .child(if changed {
                    small_button(look, "name-style/apply", tr("Apply"), Kind::Primary, apply)
                } else {
                    row()
                        .key("name-style/apply")
                        .h(30.0)
                        .px(10.0)
                        .center()
                        .radius(6.0)
                        .fill(look.raised.alpha(0.5))
                        .child(
                            text(tr("Apply").to_owned())
                                .font(type_::SMALL)
                                .color(look.muted),
                        )
                }),
        );
    Some(modal(w, "name-style", WIDTH, body, |w| {
        w.areas.profile.editor.style = None;
    }))
}
