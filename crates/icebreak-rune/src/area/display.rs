//! The display: the UI zoom (`zoom.rs`), where the window is kept
//! (`placement.rs`) and the theme flags of this run (`theme_run.rs`).
//!
//! The view is wrapped (`view`) so the zoom is set on every run of it, as
//! Rune asks, and the wheel with Ctrl held reaches it; Rune hears the
//! window's place through `App::on_placement`, which the window keeps a
//! moment after it stops changing.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use icebreak_core::zoom::Step;
use rune::{Align, Cx, El, KeyEvent, Tx, WakeKey, WheelEvent, WindowPlacement, col, row, text};

use super::Layer;
use crate::{
    look::type_,
    placement::Placement,
    theme_run::{self, Run},
    window::Window,
    zoom::{self, Zoom},
};

/// `layout.toml`'s keys, as the iced window kept them.
const ZOOM: &str = "zoom";
const PLACEMENT: &str = "placement";

/// How long after the window's last move or resize its place is kept.
const KEEP_AFTER: Duration = Duration::from_millis(1500);

const NOTE: WakeKey = WakeKey::new(0x7a6f_6f6d);
const KEEP: WakeKey = WakeKey::new(0x706c_6163);
const DEV: WakeKey = WakeKey::new(0x7468_656d);

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    pub zoom: Zoom,
    pub theme: Run,
    /// The place waiting to be kept, and when.
    keeping: Option<(Instant, Placement)>,
    /// Rune told the window's place: where it doesn't (Wayland), the size
    /// the view was laid out in is what's kept.
    placed: bool,
    seen: Seen,
}

/// What the view saw of the window as it was laid out.
#[derive(Default)]
struct Seen {
    /// Physical pixels to each point, the zoom left out.
    scale: Cell<f64>,
    maximized: Cell<bool>,
}

impl Window {
    /// The window with this run's theme flags, and the zoom kept in
    /// `layout.toml`: before the first frame.
    pub fn with_display(mut self, mut theme: Run) -> Self {
        let size = self.look.size;
        if theme.default_theme {
            if let Some(chosen) = self.prefs.theme.take() {
                self.prefs.put("previous_theme", &chosen);
            }
            self.look = crate::look::Look::from_id(None).1;
        }
        if let Some(theme) = theme.start() {
            self.look = crate::look::Look::of(&theme);
        }
        self.look.size = size;
        self.areas.display.theme = theme;
        self.areas.display.zoom = Zoom::new(self.prefs.get(ZOOM));
        self
    }
}

/// The view at the zoom, with the wheel and Ctrl zooming over all of it.
pub(crate) fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    let ui = &w.areas.display;
    let before = ui.zoom.level();
    cx.zoom(before);
    // At the level just set, the size is in the points the view lays out in.
    let level = ui.zoom.settle(cx.window_size());
    if level != before {
        cx.zoom(level);
    }
    ui.seen
        .scale
        .set(f64::from(cx.env().scale / level.max(f32::EPSILON)));
    ui.seen.maximized.set(cx.is_maximized());
    crate::view::view(w, cx).on_wheel(|w: &mut Window, event: WheelEvent, tx: &mut Tx| {
        let step = w
            .areas
            .display
            .zoom
            .wheel(event.dy, event.precise, event.mods);
        match step {
            Some(step) => {
                w.zoom_by(step, tx);
                true
            }
            None => false,
        }
    })
}

impl Window {
    /// Steps the zoom a level, and keeps it.
    fn zoom_by(&mut self, step: Step, tx: &mut Tx) {
        let ui = &mut self.areas.display;
        let changed = ui.zoom.step(step);
        tx.wake_after_key(NOTE, zoom::NOTE);
        if let Some(level) = changed {
            self.prefs.put(ZOOM, &level);
        }
    }

