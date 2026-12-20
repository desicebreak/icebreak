//! Windows calls no low-level hook of a process registered for raw keyboard
//! and mouse input while one of its windows has the focus, and Rune's event
//! loop registers the process, as winit's did, for device events nothing in
//! Icebreak reads. Without letting go of that, keybinds worked in every app
//! but Icebreak itself (issue #249).

use std::ptr;

use windows_sys::Win32::UI::Input::{
    GetRegisteredRawInputDevices, RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices,
};

/// The usage page of keyboards and mice, and the usage of each.
const GENERIC: u16 = 0x01;
const MOUSE: u16 = 0x02;
const KEYBOARD: u16 = 0x06;

/// Lets go of the raw keyboard and mouse input the process is registered
/// for, which logs.
pub(super) fn drop_it() {
    let mut registered = [RAWINPUTDEVICE::default(); 16];
    let mut count = registered.len() as u32;
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    // SAFETY: `registered` holds `count` devices of `size` bytes each.
    let found = unsafe { GetRegisteredRawInputDevices(registered.as_mut_ptr(), &mut count, size) };
    // More than fit, or an error: both names are let go unseen.
    let all = [MOUSE, KEYBOARD];
    let usages: Vec<u16> = match found {
        u32::MAX => all.to_vec(),
        found => registered[..found as usize]
            .iter()
            .filter(|device| device.usUsagePage == GENERIC && all.contains(&device.usUsage))
            .map(|device| device.usUsage)
            .collect(),
    };
    if usages.is_empty() {
        return;
    }
    let devices: Vec<RAWINPUTDEVICE> = usages
        .iter()
        .map(|&usage| RAWINPUTDEVICE {
            usUsagePage: GENERIC,
            usUsage: usage,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: ptr::null_mut(),
        })
        .collect();
    // SAFETY: `devices` holds that many devices of `size` bytes each.
    let dropped =
        unsafe { RegisterRawInputDevices(devices.as_ptr(), devices.len() as u32, size) } != 0;
    tracing::info!(
        ?usages,
        dropped,
        "raw input let go, so the keybind hooks hear keys with Icebreak focused"
    );
}
