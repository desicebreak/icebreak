//! The pill over the end of a window of older messages, which says so and has
//! the way back to the newest. The messages show around it.

use icebreak_app_state::Action;
use icebreak_rune_kit::{look::type_, motion, window::Window};
use icebreak_text::i18n::tr;
use rune::{Color, El, TextStyle, row, text};

const HEIGHT: f32 = 50.0;
/// Between the pill and the composer under it.
const GAP: f32 = 8.0;
/// What the timeline keeps clear under its last message for the pill.
pub(super) const ROOM: f32 = GAP + HEIGHT + 8.0;

pub(super) fn view(w: &Window) -> El {
    let look = &w.look;
    let label = tr("Jump to present");
    let present = row()
        .key("timeline/jump-present")
        .role("button")
        .label(label)
        .focusable(true)
        .h(30.0)
        .px(11.0)
        .center()
        .radius(8.0)
        .fill(look.accent)
        .hover(look.lift(look.accent))
        .press_scale(motion::PRESSED)
        .child(
            text(label)
                .font(TextStyle::new(14.0, 600.0))
                .color(look.on_accent),
        )
        .on_press(|w: &mut Window| w.dispatch(Action::JumpToPresent));
    let pill = row()
        .key("timeline/detached")
        .max_w_full()
        .h(HEIGHT)
        .pl(17.0)
        .pr(10.0)
        .gap(15.0)
        .items_center()
        .radius(16.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .shadow(8.0, 24.0, Color::srgba_u8(0, 0, 0, 90))
        .child(
            text(tr("You're viewing older messages"))
                .font(type_::MENU)
                .color(look.secondary)
                .shrink()
                .min_w(0.0)
                .truncate(),
        )
        .child(present);
    row()
        .px(8.0)
        .justify_center()
        .child(pill)
        .pin(Some(0.0), None, Some(0.0), Some(GAP))
}
