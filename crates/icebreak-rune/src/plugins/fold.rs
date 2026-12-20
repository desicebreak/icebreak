//! The channel list and the member list folded by a plugin
//! (`ui.fold_panes`), as the owner's folding panels did: a sliver of each
//! stays (the channel list's row icons beside the rail, the member list's
//! column of faces), and resting the pointer on it unrolls the whole pane
//! after a delay, over the chat with a shadow, or taking its room. It rolls
//! up a delay after the pointer leaves. A pin at the top of each keeps it
//! open and taking its room, as `ui.pin_pane` does. The window does the
//! hover, the timing and the drawing (Rune's `hover_delays` and
//! `animated_width`); the plugin hears `pane_fold` as a pane unrolls, folds,
//! is pinned or unpinned.

use icebreak_core::{
    application::Action,
    plugins::prefs::{Fold, FoldPane},
};
use rune::{Curve, Easing, El, Shadow, el, row};

use super::{kit_icons::kit_icon, sliver};
use crate::{
    look::Look,
    view::{channels, members},
    window::Window,
};

/// One pane's fold as the pointer and the pin left it.
#[derive(Default)]
struct State {
    open: bool,
    pinned: bool,
    /// The plugin's ask's `pinned`, last taken in, so a pin restored at start
    /// is taken once and the person's pin then stands.
    asked_pin: Option<bool>,
    /// What the plugins were last told, open and pinned.
    told: Option<(bool, bool)>,
    /// Where the pane's slot in the window's row is, which the pane
    /// unrolled over the chat is placed from.
    left: f32,
}

/// Both panes' folds.
#[derive(Default)]
pub(crate) struct Folds {
    sidebar: State,
    members: State,
    #[cfg(test)]
    said: Vec<(String, bool, bool)>,
}

impl Folds {
    fn state(&self, pane: FoldPane) -> &State {
        match pane {
            FoldPane::Sidebar => &self.sidebar,
            FoldPane::Members => &self.members,
        }
    }

    fn state_mut(&mut self, pane: FoldPane) -> &mut State {
        match pane {
            FoldPane::Sidebar => &mut self.sidebar,
            FoldPane::Members => &mut self.members,
        }
    }

    /// Whether the pane is unrolled, for the tests.
    #[cfg(test)]
    pub(crate) fn open(&self, pane: FoldPane) -> bool {
        let state = self.state(pane);
        state.open || state.pinned
    }

    /// What the plugins were told, for the tests.
    #[cfg(test)]
    pub(crate) fn said(&self) -> &[(String, bool, bool)] {
        &self.said
    }
}

const PANES: [FoldPane; 2] = [FoldPane::Sidebar, FoldPane::Members];

/// How a plugin folds `pane`, if one does and the layout has room for it.
fn asked(w: &Window, pane: FoldPane) -> Option<&Fold> {
    if w.compact() {
        return None;
    }
    w.client
        .state()
        .plugin_slots
        .as_deref()?
        .fold(pane)
        .map(|(_, fold)| fold)
}

/// How wide the whole pane is.
fn full_width(w: &Window, pane: FoldPane) -> f32 {
    match pane {
        FoldPane::Sidebar => w.sidebar_width(
            w.plugin_size(crate::plugins::look::Sized::SidebarWidth)
                .unwrap_or(channels::WIDTH),
        ),
        FoldPane::Members => w.side(
            w.plugin_size(crate::plugins::look::Sized::MembersWidth)
                .unwrap_or(members::WIDTH),
        ),
    }
}

fn ground(look: &Look) -> rune::Color {
    look.sidebar
}

fn id(pane: FoldPane) -> &'static str {
    pane.id()
}

fn unrolls(fold: &Fold, pinned: bool) -> bool {
    fold.over && !pinned
}

/// The time a pane takes to unroll or fold.
fn curve(fold: &Fold) -> Curve {
    if fold.animate_ms == 0 {
        Curve::Instant
    } else {
        Curve::tween(fold.animate_ms as f32 / 1000.0, Easing::EASE_OUT)
    }
}

