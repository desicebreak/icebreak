//! Choosing a microphone, speakers or a camera: a field naming the one in
//! use, whose press opens the list of the others under it.

use super::*;
use crate::settings::dropdown;

/// The field for `devices`, the `chosen` one's name in it, or for sound the
/// one the system uses when none was, as the list names it. None when there are none to choose from.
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
    let ids: Vec<String> = devices.iter().map(|device| device.id.clone()).collect();
    let (names, current) = device::device_rows(devices, chosen);
    // No camera is the system's own, so without a choice none is named.
    let current = current.filter(|_| prefix != "camera" || chosen.is_some());
    let items = names.iter().enumerate().map(|(at, name)| dropdown::Item {
        key: match devices.get(at) {
            Some(device) => format!("settings/{prefix}/{}", device.id),
            None => format!("settings/{prefix}/gone"),
        },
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
            // One that isn't connected is listed, but chosen already.
            if let Some(id) = ids.get(at) {
                w.dispatch(Action::Voice(pick(id.clone())));
                meter::device_changed(w, prefix, tx);
            }
        },
    ))
}
