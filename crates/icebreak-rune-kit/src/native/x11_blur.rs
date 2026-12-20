//! KWin's blur behind an X11 window: the `_KDE_NET_WM_BLUR_BEHIND_REGION`
//! property, empty for the whole window, or none. KWin and the window
//! managers that follow it blur what's behind the window as they blur their
//! own, with no say in how much.
//!
//! The window is Rune's, found from its raw handle; the property is set
//! through `x11rb` on a connection of its own, which closes again: it's set
//! when the window is made or the See-through look changes, never per frame.

use rune::{WindowHandle, raw_window_handle::RawWindowHandle};
use x11rb::{
    connection::Connection as _,
    protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode},
    wrapper::ConnectionExt as _,
};

/// The property KWin reads.
const BLUR: &[u8] = b"_KDE_NET_WM_BLUR_BEHIND_REGION";

/// Asks the window manager to blur behind `window`, or to stop. Whether it
/// lists the property as supported; none when `window` isn't an X11 window or
/// the X server can't be asked.
pub(super) fn ask(window: &WindowHandle, on: bool) -> Option<bool> {
    let id = window
        .with_raw_handle(|handle| match handle.as_raw() {
            RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
            RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
            _ => None,
        })
        .ok()??;
    set(None, id, on)
}

/// [`ask`] for the window `id` on the X server `display` names (`$DISPLAY`
/// when none): the tests' way in.
fn set(display: Option<&str>, window: u32, on: bool) -> Option<bool> {
    let (connection, screen) = x11rb::connect(display).ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    let atom = |name: &[u8]| {
        connection
            .intern_atom(false, name)
            .ok()?
            .reply()
            .ok()
            .map(|reply| reply.atom)
    };
    let blur = atom(BLUR)?;
    let listed = atom(b"_NET_SUPPORTED")?;
    let supported = connection
        .get_property(false, root, listed, AtomEnum::ATOM, 0, u32::MAX / 4)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .and_then(|reply| reply.value32().map(|mut atoms| atoms.any(|at| at == blur)))
        .unwrap_or(false);
    if on {
        connection
            .change_property32(PropMode::REPLACE, window, blur, AtomEnum::CARDINAL, &[])
            .ok()?
            .check()
            .ok()?;
    } else {
        connection
            .delete_property(window, blur)
            .ok()?
            .check()
            .ok()?;
    }
    Some(supported)
}

#[cfg(test)]
mod tests {
    use std::process::{Child, Command, Stdio};

    use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};

    use super::*;

    /// An X server of its own, for the test's window.
    struct Server(Child);

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn server(display: &str) -> Server {
        let child = Command::new("Xvfb")
            .args([display, "-screen", "0", "320x200x24", "-nolisten", "tcp"])
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb on PATH");
        let server = Server(child);
        for _ in 0..100 {
            if x11rb::connect(Some(display)).is_ok() {
                return server;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("Xvfb did not start");
    }

    /// By hand, with Xvfb on the path: `nix shell nixpkgs#xvfb --command
    /// cargo test -p icebreak-rune x11_blur -- --ignored`.
    #[test]
    #[ignore = "starts Xvfb"]
    fn the_property_goes_on_the_window_and_comes_off() {
        let display = ":97";
        let _server = server(display);
        let (connection, screen) = x11rb::connect(Some(display)).unwrap();
        let root = connection.setup().roots[screen].root;
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                0,
                window,
                root,
                0,
                0,
                100,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new(),
            )
            .unwrap();
        connection.flush().unwrap();
        let blur = connection
            .intern_atom(false, BLUR)
            .unwrap()
            .reply()
            .unwrap()
            .atom;
        let present = || {
            connection
                .get_property(false, window, blur, AtomEnum::CARDINAL, 0, 8)
                .unwrap()
                .reply()
                .unwrap()
                .type_
                == u32::from(AtomEnum::CARDINAL)
        };
        assert!(!present());
        // A bare X server lists no window manager's support.
        assert_eq!(set(Some(display), window, true), Some(false));
        assert!(present());
        assert_eq!(set(Some(display), window, false), Some(false));
        assert!(!present());
    }
}
