//! The running call's bar on a phone's pages that don't show it (the
//! compact layout): what the call is doing, where and for how long. A press
//! goes back to it. Home has the dock instead.

use icebreak_app_state::Action;
use icebreak_text::i18n::tr;
use rune::{El, col, row, text};

use super::{dock, stage::voice_here};
use icebreak_rune_kit::{
    icons,
    look::{rgb, type_},
    mobile::{self, TAP},
    window::Window,
    window_mobile::Pane,
};

/// Discord's green for a call, which white reads on.
const GROUND: u32 = 0x1f7a43;
const INK: u32 = 0xffffff;

/// The call's own screen is the page showing.
fn on_screen(w: &Window) -> bool {
    let state = w.client.state();
    voice_here(w)
        && state.browse.is_none()
        && state.onboarding.is_none()
        && !mobile::panel_open(w, w.roster.open == Some(true))
}

/// The bar, while there's a call that the page doesn't show.
pub fn view(w: &Window) -> Option<El> {
    let state = w.client.state();
    let voice = &state.voice;
    if !w.compact() || !voice.active() || w.mobile.pane == Pane::Home || on_screen(w) {
        return None;
    }
    let ink = rgb(INK);
    let mut bar = row()
        .key("call/bar")
        .role("button")
        .label(tr("Return to the call"))
        .focusable(true)
        .w_full()
        .h(TAP)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .fill(rgb(GROUND))
        .on_press(return_to_call)
        .child(icons::draw(
            if voice.muted || voice.speaking_blocked() {
                &icons::MIC_OFF
            } else {
                &icons::VOLUME
            },
            20.0,
            ink,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(dock::status(w))
                        .font(type_::NAME)
                        .color(ink)
                        .truncate(),
                )
                .child(text(&voice.name).font(type_::SMALL).color(ink).truncate()),
        );
    if let Some((_, since)) = &w.areas.calls.since {
        bar = bar.child(
            text(dock::elapsed(since.elapsed()))
                .font(type_::SMALL)
                .color(ink),
        );
    }
    Some(bar.child(icons::draw(&icons::CHEVRON_RIGHT, 20.0, ink)))
}

/// Opens the call's conversation and closes what's over it.
fn return_to_call(w: &mut Window) {
    w.dispatch(Action::GoToCall);
    for _ in 0..8 {
        if !mobile::panel_open(w, w.roster.open == Some(true)) || !w.escape() {
            break;
        }
    }
}
