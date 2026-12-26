//! The display: the UI zoom (`zoom.rs`), where the window is kept
//! (`placement.rs`) and the theme flags of this run (`theme_run.rs`).
//!
//! The view is wrapped (`view`) so the zoom is set on every run of it, as
//! Rune asks, and the wheel with Ctrl held reaches it; Rune hears the
//! window's place through `App::on_placement`, which the window keeps a
//! moment after it stops changing.

use std::time::{Duration, Instant};

use icebreak_core::zoom::Step;
use rune::{Align, Cx, El, KeyEvent, Tx, WakeKey, WheelEvent, WindowPlacement, col, row, text};

use crate::{
    theme_run::{self, Run},
    window::Window,
};
use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::{
    look::type_,
    placement::Placement,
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

pub(crate) trait WindowAreaDisplay {
    /// The window with this run's theme flags, and the zoom kept in
    /// `layout.toml`: before the first frame.
    fn with_display(self, theme: Run) -> Self;
}

impl WindowAreaDisplay for Window {
    fn with_display(mut self, mut theme: Run) -> Self {
        let size = self.look.size;
        if theme.default_theme {
            if let Some(chosen) = self.prefs.theme.take() {
                self.prefs.put("previous_theme", &chosen);
            }
            self.look = icebreak_rune_kit::look::Look::from_id(None).1;
        }
        if let Some(theme) = theme.start() {
            self.look = icebreak_rune_kit::look::Look::of(&theme);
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
    // The size is in the points of the zoom applied to this run, the one the
    // last run asked for; a new one is applied after it, and the view runs
    // again.
    let applied = ui.seen.zoom.get().unwrap_or(1.0);
    let (width, height) = cx.window_size();
    let level = ui
        .zoom
        .settle((width * applied / before, height * applied / before));
    // A phone's or tablet's text size, on top of the level: Android says it
    // again while the window runs, and the view runs again.
    let text = if w.touch() {
        zoom::text_factor(cx.system_text_scale(), width * applied / level)
    } else {
        1.0
    };
    let drawn = level * text;
    if drawn != before {
        cx.zoom(drawn);
    }
    ui.seen
        .scale
        .set(f64::from(cx.env().scale / applied.max(f32::EPSILON)));
    ui.seen.zoom.set(Some(drawn));
    icebreak_model::density::set(ui.seen.scale.get() * f64::from(drawn));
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

pub(crate) trait WindowAreaDisplay2 {
    /// Steps the zoom a level, and keeps it.
    fn zoom_by(&mut self, step: Step, tx: &mut Tx);
    /// The keys of this area: Ctrl with + or - or 0 zooms, and Ctrl+Shift+T
    /// turns the theme off, the way back from one that makes the window hard
    /// to use. True when one was taken.
    fn display_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool;
    /// Hears where the window is (`App::on_placement`): kept a moment after
    /// it stops moving, not at every step of a drag.
    fn placed(&mut self, seen: WindowPlacement, tx: &mut Tx) -> bool;
    /// Keeps the place that was waiting to be kept, as the window closes.
    fn keep_placement(&mut self);
}

impl WindowAreaDisplay2 for Window {
    fn zoom_by(&mut self, step: Step, tx: &mut Tx) {
        let ui = &mut self.areas.display;
        let changed = ui.zoom.step(step);
        tx.wake_after_key(NOTE, zoom::NOTE);
        if let Some(level) = changed {
            self.prefs.put(ZOOM, &level);
        }
    }

    fn display_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if let Some(step) = zoom::key_step(event) {
            self.zoom_by(step, tx);
            return true;
        }
        if event.is_command('t') && event.mods.primary() && event.mods.shift && !event.mods.alt {
            self.areas.display.theme.turn_off();
            icebreak_rune_settings::settings::turn_off_theme(self);
            return true;
        }
        false
    }

    fn placed(&mut self, seen: WindowPlacement, tx: &mut Tx) -> bool {
        self.areas.display.placed = true;
        let before = self
            .areas
            .display
            .keeping
            .map(|(_, placement)| placement)
            .or_else(|| cached_placement(self));
        match Placement::keep(&seen, before) {
            Some(now) if Some(now) != before => {
                self.areas.display.keeping = Some((Instant::now() + KEEP_AFTER, now));
                tx.wake_after_key(KEEP, KEEP_AFTER);
            }
            _ => {}
        }
        false
    }

    fn keep_placement(&mut self) {
        if let Some((_, placement)) = self.areas.display.keeping.take() {
            save_placement(self, placement);
        }
    }
}

fn cached_placement(w: &mut Window) -> Option<Placement> {
    let rev = w.prefs.revision();
    if w.areas.display.last_placement_rev != Some(rev) {
        w.areas.display.last_placement = w.prefs.get(PLACEMENT);
        w.areas.display.last_placement_rev = Some(rev);
    }
    w.areas.display.last_placement
}

fn save_placement(w: &mut Window, placement: Placement) {
    w.prefs.put(PLACEMENT, &placement);
    w.areas.display.last_placement = Some(placement);
    w.areas.display.last_placement_rev = Some(w.prefs.revision());
}

/// The place the window opens at, if one was kept.
pub fn kept(prefs: &icebreak_rune_kit::prefs::Prefs) -> Option<Placement> {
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
        save_placement(w, placement);
    }
    keep_size(w, tx);
    if w.areas.display.theme.watching() {
        if let Some(theme) = w.areas.display.theme.saved(now) {
            let size = w.look.size;
            w.look = icebreak_rune_kit::look::Look::of(&theme);
            w.look.size = size;
            changed = true;
        }
        tx.wake_after_key(DEV, theme_run::EVERY);
    }
    changed
}

/// Where Rune doesn't tell the window's place, the size is what's kept.
fn keep_size(w: &mut Window, tx: &mut Tx) {
    if w.areas.display.placed {
        return;
    }
    let Some(size) = w.areas.display.zoom.room() else {
        return;
    };
    let scale = w.areas.display.seen.scale.get();
    let maximized = w.areas.display.seen.maximized.get();
    let checked = ([size.0, size.1], scale as f32, maximized);
    if w.areas.display.last_checked == Some(checked) {
        return;
    }
    w.areas.display.last_checked = Some(checked);
    let before = w
        .areas
        .display
        .keeping
        .map(|(_, placement)| placement)
        .or_else(|| cached_placement(w));
    let Some(now) = Placement::sized(size, scale, maximized, before) else {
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
