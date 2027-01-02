//! Input sensitivity: one bar that is both the microphone's level and the
//! slider of how loud it has to be, and the number to type it as.

use super::meter::{AVAILABLE, GateMeter};
use icebreak_audio::noise::DEFAULT_SENSITIVITY;
use icebreak_model::chat::Presence;
use icebreak_text::i18n::tr;
use rune::{Align, Drag, El, Phase, Tx, el, row, text, text_input};

use super::{
    super::{catalog::Key, form},
    meter,
};
use icebreak_rune_kit::{look::type_, motion, widgets::presence_color, window::Window};

/// The quietest the gate can be set to.
const LOWEST: i32 = -80;
const KNOB: f32 = 18.0;
const BAR: f32 = 10.0;

const ID: &str = "settings/sensitivity";

fn decibels(w: &Window) -> i32 {
    w.prefs
        .voice
        .input_sensitivity
        .unwrap_or(DEFAULT_SENSITIVITY as i32)
        .clamp(LOWEST, 0)
}

/// How far along the bar a level is.
fn along(db: f32) -> f32 {
    (1.0 - db / LOWEST as f32).clamp(0.0, 1.0)
}

/// The level typed: with or without its sign or unit, as nobody means a
/// level over 0.
fn typed(text: &str) -> Option<i32> {
    let number = text
        .trim()
        .trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace())
        .trim_start_matches(['-', '\u{2212}', '+']);
    let number: f32 = number.trim().replace(',', ".").parse().ok()?;
    (number.is_finite() && number <= -LOWEST as f32).then(|| -(number.round() as i32))
}

/// Keeps the number in its field what the gate has, but while it's typed.
pub(super) fn sync(w: &mut Window) {
    if w.areas.settings.meter.typing {
        return;
    }
    let now = decibels(w).to_string();
    let field = &mut w.areas.settings.meter.typed;
    if field.text != now {
        field.replace_text(&now);
    }
}

/// Takes what's typed; what's no level goes back to what it was.
fn take(w: &mut Window) {
    if let Some(level) = typed(&w.areas.settings.meter.typed.text)
        && level != decibels(w)
    {
        w.prefs.set_sensitivity(level);
    }
    w.areas.settings.meter.typing = false;
    sync(w);
}

/// The setting. It rests, saying why, while the microphone goes out raw.
pub(super) fn view(w: &Window) -> El {
    if !w.prefs.voice.voice_modules.processed() {
        let why = tr(
            "Off while your microphone goes out raw or in stereo: voice activity sends all the time.",
        );
        return form::setting_below(w, ID, Key::InputSensitivity, None, Some(form::note(w, why)));
    }
    let trouble = if !AVAILABLE {
        Some(tr(
            "Discord voice and its level aren't available on this system yet.",
        ))
    } else if w
        .areas
        .settings
        .gate
        .as_ref()
        .is_some_and(GateMeter::failed)
    {
        Some(tr(
            "Icebreak can't read this microphone. Check that it's connected, or choose another.",
        ))
    } else {
        None
    };
    let below = rune::col()
        .w_full()
        .gap(4.0)
        .child(bar(w))
        .children(trouble.map(|trouble| form::note(w, trouble)));
    form::setting_below(
        w,
        ID,
        Key::InputSensitivity,
        Some(
            row()
                .gap(12.0)
                .items_center()
                .child(said(w))
                .child(number(w)),
        ),
        Some(below),
    )
}

fn said(w: &Window) -> El {
    let sending = w
        .areas
        .settings
        .gate
        .as_ref()
        .is_some_and(GateMeter::sending);
    let said = text(if sending {
        tr("Sending")
    } else {
        tr("Not sending")
    })
    .key("settings/sensitivity/sending")
    .font(type_::SMALL)
    .color(if sending {
        presence_color(&w.look, Presence::Online)
    } else {
        w.look.muted
    });
    // As wide either way, so that the words beside it stay where they are.
    row().min_w(72.0).justify_end().child(said)
}