impl Window {
    /// Takes in what plugins ask of the panes' pins, and tells them what
    /// changed of each fold (`pane_fold`), once each change.
    pub(crate) fn sync_folds(&mut self) {
        let pins = self
            .client
            .app
            .state
            .plugin_slots
            .as_deref_mut()
            .map(icebreak_core::plugins::slots::Slots::take_pin_acts)
            .unwrap_or_default();
        for (pane, pinned) in pins {
            let state = self.plugins_ui.folds.state_mut(pane);
            state.pinned = pinned;
            state.open = pinned || state.open;
        }
        let mut changed = Vec::new();
        for pane in PANES {
            let ask = asked(self, pane).map(|fold| fold.pinned);
            let state = self.plugins_ui.folds.state_mut(pane);
            let Some(pinned) = ask else {
                *state = State::default();
                continue;
            };
            // The ask's pin, taken in as it changes (a plugin restoring the
            // pin it kept), and the person's pin after that.
            if state.asked_pin != Some(pinned) {
                state.asked_pin = Some(pinned);
                state.pinned = pinned;
                state.open = pinned || state.open;
            }
            let now = (state.open || state.pinned, state.pinned);
            match state.told {
                // A fold just asked for says nothing until it changes.
                None => state.told = Some(now),
                Some(before) if before != now => {
                    state.told = Some(now);
                    changed.push((pane, now));
                }
                _ => {}
            }
        }
        for (pane, (open, pinned)) in changed {
            #[cfg(test)]
            self.plugins_ui
                .folds
                .said
                .push((id(pane).to_owned(), open, pinned));
            self.dispatch(Action::PaneFolded {
                pane: id(pane).to_owned(),
                open,
                pinned,
            });
        }
    }

    /// The channel list: folded to its sliver when a plugin folds it.
    pub(crate) fn plugin_sidebar(&self) -> El {
        match asked(self, FoldPane::Sidebar) {
            Some(fold) => self.folded(FoldPane::Sidebar, fold),
            None => channels::view(self),
        }
    }

    /// The member list: folded to its sliver when a plugin folds it.
    pub(crate) fn plugin_members(&self) -> El {
        match asked(self, FoldPane::Members) {
            Some(fold) => self.folded(FoldPane::Members, fold),
            None => members::view(self),
        }
    }

    /// A folded pane as the window's row holds it: its slot, as wide as the
    /// sliver while it unrolls over the chat (the pane itself is in
    /// [`Window::plugin_fold_overlays`]), else the pane, as wide as it has
    /// unrolled.
    fn folded(&self, pane: FoldPane, fold: &Fold) -> El {
        let state = self.plugins_ui.folds.state(pane);
        if unrolls(fold, state.pinned) {
            return el()
                .key(format!("fold/{}/slot", id(pane)))
                .w(fold.width)
                .h_full()
                .on_layout(move |w: &mut Window, [x, _, _, _]: [f32; 4]| {
                    let state = w.plugins_ui.folds.state_mut(pane);
                    if (state.left - x).abs() > 0.5 {
                        state.left = x;
                    }
                });
        }
        let open = state.open || state.pinned;
        let full = full_width(self, pane);
        let panel = self.fold_panel(pane, fold, open, full);
        let panel = if state.pinned {
            panel
        } else {
            watch(panel, pane, fold)
        };
        el().key(format!("fold/{}", id(pane)))
            .h_full()
            .min_h(0.0)
            .animated_width(if open { full } else { fold.width }, curve(fold))
            .child(panel.w_full())
    }

    /// The pane as it shows: its sliver while folded, the whole pane (with
    /// its pin) once unrolled, clipped to the width it has unrolled to.
    fn fold_panel(&self, pane: FoldPane, fold: &Fold, open: bool, full: f32) -> El {
        let look = &self.look;
        let content = if open {
            let pinned = self.plugins_ui.folds.state(pane).pinned;
            let whole = match pane {
                FoldPane::Sidebar => channels::view(self),
                FoldPane::Members => members::view(self),
            };
            let mut whole = el().w(full).min_w(full).h_full().min_h(0.0).child(whole);
            if fold.pin_button {
                whole = whole.child(pin(self, pane, pinned, full));
            }
            whole
        } else {
            match pane {
                FoldPane::Sidebar => sliver::sidebar(self, fold),
                FoldPane::Members => sliver::members(self),
            }
        };
        el().key(format!("fold/{}/panel", id(pane)))
            .h_full()
            .min_h(0.0)
            .clip_x()
            .fill(ground(look))
            .child(content)
    }

