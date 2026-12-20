//! What Rune's `desktop-shell` feature gives a desktop and a phone's build
//! leaves out: the system idle time, the taskbar badge and the desktop entry
//! the taskbar finds the icon by. A phone has none of them, so there each
//! does nothing and tells so.

use std::time::Duration;

/// How long the system has had no input, where it says.
#[cfg(desktop)]
pub fn system_idle_time() -> Option<Duration> {
    rune::power::system_idle_time()
}

#[cfg(not(desktop))]
pub fn system_idle_time() -> Option<Duration> {
    None
}

/// The unread count on the taskbar or dock icon; `None` clears it.
#[cfg(desktop)]
pub fn set_app_badge(count: Option<u32>) -> Result<(), impl std::error::Error> {
    rune::taskbar::set_app_badge(count)
}

#[cfg(not(desktop))]
pub fn set_app_badge(_count: Option<u32>) -> Result<(), std::convert::Infallible> {
    Ok(())
}

/// The desktop entry the Linux taskbar finds the window's icon by.
pub fn set_linux_desktop_id(id: &str) {
    #[cfg(desktop)]
    rune::taskbar::set_linux_desktop_id(id);
    #[cfg(not(desktop))]
    let _ = id;
}
