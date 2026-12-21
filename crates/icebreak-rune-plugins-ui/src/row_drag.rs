//! Dragging a channel's, a thread's or a DM's row out of the sidebar onto
//! the conversation's right half, for the plugin whose manifest takes row
//! drags (`row_drags: ["beside"]`), as the owner's split view drags a row
//! into split view. A row Rune drags (its payload drag) lights the right
//! half as a drop zone; let go there, the plugin hears
//! `row_drop { room, zone: "beside" }`, the person's gesture, and answers it
//! (`ui.open_beside`); let go anywhere else, or Escape, and nothing happens.
//! The window draws all of it itself: the plugin never sees the pointer.

use icebreak_plugins_ui::Input;
use icebreak_text::i18n::tr;
use rune::{DragPayload, El, PayloadHover, PointerEvent, Tx, col, el, row, text};

use super::{kit_icons::kit_icon, tabs::send_input};
use icebreak_rune_kit::{look::type_, window::Window};

/// The one drop zone there is: beside the conversation.
const BESIDE: &str = "beside";

/// What is being dragged: a room's id.
#[derive(Clone)]
struct Dragged(String);

pub trait WindowPluginsRowDrag {
    /// The enabled plugin that takes rows dragged beside the conversation,
    /// and isn't turned off here.
    fn row_drag_taker(&self) -> Option<String>;
    /// Whether a room's row may be dragged beside: a Discord channel, thread
    /// or DM that can show beside the open room, or the open room itself
    /// (which the plugin moves beside); not the one that shows beside
    /// already.
    fn row_draggable(&self, room: &str) -> bool;
    fn row_can_show_beside(&self, room: &str) -> bool;
    /// `item`, a room's row of the sidebar, made draggable onto the
    /// conversation's right half when a plugin takes rows there.
    fn plugin_row_drag(&self, item: El, room: &str) -> El;
    /// The drop zone over the conversation's right half, while a row is
    /// dragged: lit while the pointer is on it. A layer the size of the
    /// conversation, which lets everything through but the zone.
    fn plugin_row_zone(&self) -> Option<El>;
    /// A room let go on the drop zone: the plugin that takes row drags
    /// hears it, its gesture.
    fn plugin_row_dropped(&mut self, room: String);
}

impl WindowPluginsRowDrag for Window {
    fn row_drag_taker(&self) -> Option<String> {
        #[cfg(any(test, feature = "testing"))]
        if let Some(taker) = &self.plugins_ui.rows.taker {
            return Some(taker.clone());
        }
        let state = self.client.state();
        let taker = state.plugins.as_ref()?.row_drag_taker(BESIDE)?;
        if state
            .plugin_slots
            .as_deref()
            .is_some_and(|slots| slots.is_off_here(taker.as_str()))
        {
            return None;
        }
        Some(taker.to_string())
    }

    fn row_draggable(&self, room: &str) -> bool {
        let state = self.client.state();
        let beside = state
            .aside
            .as_ref()
            .is_some_and(|aside| aside.split && aside.room == room);
        !beside && (self.row_can_show_beside(room) || state.selected.as_deref() == Some(room))
    }

    fn row_can_show_beside(&self, room: &str) -> bool {
        #[cfg(any(test, feature = "testing"))]
        if self.plugins_ui.rows.taker.is_some() {
            return self.client.state().selected.as_deref() != Some(room);
        }
        self.client.state().can_show_beside(room)
    }

    fn plugin_row_drag(&self, item: El, room: &str) -> El {
        if self.compact() || self.row_drag_taker().is_none() || !self.row_draggable(room) {
            return item;
        }
        item.drag_payload(Dragged(room.to_owned()))
            .on_payload_drag_start(|w: &mut Window, payload: &DragPayload, _: &mut Tx| {
                w.plugins_ui.rows.dragging = payload.downcast_ref::<Dragged>().map(|d| d.0.clone());
            })
            .on_payload_drag_end(|w: &mut Window, _, _: &mut Tx| {
                w.plugins_ui.rows.dragging = None;
                w.plugins_ui.rows.over = false;
            })
    }

    fn plugin_row_zone(&self) -> Option<El> {
        let rows = &self.plugins_ui.rows;
        rows.dragging.as_ref()?;
        let look = &self.look;
        let lit = rows.over;
        let accent = look.accent;
        let label = row().gap(8.0).items_center();
        let label = match kit_icon("arrows-left-right") {
            Some(icon) => label.child(rune::icon(icon, 28.0).color(look.text)),
            None => label,
        };
        let zone = col()
            .key("plugin-row-zone")
            .grow(1.0)
            .h_full()
            .center()
            .gap(8.0)
            .radius(8.0)
            .border(2.0, accent)
            .fill(accent.alpha(if lit { 0.28 } else { 0.1 }))
            .child(label)
            .child(
                text(tr("Open in split view"))
                    .font(type_::TITLE)
                    .color(look.text),
            )
            .accepts_payload(|_: &Window, payload: &DragPayload| payload.is::<Dragged>())
            .on_payload_hover(|w: &mut Window, hover: &PayloadHover, _: &mut Tx| {
                let over = hover.over() && hover.downcast_ref::<Dragged>().is_some();
                if w.plugins_ui.rows.over != over {
                    w.plugins_ui.rows.over = over;
                }
            })
            .on_payload_drop(
                |w: &mut Window, payload: &DragPayload, _: PointerEvent, _: &mut Tx| {
                    w.plugins_ui.rows.over = false;
                    let Some(Dragged(room)) = payload.downcast_ref::<Dragged>() else {
                        return;
                    };
                    w.plugin_row_dropped(room.clone());
                },
            );
        Some(
            row()
                .key("plugin-row-layer")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .child(el().grow(1.0))
                .child(zone),
        )
    }

    fn plugin_row_dropped(&mut self, room: String) {
        if let Some(plugin) = self.row_drag_taker() {
            send_input(
                self,
                Input::RowDrop {
                    plugin,
                    room,
                    zone: BESIDE.to_owned(),
                },
            );
        }
    }
}
