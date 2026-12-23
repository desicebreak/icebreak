//! Where a phone's call is heard: the earpiece, the speaker, Bluetooth or a
//! wired headset, as the system lists them
//! ([`icebreak_protocol::desktop::calls::Calls`]).

use icebreak_protocol::desktop::calls::{Route, RouteKind, Routes};
use icebreak_text::i18n::tr;
use rune::{El, Icon, col};

use super::{close, popup_row};
use icebreak_rune_kit::{icons, window::Window};

/// The routes to choose from, where the system manages the call's audio and
/// there's more than one.
pub fn routes(w: &Window) -> Option<Routes> {
    let routes = w.around.desktop().calls()?.routes();
    (routes.all.len() > 1).then_some(routes)
}

/// The icon of where the call is heard now.
pub fn icon(routes: &Routes) -> &'static Icon {
    let current = routes
        .all
        .iter()
        .find(|route| Some(route.id) == routes.current);
    match current.map(|route| route.kind) {
        Some(RouteKind::Earpiece) => &icons::PHONE,
        Some(RouteKind::Bluetooth) => &icons::BLUETOOTH,
        Some(RouteKind::Headset) => &icons::HEADPHONES,
        Some(RouteKind::Speaker) | None => &icons::SPEAKER,
    }
}

/// A route by its kind, and a Bluetooth device or headset by its name too.
fn name(route: &Route) -> (&'static str, Option<String>) {
    let kind = match route.kind {
        RouteKind::Earpiece => tr("Earpiece"),
        RouteKind::Speaker => tr("Speaker"),
        RouteKind::Bluetooth => tr("Bluetooth"),
        RouteKind::Headset => tr("Headset"),
    };
    let named = matches!(route.kind, RouteKind::Bluetooth | RouteKind::Headset);
    (
        kind,
        (named && !route.name.is_empty()).then(|| route.name.clone()),
    )
}

pub fn menu(w: &Window) -> Option<El> {
    let routes = routes(w)?;
    let mut rows = col().w_full().padding(6.0);
    for route in &routes.all {
        let (label, device) = name(route);
        let id = route.id;
        rows = rows.child(popup_row(
            w,
            format!("call/route/{id}"),
            label,
            device,
            Some(routes.current == Some(id)),
            Some(move |w: &mut Window| {
                if let Some(calls) = w.around.desktop().calls() {
                    calls.choose_route(id);
                }
                close(w);
            }),
        ));
    }
    Some(rows)
}
