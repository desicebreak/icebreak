//! Keybinds on X11: XInput 2's raw key events from the root window, which
//! come whatever window has the focus and leave the key to it, and its raw
//! button events for Mouse 4 and 5 when a keybind uses one. A thread waits on
//! them.
//!
//! Every key is heard by its raw keycode, so a key Rune has no name for is
//! bound as well as any other.

use std::{
    any::Any,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Result, bail};
use icebreak_protocol::keybinds::{MOUSE_4, MOUSE_5};
use icebreak_text::i18n::tr;
use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        xinput::{self, ConnectionExt as _},
        xproto::{self, ConnectionExt as _},
    },
    rust_connection::RustConnection,
};

use super::{
    Sink,
    matcher::Matcher,
    watcher::{Report, everywhere, focused_only},
};

#[cfg(test)]
mod tests;

/// Hears keys on the X server, or says that it can't.
pub(super) fn start(matcher: Matcher, report: Report, sink: Sink) -> Option<Box<dyn Any>> {
    match Events::start(matcher, sink, report.clone()) {
        Ok(events) => {
            report(everywhere());
            Some(Box::new(events))
        }
        Err(error) => {
            tracing::info!(error = format!("{error:#}"), "no global keybinds on X11");
            report(focused_only(tr(
                "Icebreak couldn't watch keys in other apps",
            )));
            None
        }
    }
}

/// The scan code, as Rune gives it, of the key an X11 keycode is: X11's are
/// evdev's plus 8.
fn key_code(detail: u32) -> u32 {
    detail.saturating_sub(8)
}

/// The keybinds' code for a pointer button: 8 and 9 are the side buttons
/// (back and forward), after the wheel's 4 to 7.
fn button_code(detail: u32) -> Option<u32> {
    match detail {
        8 => Some(MOUSE_4),
        9 => Some(MOUSE_5),
        _ => None,
    }
}

/// The key or button that went down or up in `event`, by its code.
fn pressed(event: &Event) -> Option<(u32, bool)> {
    match event {
        Event::XinputRawKeyPress(event) => Some((key_code(event.detail), true)),
        Event::XinputRawKeyRelease(event) => Some((key_code(event.detail), false)),
        Event::XinputRawButtonPress(event) => button_code(event.detail).map(|code| (code, true)),
        Event::XinputRawButtonRelease(event) => button_code(event.detail).map(|code| (code, false)),
        _ => None,
    }
}

/// The thread that hears the X server's raw events; stops when dropped.
struct Events {
    connection: Arc<RustConnection>,
    window: xproto::Window,
    stop: Arc<AtomicBool>,
}

impl Events {
    fn start(mut matcher: Matcher, sink: Sink, report: Report) -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let version = connection.xinput_xi_query_version(2, 2)?.reply()?;
        if version.major_version < 2 {
            bail!("the X server has no XInput 2");
        }
        // A window of its own to wake the thread with when stopping.
        let window = connection.generate_id()?;
        connection.create_window(
            0,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            xproto::WindowClass::INPUT_ONLY,
            0,
            &xproto::CreateWindowAux::new(),
        )?;
        let mut mask = xinput::XIEventMask::from(0u32);
        if matcher.uses_keys() {
            mask |= xinput::XIEventMask::RAW_KEY_PRESS | xinput::XIEventMask::RAW_KEY_RELEASE;
        }
        if matcher.uses_buttons() {
            mask |= xinput::XIEventMask::RAW_BUTTON_PRESS | xinput::XIEventMask::RAW_BUTTON_RELEASE;
        }
        connection.xinput_xi_select_events(
            root,
            &[xinput::EventMask {
                deviceid: xinput::Device::ALL_MASTER.into(),
                mask: vec![mask],
            }],
        )?;
        connection.flush()?;
        let connection = Arc::new(connection);
        let stop = Arc::new(AtomicBool::new(false));
        let (waiting, stopped) = (connection.clone(), stop.clone());
        std::thread::Builder::new()
            .name("icebreak-keybinds".into())
            .spawn(move || {
                let out = &mut |action, down| sink.act(action, down);
                while !stopped.load(Ordering::Relaxed) {
                    match waiting.wait_for_event() {
                        Ok(event) => {
                            if let Some((code, down)) = pressed(&event) {
                                matcher.key(code, down, out);
                            }
                        }
                        Err(error) => {
                            tracing::warn!(%error, "lost the X server's keys");
                            report(focused_only(tr("Icebreak lost the X server's keys")));
                            break;
                        }
                    }
                }
                matcher.release_all(out);
            })?;
        Ok(Self {
            connection,
            window,
            stop,
        })
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let wake =
            xproto::ClientMessageEvent::new(32, self.window, xproto::AtomEnum::NONE, [0u32; 5]);
        let _ = self
            .connection
            .send_event(false, self.window, xproto::EventMask::NO_EVENT, wake);
        let _ = self.connection.flush();
    }
}