    /// The panes unrolled over the chat, above the page: each is its sliver
    /// until the pointer rests on it, then grows to the whole pane over the
    /// chat, with its shadow when the plugin asked for one.
    pub(crate) fn plugin_fold_overlays(&self, mut root: El) -> El {
        for pane in PANES {
            let Some(fold) = asked(self, pane) else {
                continue;
            };
            let state = self.plugins_ui.folds.state(pane);
            if !unrolls(fold, state.pinned) {
                continue;
            }
            let full = full_width(self, pane);
            let open = state.open;
            let mut panel = watch(self.fold_panel(pane, fold, open, full), pane, fold);
            if open && fold.shadow {
                panel = panel.box_shadow(Shadow {
                    x: 0.0,
                    y: 0.0,
                    blur: 24.0,
                    spread: 0.0,
                    color: rune::Color::srgba(0x0000_0066),
                    inset: false,
                });
            }
            panel = panel.animated_width(if open { full } else { fold.width }, curve(fold));
            let (x, layer) = match pane {
                FoldPane::Sidebar => (state.left, row()),
                // The member list unrolls leftward, from the sliver's edge.
                FoldPane::Members => (state.left + fold.width - full, row().justify_end()),
            };
            root = root.child(
                layer
                    .key(format!("fold/{}/layer", id(pane)))
                    .absolute(x, 0.0)
                    .w(full)
                    .h_full()
                    .child(panel),
            );
        }
        root
    }

    /// Whether a pane unrolls over the chat, so the page has a layer for it.
    pub(crate) fn plugin_has_fold_overlay(&self) -> bool {
        PANES.into_iter().any(|pane| {
            asked(self, pane)
                .is_some_and(|fold| unrolls(fold, self.plugins_ui.folds.state(pane).pinned))
        })
    }
}

/// `panel` with the pointer's rest on it unrolling the pane after its delay
/// and its leaving folding it after the other.
fn watch(panel: El, pane: FoldPane, fold: &Fold) -> El {
    let enter = std::time::Duration::from_millis(u64::from(fold.open_ms));
    let leave = std::time::Duration::from_millis(u64::from(fold.close_ms));
    panel.hover_delays(enter, leave).on_hover_change(
        move |w: &mut Window, inside: bool, _: &mut rune::Tx| {
            let state = w.plugins_ui.folds.state_mut(pane);
            if state.pinned || state.open == inside {
                return;
            }
            state.open = inside;
        },
    )
}

/// The pin at the top right of the unrolled pane: Pin keeps it open and
/// taking its room, Unpin lets it fold again.
fn pin(w: &Window, pane: FoldPane, pinned: bool, full: f32) -> El {
    let look = &w.look;
    let words = if pinned { "Unpin" } else { "Pin open" };
    let face = match kit_icon(if pinned { "pin-off" } else { "pin" }) {
        Some(icon) => rune::icon(icon, 16.0).color(look.secondary),
        None => el().size(16.0, 16.0),
    };
    row()
        .key(format!("fold/{}/pin", id(pane)))
        .role("button")
        .label(words)
        .help(words)
        .focusable(true)
        // In the header's height, at its right, clear of its own buttons.
        .absolute(full - 8.0 - 28.0 - 40.0, 10.0)
        .size(28.0, 28.0)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .child(face)
        .on_press(move |w: &mut Window| {
            let state = w.plugins_ui.folds.state_mut(pane);
            state.pinned = !state.pinned;
            // Unpinned, it stays unrolled while the pointer is on it.
            state.open = true;
        })
}
