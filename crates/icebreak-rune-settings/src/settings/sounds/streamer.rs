//! Streamer Mode: hiding what a stream shouldn't show, on demand or
//! while the screen is shared.

use icebreak_core::i18n::tr;
use rune::{El, col, text};

use super::super::toggle_row;
use icebreak_rune_kit::{look::type_, window::Window};

pub(in crate::areas::settings::settings) fn streamer_page(w: &Window) -> El {
    let s = &w.prefs.streamer;
    let sharing = w.client.state().voice.sharing.is_some();
    let active = s.active(sharing);

    let mut page = col()
        .w_full()
        .gap(12.0)
        .child(toggle_row(
            w,
            "settings/streamer-on",
            tr("Enable Streamer Mode"),
            s.on,
            |w| {
                let on = !w.prefs.streamer.on;
                w.prefs.set_streamer_on(on);
            },
        ))
        .child(toggle_row(
            w,
            "settings/streamer-while-sharing",
            tr("Turn on automatically while sharing screen"),
            s.while_sharing,
            |w| {
                let on = !w.prefs.streamer.while_sharing;
                w.prefs.set_streamer_while_sharing(on);
            },
        ))
        .child(toggle_row(
            w,
            "settings/streamer-silence-sounds",
            tr("Disable sounds"),
            s.silence_sounds,
            |w| {
                let on = !w.prefs.streamer.silence_sounds;
                w.prefs.set_streamer_silence_sounds(on);
            },
        ))
        .child(toggle_row(
            w,
            "settings/streamer-silence-notifications",
            tr("Disable notifications"),
            s.silence_notifications,
            |w| {
                let on = !w.prefs.streamer.silence_notifications;
                w.prefs.set_streamer_silence_notifications(on);
            },
        ));

    if active {
        page = page.child(
            text(tr("Streamer Mode is currently active."))
                .key("settings/streamer-active")
                .font(type_::SMALL)
                .color(w.look.accent)
                .w_full()
                .wrap(),
        );
    }
    page
}
