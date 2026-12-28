//! The frame rate typed into the last choice of a stream's frame rates, in
//! Go Live's menu and in a live stream's.

use icebreak_model::voice::StreamQuality;
use icebreak_text::i18n::tr;
use rune::{Align, El, TextEdit, Tx, row, text, text_input};

use crate::{look::type_, window::Window};

/// The field as a menu opens: the rate in force where no preset has it.
pub fn start(w: &mut Window, fps: u32) {
    let text = if StreamQuality::FRAME_RATES.contains(&fps) {
        String::new()
    } else {
        fps.to_string()
    };
    w.areas.calls.fps_typed = TextEdit::new(text);
}

/// The rate typed, where a stream can have it.
pub fn typed(w: &Window) -> Option<u32> {
    let fps = w.areas.calls.fps_typed.text.trim().parse().ok()?;
    StreamQuality::takes(fps).then_some(fps)
}

/// The field and its unit; Enter calls `submit`. It's outlined in red while
/// what's typed is no rate a stream can have.
pub fn field(w: &Window, key: &str, submit: fn(&mut Window, &mut Tx)) -> El {
    let look = &w.look;
    let edit = &w.areas.calls.fps_typed;
    let wrong = !edit.text.trim().is_empty() && typed(w).is_none();
    row()
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(
            text_input(edit, type_::MENU)
                .key(key)
                .label(tr("Frame rate"))
                .placeholder(format!("1–{}", StreamQuality::MOST_FPS), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
                .h(w.tap(26.0))
                .px(8.0)
                .radius(4.0)
                .fill(look.field)
                .border(1.0, if wrong { look.danger } else { look.line })
                .on_edit(|w: &mut Window| &mut w.areas.calls.fps_typed)
                .on_submit(submit),
        )
        .child(text("fps").font(type_::MENU).color(look.muted))
}