/// The level as a number one can type over.
fn number(w: &Window) -> El {
    let look = &w.look;
    let ui = &w.areas.settings.meter;
    let wrong = ui.typing && typed(&ui.typed.text).is_none();
    row()
        .h(w.tap(32.0))
        .px(10.0)
        .gap(4.0)
        .items_center()
        .radius(6.0)
        .fill(look.field)
        .border(1.0, if wrong { look.danger } else { look.line })
        .child(
            text_input(&ui.typed, type_::ROW)
                .key("settings/sensitivity/number")
                .label(tr("Input sensitivity"))
                .align_y(Align::Center)
                .color(look.text)
                .w(30.0)
                .h_full()
                .on_edit(|w: &mut Window| &mut w.areas.settings.meter.typed)
                .on_focus_change(|w: &mut Window, focused, _: &mut Tx| {
                    if focused {
                        w.areas.settings.meter.typing = true;
                    } else {
                        take(w);
                    }
                })
                .on_submit(|w: &mut Window, _: &mut Tx| take(w)),
        )
        .child(text("dB").font(type_::SMALL).color(look.muted))
}

/// The bar: the level grey up to the knob, where it isn't sent, and green
/// past it. The knob is dragged, pressed to, or moved with the arrow keys.
fn bar(w: &Window) -> El {
    let look = &w.look;
    let wide = w.areas.settings.meter.width;
    let now = decibels(w);
    let gate = (along(now as f32) * wide).clamp(0.0, wide);
    let level = along(meter::level(w)) * wide;
    let lit = |ink| {
        el().absolute(0.0, 0.0)
            .h_full()
            .animated_width(level, motion::LEVEL)
            .fill(ink)
    };
    let green = presence_color(look, Presence::Online);
    let track = el()
        .key("settings/sensitivity/meter")
        .absolute(0.0, (KNOB - BAR) / 2.0)
        .w_full()
        .h(BAR)
        .clip_rounded(BAR / 2.0)
        .fill(look.hover)
        .child(lit(look.muted.alpha(0.55)))
        // The same level again, seen only past the knob.
        .child(
            el().absolute(gate, 0.0)
                .w((wide - gate).max(0.0))
                .h_full()
                .clip_rounded(0.0)
                .child(el().absolute(-gate, 0.0).w(wide).h_full().child(lit(green))),
        );
    let knob = el()
        .key("settings/sensitivity/knob")
        .absolute((gate - KNOB / 2.0).clamp(0.0, (wide - KNOB).max(0.0)), 0.0)
        .size(KNOB, KNOB)
        .radius(KNOB / 2.0)
        .fill(look.text)
        .border(3.0, look.chat);
    row()
        .key("settings/sensitivity/slider")
        .role("slider")
        .label(tr("Input sensitivity"))
        .focusable(true)
        .w_full()
        .h(w.tap(26.0))
        .items_center()
        .on_layout(|w: &mut Window, [_, _, wide, _]| w.areas.settings.meter.width = wide)
        .on_drag(|w: &mut Window, drag: &mut Drag, _| {
            let at = (drag.x / drag.w.max(1.0)).clamp(0.0, 1.0);
            let level = (LOWEST as f32 * (1.0 - at)).round() as i32;
            w.areas.settings.meter.typing = false;
            if drag.phase == Phase::Up {
                w.prefs.set_sensitivity(level);
            } else {
                w.prefs.try_sensitivity(level);
            }
        })
        .on_step(move |w: &mut Window, by, _| {
            w.areas.settings.meter.typing = false;
            w.prefs.set_sensitivity(now + by);
        })
        .child(el().w_full().h(KNOB).child(track).child(knob))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_typed_with_or_without_its_sign_and_unit() {
        for (text, level) in [
            ("-60", Some(-60)),
            ("60", Some(-60)),
            (" \u{2212}42.4 dB", Some(-42)),
            ("0", Some(0)),
            ("-81", None),
            ("loud", None),
            ("", None),
        ] {
            assert_eq!(typed(text), level, "{text}");
        }
    }

    #[test]
    fn the_bar_runs_from_the_quietest_to_full() {
        assert_eq!([-100.0, -80.0, -40.0, 0.0].map(along), [0.0, 0.0, 0.5, 1.0]);
    }
}
