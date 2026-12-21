//! The bar across the window's top: Icebreak's own frame, where the window
//! opened without the desktop's (`titlebar::own`), or Discord's bar under the
//! desktop's. Discord's parts are Back and Forward, the place, the Inbox and
//! Help; Rune draws the window's buttons over the band's ends, which the bar
//! leaves room for (`Cx::chrome_insets`). Without Discord's parts an own
//! frame is a slim band for moving the window.

use icebreak_app_state::{Action, DmScreen, Navigation};
use icebreak_text::i18n::tr;
use rune::{Cx, El, Tx, col, row, text};

use crate::window::Window;
use icebreak_rune_calls::call::stage;
use icebreak_rune_kit::{look::type_, titlebar};
use icebreak_rune_timeline::header;

/// What the bar is this frame.
pub(super) struct Bar {
    height: f32,
    /// Discord's parts are in it.
    parts: bool,
}

/// Decides the bar before the page is made, which the header reads:
/// something full screen covers the window and the bar, and the compact
/// layout has its own.
pub(super) fn plan(w: &Window, cx: &mut Cx<Window>) -> Bar {
    let own = w.areas.titlebar.own;
    let discord = titlebar::discord(&w.prefs);
    let covered = cx.is_full_screen() || w.playback.fullscreen || stage::full_shown(w);
    let height = if covered || w.compact() {
        0.0
    } else {
        titlebar::height(own, discord)
    };
    if own {
        cx.titlebar_height(titlebar::height(true, discord));
    }
    let parts = height > 0.0 && discord;
    w.areas.titlebar.parts.set(parts);
    Bar { height, parts }
}

/// `page` under the bar.
pub(super) fn wrap(w: &Window, cx: &Cx<Window>, bar: Bar, page: El) -> El {
    if bar.height == 0.0 {
        return page;
    }
    col()
        .key("title-bar/root")
        .w_full()
        .h_full()
        .child(band(w, cx, &bar))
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
    band.pl(insets.leading + 12.0)
        .pr(insets.trailing + 4.0)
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
        .child(place(w, workspace))
        .children(workspace.then(|| {
            row()
                .gap(4.0)
                .items_center()
                .child(header::inbox_tool(w).key("title-bar/inbox"))
                .child(header::help_tool(w).key("title-bar/help"))
        }))
}

/// The place's name, in the bar's middle.
fn place(w: &Window, workspace: bool) -> El {
    let state = w.client.state();
    let friends = workspace
        && state.navigation == Navigation::DirectMessages
        && state.selected.is_none()
        && state.dm_screen == Some(DmScreen::Friends);
    let name = if !workspace {
        "Icebreak".to_owned()
    } else if friends {
        tr("Friends").to_owned()
    } else {
        match &state.navigation {
            Navigation::Server(id) => state
                .servers
                .iter()
                .find(|server| server.id == *id)
                .map_or_else(|| tr("Server").to_owned(), |server| server.name.clone()),
            Navigation::Favorites => tr("Favorites").to_owned(),
            Navigation::DirectMessages => tr("Direct Messages").to_owned(),
        }
    };
    row()
        .key("title-bar/place")
        .grow(1.0)
        .min_w(0.0)
        .center()
        .child(
            text(name)
                .font(type_::SMALL)
                .color(if w.around.focused {
                    w.look.secondary
                } else {
                    w.look.faint
                })
                .truncate(),
        )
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
