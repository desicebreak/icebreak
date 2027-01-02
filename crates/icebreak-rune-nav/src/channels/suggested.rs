//! A channel under the sidebar's Suggested heading, with the X that takes it
//! out of there for good (`suggested.rs` of `icebreak-rune-kit` picks them).

use icebreak_app_state::Action;
use icebreak_model::chat::ChatRoom;
use icebreak_rune_kit::{
    icons, places::channel_icon, suggested, widgets::count_pill, window::Window,
};
use icebreak_text::i18n::{fill, tr};
use rune::{El, TextStyle, el, row, text};

pub(super) fn view(w: &Window, room: &ChatRoom, height: f32) -> El {
    let look = &w.look;
    let open = w.client.state().chosen() == Some(room.id.as_str());
    let (chosen, dismissed) = (room.id.clone(), room.id.clone());
    let dismiss = fill(tr("Stop suggesting {}"), &[&room.name]);
    let mut line = row()
        .key("suggested/open")
        .role("button")
        .label(room.name.as_str())
        .focusable(true)
        .w_full()
        .h(height - 2.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| w.dispatch(Action::SelectRoom(chosen.clone())))
        .child(icons::draw(channel_icon(room), 20.0, look.text))
        .child(
            text(room.name.clone())
                .font(TextStyle::new(16.0, 500.0))
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if open {
        line = line.fill(look.active).hover(look.active);
    } else {
        line = line.child(
            el().key("row/unread")
                .absolute(-12.0, (height - 10.0) / 2.0)
                .size(8.0, 8.0)
                .radius(4.0)
                .fill(look.text),
        );
    }
    if room.mentions > 0 {
        line = line.child(count_pill(look, room.mentions));
    }
    el().w_full().h(height).child(
        line.child(
            row()
                .key("suggested/dismiss")
                .role("button")
                .label(dismiss.as_str())
                .help(dismiss)
                .focusable(true)
                .size(22.0, 22.0)
                .center()
                .radius(5.0)
                .hover(look.active)
                .on_press(move |w: &mut Window| suggested::dismiss(w, &dismissed))
                .child(icons::draw(&icons::X, 14.0, look.secondary)),
        ),
    )
}
