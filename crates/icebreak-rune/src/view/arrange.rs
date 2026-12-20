//! Dragging a Discord server's channels and categories in the sidebar to
//! move them (docs/client/navigation.md): each category and each channel
//! listed after the pinned ones has a place, as Discord's client lists them
//! to drop on. A row pressed and moved is dragged where the core lets this
//! account drag it (`Application::draggable`) with Rune's payload drag,
//! which draws it faintly under the pointer, scrolls the list near its ends
//! and cancels on Escape; the rows it can't land among dim, a line marks
//! where it would land, and let go over a place it may drop on, it moves
//! there (`Application::landing`, `Action::MoveChannel`), which may first ask
//! whether a channel takes its new category's permissions
//! (`server_dialogs`, the core's `MoveSync`).

use icebreak_core::application::Action;
use icebreak_core::application::prelude::*;
use rune::{DragPayload, El, PayloadDragOutcome, PayloadHover, PointerEvent, Tx, el};

use super::channels::ROW;
use crate::window::Window;

/// How faint the rows are that the dragged one can't land among.
const DIM: f32 = 0.3;
/// The line where it would land: its height.
const LINE: f32 = 3.0;

/// What is dragged: a place of the sidebar's list.
#[derive(Clone)]
struct Placed(usize);

/// A drag going on.
pub struct Arranging {
    dragged: usize,
    /// Which places the dragged one may drop on, by place.
    droppable: Vec<bool>,
    /// The place the pointer is over.
    over: Option<usize>,
}

/// `item`, the sidebar's row `index`, as a place to drag and to drop on, when
/// it is one; as it is, otherwise.
pub fn arm(w: &Window, item: El, index: usize) -> El {
    let Some(place) = w.lists.places.of_row.get(index).copied().flatten() else {
        return item;
    };
    match &w.areas.server_admin.arranging {
        None => start(w, item, place),
        Some(drag) => over(w, item, drag, place),
    }
}

/// The row as something to pick up, when this account may move it.
fn start(w: &Window, item: El, place: usize) -> El {
    let ids = &w.lists.places.ids;
    if !w.client.app.draggable(&ids[place]) {
        return item;
    }
    item.drag_payload(Placed(place))
        .on_payload_drag_start(|w: &mut Window, payload: &DragPayload, _: &mut Tx| {
            let Some(Placed(dragged)) = payload.downcast_ref::<Placed>() else {
                return;
            };
            let droppable = w.client.app.droppable(&w.lists.places.ids, *dragged);
            w.areas.server_admin.arranging = Some(Arranging {
                dragged: *dragged,
                droppable,
                over: Some(*dragged),
            });
            // A busy voice channel's card would cover the list.
            w.areas.calls.roster = None;
        })
        .on_payload_drag_end(|w: &mut Window, _: PayloadDragOutcome, _: &mut Tx| {
            w.areas.server_admin.arranging = None;
        })
}

/// The row while a drag is on: dim when the dragged can't land among it,
/// a place to drop, and the line where the drop would land.
fn over(w: &Window, item: El, drag: &Arranging, place: usize) -> El {
    let may = drag.droppable.get(place).copied().unwrap_or(false);
    if !may && place != drag.dragged {
        return item.layer_opacity(DIM);
    }
    let mut item = item;
    if may && drag.over == Some(place) && place != drag.dragged {
        // Dragged up, it lands above the row; dragged down, below it.
        let y = if place < drag.dragged {
            0.0
        } else {
            ROW - LINE
        };
        item = item.child(
            el().absolute(0.0, y)
                .size(w.sidebar_width(super::channels::WIDTH) - 16.0, LINE)
                .radius(LINE / 2.0)
                .fill(w.look.accent),
        );
    }
    if !may || place == drag.dragged {
        return item;
    }
    item.child(
        el().key(format!("sidebar/drop/{place}"))
            .absolute(0.0, 0.0)
            .size(w.sidebar_width(super::channels::WIDTH) - 16.0, ROW)
            .accepts_payload(|_: &Window, payload: &DragPayload| payload.is::<Placed>())
            .on_payload_hover(move |w: &mut Window, hover: &PayloadHover, _: &mut Tx| {
                let Some(drag) = w.areas.server_admin.arranging.as_mut() else {
                    return;
                };
                if hover.over() {
                    drag.over = Some(place);
                } else if drag.over == Some(place) {
                    drag.over = None;
                }
            })
            .on_payload_drop(
                move |w: &mut Window, payload: &DragPayload, _: PointerEvent, _: &mut Tx| {
                    let Some(Placed(dragged)) = payload.downcast_ref::<Placed>() else {
                        return;
                    };
                    w.drop_channel(*dragged, place);
                },
            ),
    )
}

impl Window {
    /// Drops the place `dragged` on the place `onto`, if it may land there.
    pub(crate) fn drop_channel(&mut self, dragged: usize, onto: usize) {
        let ids = &self.lists.places.ids;
        let (Some(room), true) = (ids.get(dragged), onto != dragged) else {
            return;
        };
        if let Some(landing) = self.client.app.landing(ids, dragged, onto) {
            let room = room.clone();
            self.dispatch(Action::MoveChannel { room, landing });
        }
    }
}
