//! The bar across the window's top: Icebreak's own frame, where the window
//! opened without the desktop's (`titlebar::own`), or Discord's bar under the
//! desktop's. Discord's parts are Back and Forward, the place and the Inbox.
//! Rune draws the window's buttons over the band's ends, which the bar
//! leaves room for (`Cx::chrome_insets`). Without Discord's parts an own
//! frame is a slim band for moving the window.

use icebreak_app_state::{Action, DmScreen, Navigation};
use icebreak_text::i18n::tr;
use rune::{Cx, El, Tx, col, el, row, text};

use crate::window::Window;
use icebreak_rune_calls::call::stage;
use icebreak_rune_kit::{icons, look::type_, titlebar, widgets::server_icon};
use icebreak_rune_timeline::header;

/// What the bar is this frame.
pub(super) struct Bar {
    height: f32,
    /// Discord's parts are in it.
    parts: bool,
}

/// Decides the bar before the page is made, which the header reads:
/// something full screen covers the window and the bar.
pub(super) fn plan(w: &Window, cx: &mut Cx<Window>) -> Bar {
    let own = w.areas.titlebar.own;
    let discord = titlebar::discord(&w.prefs);
    w.areas.calls.window_full.set(cx.is_full_screen());
    let covered = cx.is_full_screen() || w.playback.fullscreen || stage::full_shown(w);
    // A phone has the system's bar at the top and no window to move. A narrow
    // window's page has a bar of its own for what Discord's holds, so there it's
    // the band the window's buttons are drawn on, where the frame is Icebreak's.
    let discord = discord && !w.fingers();
    let height = if covered {
        0.0
    } else {
        titlebar::height(own, discord)
    };
    if own {
        cx.titlebar_height(titlebar::height(true, discord));
    }
    let parts = height > 0.0 && discord;
    w.areas.titlebar.parts.set(parts);
    w.areas.titlebar.height.set(height);
    Bar { height, parts }
}

/// `page` under the bar.
pub(super) fn wrap(w: &Window, cx: &Cx<Window>, bar: Bar, page: El) -> El {
    // With no bar, something still holds its place: `page` under another
    // parent or at another place would lose where its lists were scrolled.
    let top = if bar.height == 0.0 {
        el()
    } else {
        band(w, cx, &bar)
    };
    col()
        .key("title-bar/root")
        .w_full()
        .h_full()
        .child(top)
        .child(page.h_full().grow(1.0).min_h(0.0))
}

fn band(w: &Window, cx: &Cx<Window>, bar: &Bar) -> El {
    let look = &w.look;
    let insets = cx.chrome_insets();
    let mut band = row()
        .key("title-bar")
        .w_full()
        .h(bar.height)
        .fill(look.rail)
        .items_center();
    if w.areas.titlebar.own {
        band = band.window_drag();
    }
    if !bar.parts {
        return band;
    }
    let state = w.client.state();
    let workspace = state.preview || state.primary().signed_in.is_some();
    let settings = w.settings.open;
    let back = workspace && !settings && state.can_go_back();
    let forward = workspace && !settings && state.can_go_forward();
    // Centred on the window, whatever sits at either end.
    band.child(place(w, workspace).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)))
        .pl(insets.leading + 12.0)
        .pr(insets.trailing + 12.0)
        .gap(4.0)
        .child(arrow(
            w,
            "title-bar/back",
            &icebreak_rune_kit::icons::ARROW_LEFT,
            tr("Back"),
            back,
            |w, _| {
                w.dispatch(Action::NavigateBack);
            },
        ))
        .child(arrow(
            w,
            "title-bar/forward",
            &icebreak_rune_kit::icons::ARROW_RIGHT,
            tr("Forward"),
            forward,
            |w, _| w.dispatch(Action::NavigateForward),
        ))
        .child(el().grow(1.0))
        .children(workspace.then(|| header::inbox_tool(w).key("title-bar/inbox")))
}

/// The place's name, in the bar's middle.
fn place(w: &Window, workspace: bool) -> El {
    let state = w.client.state();
    // The page open in place of a conversation.
    let page =
        (workspace && state.navigation == Navigation::DirectMessages && state.selected.is_none())
            .then_some(state.dm_screen)
            .flatten();
    let server = if workspace && page.is_none() {
        match &state.navigation {
            Navigation::Server(id) => state.servers.iter().find(|server| server.id == *id),
            _ => None,
        }
    } else {
        None
    };
    let name = if !workspace {
        "Icebreak".to_owned()
    } else if let Some(page) = page {
        match page {
            DmScreen::Friends => tr("Friends"),
            DmScreen::Requests => tr("Message Requests"),
            DmScreen::Discover => tr("Discover"),
        }
        .to_owned()
    } else {
        match &state.navigation {
            Navigation::Server(_) => {
                server.map_or_else(|| tr("Server").to_owned(), |server| server.name.clone())
            }
            Navigation::Favorites => tr("Favorites").to_owned(),
            Navigation::DirectMessages => tr("Direct Messages").to_owned(),
        }
    };
    let ink = if w.around.focused {
        w.look.text
    } else {
        w.look.faint
    };
    let face = workspace.then(|| place_face(w, server.map(std::ops::Deref::deref), &name, page));
    row()
        .key("title-bar/place")
        .min_w(0.0)
        .center()
        .gap(8.0)
        .children(face)
        .child(
            text(name)
                .font(type_::HEADING)
                .color(ink)
                .shrink()
                .truncate(),
        )
}

/// The open server's icon, or its letter; the icon of the page that's open
/// in place of a conversation, and elsewhere a chat bubble.
fn place_face(
    w: &Window,
    server: Option<&icebreak_model::chat::ChatServer>,
    name: &str,
    page: Option<DmScreen>,
) -> El {
    match server {
        Some(server) => {
            server_icon(w, server.icon.as_deref(), name, 16.0).key("title-bar/server-icon")
        }
        None => {
            let face = match page {
                Some(DmScreen::Friends) => &icons::FRIENDS,
                Some(DmScreen::Requests) => &icons::MAIL,
                Some(DmScreen::Discover) => &icons::COMPASS,
                _ => &icons::MESSAGE_CIRCLE,
            };
            icons::draw(face, 16.0, w.look.secondary)
        }
    }
}

/// A button of the bar's left end: dimmed while it can't be pressed.
fn arrow(
    w: &Window,
    key: &'static str,
    face: &'static rune::Icon,
    label: &str,
    enabled: bool,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    let look = &w.look;
    let button = row()
        .key(key)
        .role("button")
        .label(label)
        .w(24.0)
        .h(24.0)
        .center()
        .radius(4.0)
        .child(icebreak_rune_kit::icons::draw(
            face,
            18.0,
            if enabled { look.secondary } else { look.faint },
        ));
    if !enabled {
        return button;
    }
    button
        .help(label)
        .focusable(true)
        .hover(look.hover)
        .on_press(move |w: &mut Window, tx: &mut Tx| press(w, tx))
}