    /// The keys of this area: Ctrl with + or - or 0 zooms, and Ctrl+Shift+T
    /// turns the theme off, the way back from one that makes the window hard
    /// to use. True when one was taken.
    pub(crate) fn display_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if let Some(step) = zoom::key_step(event) {
            self.zoom_by(step, tx);
            return true;
        }
        if event.is_command('t') && event.mods.primary() && event.mods.shift && !event.mods.alt {
            self.areas.display.theme.turn_off();
            crate::view::settings::turn_off_theme(self);
            return true;
        }
        false
    }

    /// Hears where the window is (`App::on_placement`): kept a moment after
    /// it stops moving, not at every step of a drag.
    pub(crate) fn placed(&mut self, seen: WindowPlacement, tx: &mut Tx) -> bool {
        let ui = &mut self.areas.display;
        ui.placed = true;
        let before = ui
            .keeping
            .map(|(_, placement)| placement)
            .or_else(|| self.prefs.get(PLACEMENT));
        match Placement::keep(&seen, before) {
            Some(now) if Some(now) != before => {
                self.areas.display.keeping = Some((Instant::now() + KEEP_AFTER, now));
                tx.wake_after_key(KEEP, KEEP_AFTER);
            }
            _ => {}
        }
        false
    }

    /// Keeps the place that was waiting to be kept, as the window closes.
    pub(crate) fn keep_placement(&mut self) {
        if let Some((_, placement)) = self.areas.display.keeping.take() {
            self.prefs.put(PLACEMENT, &placement);
        }
    }
}

/// The place the window opens at, if one was kept.
pub fn kept(prefs: &crate::prefs::Prefs) -> Option<Placement> {
    prefs.get(PLACEMENT)
}

/// True when this area closed something at `layer`: the area has nothing to
/// close.
pub(super) fn escape(_w: &mut Window, _layer: Layer) -> bool {
    false
}

/// True when this area changed what the view shows: the zoom's note going,
/// a place now kept, and a theme folder saved.
pub(super) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let now = Instant::now();
    let mut changed = w.areas.display.zoom.expire();
    if let Some((due, placement)) = w.areas.display.keeping
        && now >= due
    {
        w.areas.display.keeping = None;
        w.prefs.put(PLACEMENT, &placement);
    }
    keep_size(w, tx);
    if w.areas.display.theme.watching() {
        if let Some(theme) = w.areas.display.theme.saved(now) {
            let size = w.look.size;
            w.look = crate::look::Look::of(&theme);
            w.look.size = size;
            changed = true;
        }
        tx.wake_after_key(DEV, theme_run::EVERY);
    }
    changed
}

/// Where Rune doesn't tell the window's place, the size is what's kept.
fn keep_size(w: &mut Window, tx: &mut Tx) {
    let ui = &w.areas.display;
    if ui.placed {
        return;
    }
    let Some(size) = ui.zoom.room() else {
        return;
    };
    let before = ui
        .keeping
        .map(|(_, placement)| placement)
        .or_else(|| w.prefs.get(PLACEMENT));
    let Some(now) = Placement::sized(size, ui.seen.scale.get(), ui.seen.maximized.get(), before)
    else {
        return;
    };
    // The place the compositor keeps isn't ours to say.
    let now = Placement {
        position: before.and_then(|before| before.position),
        ..now
    };
    if Some(now) != before {
        w.areas.display.keeping = Some((Instant::now() + KEEP_AFTER, now));
        tx.wake_after_key(KEEP, KEEP_AFTER);
    }
}

/// The level shown for a moment after the zoom changes.
pub(super) fn overlays(w: &Window, out: &mut Vec<El>) {
    let Some(level) = w.areas.display.zoom.note() else {
        return;
    };
    let look = &w.look;
    out.push(
        row()
            .key("zoom-note")
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .justify_center()
            .align_y(Align::Start)
            .padding(24.0)
            .child(
                col()
                    .px(14.0)
                    .h(36.0)
                    .center()
                    .radius(18.0)
                    .fill(look.raised)
                    .border(1.0, look.line)
                    .child(
                        text(format!("{:.0}%", level * 100.0))
                            .font(type_::TITLE)
                            .color(look.text),
                    ),
            ),
    );
}
