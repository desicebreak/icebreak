//! An X server of a test's own, and a window on it, for X11 capture's tests
//! here and the share's in other crates. The dev shell brings Xvfb.

use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
};

use x11rb::{
    connection::Connection,
    protocol::xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, PropMode, WindowClass},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

/// An X server with one 320×240 screen, black, stopped when dropped.
pub struct Xvfb {
    server: Child,
    pub display: String,
}

impl Xvfb {
    /// None where there's no Xvfb.
    pub fn start() -> Option<Self> {
        let mut server = Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", "320x240x24"])
            .args(["-br", "-nolisten", "tcp"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut number = String::new();
        BufReader::new(server.stdout.take()?)
            .read_line(&mut number)
            .ok()?;
        Some(Self {
            server,
            display: format!(":{}", number.trim()),
        })
    }
}

impl Drop for Xvfb {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

/// The colour of the window [`show_window`] shows, as XRGB.
pub const COLOUR: u32 = 0x3366cc;

/// Shows a 64×48 window of [`COLOUR`] at (100, 80) on `display`, listed
/// as a window manager lists its clients, titled `title`. The connection
/// keeps it open.
pub fn show_window(display: &str, title: &str) -> (RustConnection, u32) {
    let (connection, screen) = x11rb::connect(Some(display)).unwrap();
    let root = connection.setup().roots[screen].root;
    let window = connection.generate_id().unwrap();
    connection
        .create_window(
            24,
            window,
            root,
            100,
            80,
            64,
            48,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().background_pixel(COLOUR),
        )
        .unwrap();
    let atom = |name: &str| {
        connection
            .intern_atom(false, name.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom
    };
    let (clients, named, utf8) = (
        atom("_NET_CLIENT_LIST"),
        atom("_NET_WM_NAME"),
        atom("UTF8_STRING"),
    );
    connection
        .change_property8(PropMode::REPLACE, window, named, utf8, title.as_bytes())
        .unwrap();
    connection
        .change_property32(
            PropMode::REPLACE,
            root,
            clients,
            AtomEnum::WINDOW,
            &[window],
        )
        .unwrap();
    connection.map_window(window).unwrap();
    // Drawn once the server has answered.
    connection.get_input_focus().unwrap().reply().unwrap();
    (connection, window)
}
