//! Discord's Display Name Style window, opened from the editor's tile: the
//! name's font, its effect and its colours (Discord's presets for each
//! effect, or one's own as a hex code, a gradient's two and a prism's five
//! each on a handle), with how the name looks. Apply hands the style to the
//! core (`Action::ChooseNameStyle`), which keeps it with the profile's other
//! edits until they're saved.
//!
//! A style's colours are kept as Discord's are written: hex joined by
//! commas.

use icebreak_core::{
    application::Action,
    i18n::{later, tr},
};
use rune::{El, TextEdit, TextStyle, col, el, row, text};

use super::{
    kit::{Kind, small_button},
    profile_kit::modal,
    server_settings::form,
};
use crate::{
    fonts,
    look::{Look, rgb, type_},
    window::Window,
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

/// Each effect's presets, as Discord's window offers them.
const SOLID: [&str; 7] = [
    "f0f0f2", "26e36e", "1f99ec", "c32cfe", "da034a", "f93824", "c6a617",
];
const NEON: [&str; 7] = [
    "6b20ee", "26e36e", "1f99ec", "c32cfe", "da034a", "f93824", "c6a617",
];
const TOON: [&str; 7] = [
    "f52399", "26e36e", "1f99ec", "c32cfe", "da034a", "f93824", "c6a617",
];
const POP: [&str; 7] = [
    "12d088", "26e36e", "1f99ec", "c32cfe", "da034a", "f93824", "c6a617",
];
const GRADIENT: [&str; 5] = [
    "2dafa7,fec491",
    "ca63fa,417ae4",
    "7c61c4,6bba9f",
    "edaab1,e577da",
    "f39054,e764cf",
];
const GUMMY: [&str; 7] = [
    "eaaad6,aadef1,baa8ef,baebcc",
    "fe70c2,f550a8,fe9bd6,da6cb8",
    "ffb67c,ff9571,ff7e7a,f06c8b",
    "c4ed66,98de61,6dcd64,46bc67",
    "7db8fe,8fe0d0,9d95f5,67cff0",
    "d77cfe,b56cfe,e45de5,8c6dfe",
    "d83b60,c94ccb,8c5dfe,b06dfe",
];
const PRISM: [&str; 4] = [
    "fe9444,37ee80,fee048,ff4ed3,5966f2",
    "90c464,68e971,fed84f,fe63bd,b458e0",
    "7ed8ed,7dbbfe,828bfe,ad72fe,d17bed",
    "a5160f,d32f15,f45e18,fc8d05,feb122",
];

fn presets(effect: u8) -> &'static [&'static str] {
    match effect {
        2 => &GRADIENT,
        3 => &NEON,
        4 => &TOON,
        5 => &POP,
        7 => &PRISM,
        8 => &GUMMY,
        _ => &SOLID,
    }
}

/// How many colours one's own style has: a gradient's two ends, a prism's
/// five, one for the rest; a gummy's can only be Discord's.
fn handles(effect: u8) -> usize {
    match effect {
        2 => 2,
        7 => 5,
        8 => 0,
        _ => 1,
    }
}

fn parse(code: &str) -> Option<u32> {
    let hex = code.trim().trim_start_matches('#');
    (hex.len() == 6)
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
}

/// What the window holds while it's open.
pub struct StyleDraft {
    start: (u8, u8, String),
    font: u8,
    effect: u8,
    /// The colours as written, joined by commas.
    key: String,
    /// The colour the code field is for.
    slot: usize,
    /// What the code field held at the last look.
    told: String,
}

impl StyleDraft {
    fn new(font: u8, effect: u8, key: String) -> Self {
        let effect = effect.max(1);
        let key = if key.is_empty() {
            presets(effect)[0].to_owned()
        } else {
            key
        };
        Self {
            start: (font, effect, key.clone()),
            font,
            effect,
            key,
            slot: 0,
            told: String::new(),
        }
    }

    fn changed(&self) -> bool {
        let (font, effect, key) = &self.start;
        self.font != *font || self.effect != *effect || self.key != *key
    }

    fn colours(&self) -> impl Iterator<Item = u32> + '_ {
        self.key.split(',').filter_map(parse)
    }

    fn colour(&self, slot: usize) -> u32 {
        self.colours().nth(slot).unwrap_or(0)
    }

    /// The code under the field.
    fn code(&self) -> String {
        format!("{:06x}", self.colour(self.slot))
    }

    /// One colour of one's own, the others as they were.
    fn paint(&mut self, slot: usize, rgb: u32) {
        let mut parts: Vec<String> = self.key.split(',').map(str::to_owned).collect();
        parts.resize(handles(self.effect).max(1), "000000".to_owned());
        parts[slot] = format!("{rgb:06x}");
        self.key = parts.join(",");
    }
}

/// Opens the window on the style the core's editor has.
pub(crate) fn open(w: &mut Window) {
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
pub(crate) fn sync(w: &mut Window) -> bool {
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
pub(crate) fn escape(w: &mut Window) -> bool {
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
pub(crate) fn window(w: &Window) -> Option<El> {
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
        .child(text(tr("Gg").to_owned()).font(type_::HERO).color(ink))
        .child(text(name).font(type_::TITLE).color(ink).truncate())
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
    Some(modal("name-style", WIDTH, body, |w| {
        w.areas.profile.editor.style = None;
    }))
}
