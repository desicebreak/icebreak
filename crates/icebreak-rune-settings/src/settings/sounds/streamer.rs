//! Streamer Mode: hiding what a stream shouldn't show, on demand or
//! while the screen is shared.

use icebreak_text::i18n::tr;
use rune::El;

use super::super::form;
use icebreak_rune_kit::window::Window;

pub(in crate::settings) fn streamer_page(w: &Window) -> El {
    let s = &w.prefs.streamer;
    let sharing = w.client.state().voice.sharing.is_some();
    let mut rows = vec![
        form::toggle_row(
            w,
            "settings/streamer-on",
            tr("Enable Streamer Mode"),
            tr("Hides your username in My Account, and who's in a private call."),
            s.on,
            |w| {
                let on = !w.prefs.streamer.on;
                w.prefs.set_streamer_on(on);
            },
        ),
        form::toggle_row(
            w,
            "settings/streamer-while-sharing",
            tr("Turn on automatically while sharing screen"),
            tr("It goes off again when you stop sharing."),
            s.while_sharing,
            |w| {
                let on = !w.prefs.streamer.while_sharing;
                w.prefs.set_streamer_while_sharing(on);
            },
        ),
        form::toggle_row(
            w,
            "settings/streamer-silence-sounds",
            tr("Disable sounds"),
            tr("Icebreak's own sounds stay silent in Streamer Mode. Calls still play."),
            s.silence_sounds,
            |w| {
                let on = !w.prefs.streamer.silence_sounds;
                w.prefs.set_streamer_silence_sounds(on);
            },
        ),
        form::toggle_row(
            w,
            "settings/streamer-silence-notifications",
            tr("Disable notifications"),
            tr("No desktop notifications in Streamer Mode."),
            s.silence_notifications,
            |w| {
                let on = !w.prefs.streamer.silence_notifications;
                w.prefs.set_streamer_silence_notifications(on);
            },
        ),
    ];
    if s.active(sharing) {
        rows.push(
            form::note(w, tr("Streamer Mode is currently active."))
                .key("settings/streamer-active")
                .color(w.look.accent),
        );
    }
    form::untitled(rows)
}
