//! What the call's screen adds on a phone (the compact layout): the
//! connection's line over the stage.

use icebreak_text::i18n::tr;
use rune::{El, col, row, text};

use super::dock;
use icebreak_rune_kit::{look::type_, window::Window};

/// The connection's line: the signal and what the call is doing, which open
/// its details, and noise suppression. The dock has both on the desktop,
/// which a phone's call screen doesn't show.
pub fn status(w: &Window) -> El {
    let mut line = row()
        .key("stage/status")
        .w_full()
        .px(16.0)
        .pt(4.0)
        .items_center()
        .child(w.tapped(dock::status_row(w)));
    if let Some(noise) = dock::noise_button(w) {
        line = line.child(noise);
    }
    let mut status = col().w_full().child(line);
    if let Some(warning) = &w.client.state().voice.warning {
        status = status.child(note(w, warning.clone()));
    }
    for refused in refused(w) {
        status = status.child(note(w, refused.to_owned()));
    }
    status
}

fn note(w: &Window, words: String) -> El {
    text(words)
        .font(type_::SMALL)
        .color(w.look.accent)
        .w_full()
        .px(16.0)
        .wrap()
}

/// What a refused permission costs the call, in plain words.
fn refused(w: &Window) -> impl Iterator<Item = &'static str> {
    let desktop = w.around.desktop();
    let microphone = (!desktop.microphone_allowed()).then(|| {
        tr("Icebreak may not use the microphone, so others can't hear you. Allow it in the system's settings, then join again.")
    });
    let notification = desktop
        .calls()
        .is_some_and(|calls| !calls.notification_allowed())
        .then(|| {
            tr("Notifications are off for Icebreak, so a locked phone shows no mute or leave button. Allow them in the system's settings.")
        });
    microphone.into_iter().chain(notification)
}
