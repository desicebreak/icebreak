//! The menu a caret by the account's mic or headphones opens above it: the
//! devices to choose from, the one in use marked.

use icebreak_app_state::Action;
use icebreak_model::voice::{Command, Device};
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, col, el, row, text};

use crate::{icons, look::type_, mobile, ui::settings::Section, window::Window};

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
    // With none chosen, the system's own is what's used: the one the system
    // lists as its default, or a row saying so where it lists none.
    let used = devices
        .iter()
        .find(|device| chosen == Some(device.id.as_str()))
        .or_else(|| {
            devices
                .iter()
                .find(|device| device.name.starts_with(DEFAULT))
        })
        .map(|device| device.id.as_str());
    if used.is_none() {
        list = list.child(
            choice(
                w,
                "account/device-default".into(),
                tr("System default"),
                true,
            )
            .on_press(|w: &mut Window| w.areas.profile.device_menu = None),
        );
    }
    let side = if input { "input" } else { "output" };
    for device in devices {
        let on = used == Some(device.id.as_str());
        let id = device.id.clone();
        let key = format!("account/{side}/{}", device.id);
        list = list.child(
            choice(w, key, &device.name, on).on_press(move |w: &mut Window| {
                let id = id.clone();
                w.areas.profile.device_menu = None;
                w.dispatch(Action::Voice(if input {
                    Command::Microphone(id)
                } else {
                    Command::Speaker(id)
                }));
            }),
        );
    }
    let title = if input {
        tr("Input Device")
    } else {
        tr("Output Device")
    };
    let settings = row()
        .key("account/device-settings")
        .role("button")
        .label(tr("Voice Settings"))
        .focusable(true)
        .w_full()
        .h(w.tap(36.0))
        .px(10.0)
        .items_center()
        .radius(4.0)
        .hover(look.hover)
        .on_press(|w: &mut Window| {
            w.areas.profile.device_menu = None;
            w.open_settings_on(Section::Voice);
        })
        .child(
            text(tr("Voice Settings"))
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0),
        )
        .child(icons::draw(&icons::SETTINGS, 16.0, look.secondary));
    let menu = col()
        .key("account/device-menu")
        .padding(8.0)
        .gap(4.0)
        .child(
            text(title)
                .font(type_::HEADING)
                .color(look.muted)
                .px(10.0)
                .py(4.0),
        )
        .child(
            col()
                .key("account/device-scroll")
                .w_full()
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(el().w_full().h(1.0).fill(look.line))
        .child(settings);
    if w.compact() {
        return Some(mobile::bottom_sheet(
            w,
            "account/device-sheet",
            menu.w_full(),
            |w| w.areas.profile.device_menu = None,
        ));
    }
    let menu = menu
        .w(280.0)
        .max_h(360.0)
        .radius(8.0)
        .fill(look.sidebar)
        .border(1.0, look.line);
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

/// How the system's sound service names what it uses itself.
const DEFAULT: &str = "default: ";

/// A device as its row names it, the system's own as Discord's "Default".
pub fn device_label(name: &str) -> String {
    match name.strip_prefix(DEFAULT) {
        Some(device) => i18n::fill(tr("Default ({})"), &[&device]),
        None => name.to_owned(),
    }
}

/// A device's row: its name, over two lines when it's long, and a tick on
/// the one in use.
fn choice(w: &Window, key: String, name: &str, on: bool) -> El {
    let look = &w.look;
    let name = device_label(name);
    row()
        .key(key)
        .role("button")
        .label(name.as_str())
        .focusable(true)
        .w_full()
        .min_h(w.tap(0.0))
        .px(10.0)
        .py(8.0)
        .gap(8.0)
        .items_center()
        .radius(4.0)
        .hover(look.hover)
        .child(
            text(name)
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .max_lines(2),
        )
        .children(on.then(|| icons::draw(&icons::CHECK, 16.0, look.accent)))
}
