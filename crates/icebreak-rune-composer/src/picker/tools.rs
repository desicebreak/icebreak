//! The composer emoji search row and its skin tone choices.
use super::{PickerTarget, WindowPicker};
use icebreak_app_state::Navigation;
use icebreak_model::{chat::Permission, emoji::with_tone};
use icebreak_rune_kit::{look::type_, window::Window};
use icebreak_text::i18n::tr;
use rune::{El, col, row, text};

fn tone_button(w: &Window, tone: u8, choice: bool) -> El {
    let look = &w.look;
    let glyph = with_tone("👏", tone);
    let key = if choice {
        format!("picker/tone/{tone}")
    } else {
        "picker/tone".into()
    };
    row()
        .key(key)
        .role("button")
        .label(if choice { glyph } else { tr("Skin Tone") })
        .focusable(true)
        .size(40., 40.)
        .radius(6.)
        .center()
        .hover(look.active)
        .child(
            text(glyph)
                .font(rune::TextStyle::new(24., 400.))
                .color(look.text),
        )
        .on_press(move |w: &mut Window| {
            if choice {
                w.prefs.put("emoji_skin_tone", &tone);
                w.picker.tones_open = false;
            } else {
                w.picker.tones_open = !w.picker.tones_open;
            }
        })
}

pub(super) fn emoji_bar(w: &Window, search: El, tone: u8) -> El {
    if w.picker.target != PickerTarget::Composer {
        return search;
    }
    let state = w.client.state();
    let look = &w.look;
    let mut bar = row()
        .w_full()
        .gap(12.)
        .items_center()
        .child(search)
        .child(tone_button(w, tone, false));
    if !w.compact()
        && let Navigation::Server(id) = &state.navigation
        && state.may(id, Permission::Settings)
        && (state.may(id, Permission::ManageExpressions)
            || state.may(id, Permission::CreateExpressions))
    {
        let id = id.clone();
        bar = bar.child(
            row()
                .key("picker/add-emoji")
                .label(tr("Add Emoji"))
                .role("button")
                .focusable(true)
                .w(100.)
                .h(40.)
                .center()
                .radius(6.)
                .fill(look.active)
                .hover(look.hover)
                .child(
                    text(tr("Add Emoji"))
                        .font(type_::MENU)
                        .color(look.text)
                        .truncate(),
                )
                .on_press(move |w: &mut Window| {
                    w.close_picker();
                    icebreak_rune_kit::ui::picker::open_emoji_settings(w, id.clone());
                }),
        );
    }
    if !w.picker.tones_open {
        return bar;
    }
    let mut choices = row().w_full().flex_wrap().justify_end();
    for index in 0..=5 {
        choices = choices.child(tone_button(w, index, true));
    }
    col().w_full().child(bar).child(choices)
}
