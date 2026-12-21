//! Screens and windows on an X11 server, for a share outside Wayland: what
//! there is to share, and pictures of one through MIT-SHM, which the
//! encoder copies to the GPU once. See docs/client/video.md.

mod capture;

use anyhow::{Context, Result, bail};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{self, AtomEnum, ConnectionExt as _, ImageOrder},
    },
    rust_connection::RustConnection,
};

pub use capture::{Target, X11Capture, X11Picture};

/// A screen the server shows: a RandR monitor, or the whole root window
/// where the server lists none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// The monitor's name, as an atom; 0 for the whole root window.
    pub id: u64,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

/// A connection to the server `display` names, or `DISPLAY` does where
/// it names none, and its default screen's root window.
fn connect(display: Option<&str>) -> Result<(RustConnection, xproto::Window)> {
    let (connection, screen) =
        x11rb::connect(display).context("Icebreak can't reach this desktop's X server.")?;
    let setup = connection.setup();
    if setup.image_byte_order != ImageOrder::LSB_FIRST {
        bail!("This X server sends its pixels most significant byte first.");
    }
    let root = setup
        .roots
        .get(screen)
        .context("the X server has no such screen")?
        .root;
    Ok((connection, root))
}

/// The screens to share, as the server's monitors list them; see [`connect`].
pub fn screens(display: Option<&str>) -> Result<Vec<Monitor>> {
    let (connection, root) = connect(display)?;
    monitors(&connection, root)
}

fn monitors(connection: &RustConnection, root: xproto::Window) -> Result<Vec<Monitor>> {
    let listed = connection
        .randr_get_monitors(root, true)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.monitors)
        .unwrap_or_default();
    if listed.is_empty() {
        let whole = connection.get_geometry(root)?.reply()?;
        return Ok(vec![Monitor {
            id: 0,
            x: 0,
            y: 0,
            width: whole.width,
            height: whole.height,
        }]);
    }
    Ok(listed
        .into_iter()
        .map(|monitor| Monitor {
            id: monitor.name.into(),
            x: monitor.x,
            y: monitor.y,
            width: monitor.width,
            height: monitor.height,
        })
        .collect())
}

/// The windows to share, by id and title, as the window manager lists its
/// clients (`_NET_CLIENT_LIST`); none without one.
pub fn windows(display: Option<&str>) -> Result<Vec<(u64, String)>> {
    let (connection, root) = connect(display)?;
    let atom = |name: &str| -> Result<u32> {
        Ok(connection
            .intern_atom(false, name.as_bytes())?
            .reply()?
            .atom)
    };
    let (clients, title, utf8) = (
        atom("_NET_CLIENT_LIST")?,
        atom("_NET_WM_NAME")?,
        atom("UTF8_STRING")?,
    );
    let listed = connection
        .get_property(false, root, clients, AtomEnum::WINDOW, 0, u32::MAX / 4)?
        .reply()?;
    let property = |window, name: u32, kind: u32| -> Option<Vec<u8>> {
        let reply = connection
            .get_property(false, window, name, kind, 0, 1024)
            .ok()?
            .reply()
            .ok()?;
        (!reply.value.is_empty()).then_some(reply.value)
    };
    Ok(listed
        .value32()
        .into_iter()
        .flatten()
        .map(|window| {
            let named = property(window, title, utf8)
                .map(|named| String::from_utf8_lossy(&named).into_owned())
                // WM_NAME's STRING is Latin-1.
                .or_else(|| {
                    property(window, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into())
                        .map(|named| named.into_iter().map(char::from).collect())
                })
                .unwrap_or_default();
            (window.into(), named)
        })
        .collect())
}

#[cfg(any(test, feature = "fixtures"))]
pub mod test_server;
#[cfg(test)]
mod tests;
