//! The kit's icons a plugin's button, menu row or cell may name
//! (`ui::ICONS`): the window's own statics from `icebreak_rune_kit::icons`,
//! by the name a plugin gives, so a plugin's button looks like the ones
//! beside it and each SVG is parsed and drawn once.

use rune::Icon;

use icebreak_rune_kit::icons::*;

/// Every icon a plugin may name, by its manifest name.
static KIT: &[(&str, &Icon)] = &[
    ("previous", &SKIP_BACK),
    ("shuffle", &SHUFFLE),
    ("repeat", &REPEAT),
    ("repeat-one", &REPEAT_ONE),
    ("play", &PLAY),
    ("pause", &PAUSE),
    ("next", &SKIP_FORWARD),
    ("stop", &CIRCLE_STOP),
    ("volume", &VOLUME),
    ("volume-off", &VOLUME_OFF),
    ("music", &MUSIC),
    ("star", &STAR),
    ("bell", &BELL),
    ("pin", &PIN),
    ("link", &LINK),
    ("download", &DOWNLOAD),
    ("refresh", &REFRESH),
    ("search", &SEARCH),
    ("settings", &SETTINGS),
    ("inbox", &INBOX),
    ("users", &USERS),
    ("user", &USER),
    ("message", &MESSAGE_CIRCLE),
    ("image", &IMAGE),
    ("clock", &CLOCK),
    ("eye", &EYE),
    ("eye-off", &EYE_OFF),
    ("shield", &SHIELD),
    ("file", &FILE),
    ("sticker", &STICKER),
    ("gif", &GIF),
    ("trash", &TRASH),
    ("copy", &COPY),
    ("pencil", &PENCIL),
    ("plus", &PLUS),
    ("check", &CHECK),
    ("close", &X),
    ("mic", &MIC),
    ("hash", &HASH),
    ("palette", &PALETTE),
    ("history", &HISTORY),
    ("ban", &BAN),
    ("at", &AT_SIGN),
    ("calendar", &CALENDAR),
    ("globe", &GLOBE),
    ("smile", &SMILE),
    ("forward", &FORWARD),
    ("bell-off", &BELL_OFF),
    ("pin-off", &PIN_OFF),
    ("folder", &FOLDER),
    ("headphones", &HEADPHONES),
    ("mic-off", &MIC_OFF),
    ("crown", &CROWN),
    ("gamepad", &GAMEPAD),
    ("platform-desktop", &PLATFORM_DESKTOP),
    ("platform-web", &PLATFORM_WEB),
    ("platform-mobile", &PLATFORM_MOBILE),
    ("platform-console", &PLATFORM_CONSOLE),
    ("platform-vr", &PLATFORM_VR),
    ("lock", &LOCK),
    ("reply", &REPLY),
    ("translate", &TRANSLATE),
    ("bold", &BOLD),
    ("italic", &ITALIC),
    ("strikethrough", &STRIKETHROUGH),
    ("code", &CODE),
    ("pencil-off", &PENCIL_OFF),
    ("text-case", &TEXT_CASE),
    ("bot", &BOT),
    ("sparkles", &SPARKLES),
    ("chevron-left", &CHEVRON_LEFT),
    ("chevron-right", &CHEVRON_RIGHT),
    ("id", &ID),
    ("external", &LINK),
    ("chain", &CHAIN),
    ("arrows-left-right", &ARROWS_LEFT_RIGHT),
];

/// The kit icon a plugin names `name` (`ui::ICONS`), if Icebreak has it.
pub fn kit_icon(name: &str) -> Option<&'static Icon> {
    KIT.iter()
        .find(|(named, _)| *named == name)
        .map(|(_, icon)| *icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_a_plugin_may_name_is_drawn() {
        for name in icebreak_plugins_ui::ui::ICONS {
            assert!(kit_icon(name).is_some(), "no icon for {name}");
        }
        assert!(kit_icon("no-such-icon").is_none());
        assert_eq!(
            KIT.len(),
            icebreak_plugins_ui::ui::ICONS.len(),
            "an icon Icebreak draws that no plugin may name"
        );
    }
}
