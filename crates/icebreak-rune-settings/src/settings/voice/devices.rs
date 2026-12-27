//! Choosing a microphone, speakers or a camera: a field naming the one in
//! use, whose press opens the list of the others under it.

use super::*;
use crate::settings::dropdown;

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
    let current = devices
        .iter()
        .position(|device| chosen == Some(device.id.as_str()));
    let ids: Vec<String> = devices.iter().map(|device| device.id.clone()).collect();
    let names: Vec<String> = devices
        .iter()
        .map(|device| icebreak_rune_kit::device_menu::device_label(&device.name))
        .collect();
    let items = devices
        .iter()
        .zip(&names)
        .map(|(device, name)| dropdown::Item {
            key: format!("settings/{prefix}/{}", device.id),
            name,
        });
    Some(dropdown::view(
        w,
        id,
        prefix,
        items,
        current,
        tr("System default"),
        move |w, at, tx| {
            w.dispatch(Action::Voice(pick(ids[at].clone())));
            meter::device_changed(w, prefix, tx);
        },
    ))
}
