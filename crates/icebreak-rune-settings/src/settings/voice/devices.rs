//! Choosing a microphone, speakers or a camera: a field naming the one in
//! use, whose press opens the list of the others under it.

use super::*;
use icebreak_rune_kit::icons;
use rune::{Tx, el, row};

/// The field for `devices`, the `chosen` one's name in it, or the system's
/// when none was. None when there are none to choose from.
pub(super) fn select(
    w: &Window,
    id: &str,
    prefix: &'static str,
    devices: &[Device],
    chosen: Option<&str>,
    pick: fn(String) -> Command,
) -> Option<El> {
    if devices.is_empty() {
        return None;
    }
    let look = &w.look;
    let open = w.areas.settings.device_open == Some(prefix);
    let current = devices
        .iter()
        .position(|device| chosen == Some(device.id.as_str()));
    let name = current.map_or(tr("System default"), |at| devices[at].name.as_str());
    let field = row()
        .key(format!("{id}/field"))
        .role("combobox")
        .label(name)
        .focusable(true)
        .w_full()
        .h(w.tap(40.0))
        .px(12.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .fill(look.field)
        .border(1.0, if open { look.accent } else { look.line })
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            let ui = &mut w.areas.settings;
            ui.device_open = (ui.device_open != Some(prefix)).then_some(prefix);
        })
        .child(
            text(name)
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(icons::draw(
            if open {
                &icons::CHEVRON_UP
            } else {
                &icons::CHEVRON_DOWN
            },
            16.0,
            look.muted,
        ));
    let mut out = col().w_full().gap(4.0).child(field);
    if open {
        let options = devices.iter().enumerate().map(|(at, device)| {
            let id = device.id.clone();
            let on = current == Some(at);
            row()
                .key(format!("settings/{prefix}/{}", device.id))
                .role("option")
                .label(&device.name)
                .focusable(true)
                .w_full()
                .h(w.tap(34.0))
                .px(10.0)
                .gap(8.0)
                .items_center()
                .radius(6.0)
                .fill(if on { look.active } else { look.field })
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut Tx| {
                    w.areas.settings.device_open = None;
                    w.dispatch(Action::Voice(pick(id.clone())));
                    meter::device_changed(w, prefix, tx);
                })
                .child(
                    text(&device.name)
                        .font(type_::ROW)
                        .color(look.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(if on {
                    icons::draw(&icons::CHECK, 16.0, look.accent)
                } else {
                    el()
                })
        });
        out = out.child(
            col()
                .key(format!("{id}/list"))
                .role("listbox")
                .w_full()
                .padding(4.0)
                .gap(2.0)
                .radius(8.0)
                .fill(look.field)
                .border(1.0, look.line)
                .children(options),
        );
    }
    Some(out)
}
