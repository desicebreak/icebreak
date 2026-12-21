//! The menu a caret by the account's mic or headphones opens above it: the
//! devices to choose from, the one in use marked.

use icebreak_app_state::Action;
use icebreak_model::voice::{Command, Device};
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, el, row, text};

use crate::{look::type_, window::Window};

pub trait WindowDeviceMenu {
    /// The input or output menu opens, or closes when it's open.
    fn toggle_device_menu(&mut self, input: bool);
}

impl WindowDeviceMenu for Window {
    fn toggle_device_menu(&mut self, input: bool) {
        let open = self.areas.profile.device_menu == Some(input);
        self.areas.profile.device_menu = (!open).then_some(input);
        if !open {
            self.dispatch(Action::Voice(Command::Devices));
        }
    }
}

/// Escape closes the menu.
pub fn escape(w: &mut Window) -> bool {
    w.areas.profile.device_menu.take().is_some()
}

pub fn overlay(w: &Window) -> Option<El> {
    let input = w.areas.profile.device_menu?;
    let look = &w.look;
    let voice = &w.client.state().voice;
    let (devices, chosen): (&[Device], Option<&str>) = if input {
        (&voice.microphones, voice.microphone.as_deref())
    } else {
        (&voice.speakers, voice.speaker.as_deref())
    };
    let mut list = col().w_full().gap(2.0);
    if devices.is_empty() {
        list = list.child(
            text(tr("Default"))
                .font(type_::ROW)
                .color(look.secondary)
                .padding(8.0),
        );
    }
    for device in devices {
        let on = chosen == Some(device.id.as_str());
        let id = device.id.clone();
        list = list.child(
            row()
                .key(format!(
                    "account/{}/{}",
                    if input { "input" } else { "output" },
                    device.id
                ))
                .role("button")
                .label(&device.name)
                .focusable(true)
                .w_full()
                .px(10.0)
                .py(8.0)
                .gap(8.0)
                .items_center()
                .radius(4.0)
                .fill(if on { look.active } else { look.sidebar })
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    let id = id.clone();
                    w.areas.profile.device_menu = None;
                    w.dispatch(Action::Voice(if input {
                        Command::Microphone(id)
                    } else {
                        Command::Speaker(id)
                    }));
                })
                .child(
                    text(&device.name)
                        .font(type_::ROW)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                ),
        );
    }
    let menu = col()
        .key("account/device-menu")
        .w(280.0)
        .max_h(320.0)
        .padding(8.0)
        .radius(8.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(
            col()
                .key("account/device-scroll")
                .w_full()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        );
    Some(
        el().key("account/device-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .on_press(|w: &mut Window| w.areas.profile.device_menu = None)
            .child(
                el().absolute(72.0, 0.0)
                    .h_full()
                    .pb(62.0)
                    .child(col().h_full().child(el().grow(1.0)).child(menu)),
            ),
    )
}
