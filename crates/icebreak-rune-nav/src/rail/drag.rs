//! A server or folder dragged to another place on the rail: Rune's payload
//! drag (`drag_payload`) from the tile, and over each tile that may be
//! dropped on a band that says where the drop would land, as Discord's
//! client does: on a tile's edge, before or after it; in its
//! middle, into a folder it makes or joins (`Action::FileServer`).

use std::rc::Rc;

use icebreak_app_state::Action;
use icebreak_rune_people::menu::place::WindowMenuPlace;
use rune::{DragPayload, El, PayloadHover, PointerEvent, Tx, el};

use super::ICON;
use icebreak_rune_kit::{
    rail::{Item, Kind},
    window::Window,
};

/// How far in from a tile's edge a drop is before or after it.
const EDGE: f32 = 10.0;

/// What is being dragged: a server's or a folder's id.
#[derive(Clone)]
pub struct Dragged(pub String);

enum DropKind {
    Folder { open: bool },
    Server,
    Nested { parent: String, last: bool },
}

struct DropTarget {
    id: Rc<str>,
    kind: DropKind,
}

impl DropTarget {
    fn from_item(item: &Item, id: Rc<str>) -> Self {
        let kind = match &item.kind {
            Kind::Folder { open, .. } => DropKind::Folder { open: *open },
            Kind::Nested { parent, last, .. } => DropKind::Nested {
                parent: parent.clone(),
                last: *last,
            },
            _ => DropKind::Server,
        };
        Self { id, kind }
    }
}

/// Where a drop at `y` of a tile `height` high on `target` would land, as the
/// tile to file it by and before, after or into: none when it can't.
fn destination(
    target: &DropTarget,
    dragged: &str,
    y: f32,
    height: f32,
) -> Option<(String, Option<bool>)> {
    if target.id.as_ref() == dragged {
        return None;
    }
    let moving_folder = icebreak_rune_kit::discord::parse_folder(dragged).is_some();
    let top = y < height / 2.0;
    if moving_folder {
        // A folder moves among the rail's top level: before or after a
        // folder or a server, or at the end of an open folder's servers.
        return match &target.kind {
            DropKind::Folder { open } => Some((target.id.to_string(), Some(*open || top))),
            DropKind::Server => Some((target.id.to_string(), Some(top))),
            DropKind::Nested { parent, last: true } if y >= height - EDGE => {
                Some((parent.clone(), Some(false)))
            }
            _ => None,
        };
    }
    match &target.kind {
        DropKind::Folder { open } => {
            if y < EDGE {
                Some((target.id.to_string(), Some(true)))
            } else if y >= height - EDGE && !open {
                Some((target.id.to_string(), Some(false)))
            } else {
                Some((target.id.to_string(), None))
            }
        }
        // As Discord's, a server joins a folder only from the rail's top
        // level: one inside a folder takes a drop above or below.
        DropKind::Nested { .. } => Some((target.id.to_string(), Some(top))),
        DropKind::Server => {
            let place = if y < EDGE {
                Some(true)
            } else if y >= height - EDGE {
                Some(false)
            } else {
                None
            };
            Some((target.id.to_string(), place))
        }
    }
}

/// Makes `tile` draggable and a place to drop, when its server or folder
/// may be filed, and draws where the drop in progress would land.
pub fn arm(w: &Window, tile: El, item: &Item, id: Rc<str>) -> El {
    if !item.draggable() {
        return tile;
    }
    let look = &w.look;
    let mut tile = tile
        .drag_payload(Dragged(id.to_string()))
        .on_payload_drag_start(|w: &mut Window, _: &DragPayload, tx: &mut Tx| {
            w.areas.rail.lifted = tx.active_app_drag().and_then(|drag| drag.pointer());
        });
    if let Some((over, place)) = &w.areas.rail.over
        && over.as_str() == id.as_ref()
    {
        tile = match place {
            Some(before) => tile.child(
                el().absolute(-6.0, if *before { -6.0 } else { ICON + 3.0 })
                    .size(ICON + 12.0, 3.0)
                    .radius(1.5)
                    .fill(look.accent),
            ),
            None => tile.border(3.0, look.accent),
        };
    }
    let drop_key = format!("rail/drop/{id}");
    let target = Rc::new(DropTarget::from_item(item, id));
    let dropped = Rc::clone(&target);
    tile.child(
        el().key(drop_key)
            .absolute(0.0, 0.0)
            .size(ICON, ICON)
            .accepts_payload(|_: &Window, payload: &DragPayload| payload.is::<Dragged>())
            .on_payload_hover(move |w: &mut Window, hover: &PayloadHover, _tx: &mut Tx| {
                let Some(Dragged(id)) = hover.downcast_ref::<Dragged>() else {
                    return;
                };
                let now = match hover.point() {
                    Some(at) if hover.over() => destination(&target, id, at.y, at.h),
                    _ => None,
                };
                if w.areas.rail.over != now {
                    w.areas.rail.over = now;
                }
            })
            .on_payload_drop(
                move |w: &mut Window, payload: &DragPayload, at: PointerEvent, _tx: &mut Tx| {
                    w.areas.rail.over = None;
                    let Some(Dragged(id)) = payload.downcast_ref::<Dragged>() else {
                        return;
                    };
                    let at_window = [at.window_x, at.window_y];
                    if id.as_str() == dropped.id.as_ref()
                        && w.held_in_place(w.areas.rail.lifted, at_window)
                    {
                        w.open_place_menu(id, (at.window_x, at.window_y), false);
                        return;
                    }
                    if let Some((target, before)) = destination(&dropped, id, at.y, at.h) {
                        w.dispatch(Action::FileServer {
                            server: id.clone(),
                            target,
                            before,
                        });
                    }
                },
            ),
    )
}
