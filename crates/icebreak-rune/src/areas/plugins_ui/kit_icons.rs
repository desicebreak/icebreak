//! The kit's icons a plugin's button, menu row or cell may name
//! (`ui::ICONS`), drawn from Icebreak's own SVGs under `assets/icons/ui`, so a
//! plugin's button looks like the ones beside it. Each is a static `Icon`,
//! tinted by the colour the view gives it.

use rune::{Color, El, Icon, row};

use icebreak_rune_kit::{look::Look, widgets::Kind, window::Window};

macro_rules! kit {
    ($($name:literal => $file:literal),* $(,)?) => {
        /// Every icon a plugin may name, by its manifest name.
        static KIT: &[Icon] = &[
            $(Icon::svg($name, include_str!(concat!("../../../../../assets/icons/ui/", $file)))),*
        ];
    };
}

kit! {
    "previous" => "skip-back.svg",
    "shuffle" => "shuffle.svg",
    "repeat" => "repeat.svg",
    "repeat-one" => "repeat-one.svg",
    "play" => "play.svg",
    "pause" => "pause.svg",
    "next" => "skip-forward.svg",
    "stop" => "circle-stop.svg",
    "volume" => "volume-2.svg",
    "volume-off" => "volume-x.svg",
    "music" => "music.svg",
    "star" => "star.svg",
    "bell" => "bell.svg",
    "pin" => "pin.svg",
    "link" => "external-link.svg",
    "download" => "download.svg",
    "refresh" => "refresh-cw.svg",
    "search" => "search.svg",
    "settings" => "settings.svg",
    "inbox" => "inbox.svg",
    "users" => "users.svg",
    "user" => "user.svg",
    "message" => "message-circle.svg",
    "image" => "image.svg",
    "clock" => "clock.svg",
    "eye" => "eye.svg",
    "eye-off" => "eye-off.svg",
    "shield" => "shield.svg",
    "file" => "file.svg",
    "sticker" => "sticker.svg",
    "gif" => "gif.svg",
    "trash" => "trash-2.svg",
    "copy" => "copy.svg",
    "pencil" => "pencil.svg",
    "plus" => "circle-plus.svg",
    "check" => "check.svg",
    "close" => "x.svg",
    "mic" => "mic.svg",
    "hash" => "hash.svg",
    "palette" => "palette.svg",
    "history" => "history.svg",
    "ban" => "ban.svg",
    "at" => "at-sign.svg",
    "calendar" => "calendar.svg",
    "globe" => "globe.svg",
    "smile" => "smile.svg",
    "forward" => "forward.svg",
    "bell-off" => "bell-off.svg",
    "pin-off" => "pin-off.svg",
    "folder" => "folder.svg",
    "headphones" => "headphones.svg",
    "mic-off" => "mic-off.svg",
    "crown" => "crown.svg",
    "gamepad" => "gamepad.svg",
    "platform-desktop" => "platform-desktop.svg",
    "platform-web" => "platform-web.svg",
    "platform-mobile" => "platform-mobile.svg",
    "platform-console" => "platform-console.svg",
    "platform-vr" => "platform-vr.svg",
    "lock" => "lock.svg",
    "reply" => "reply.svg",
    "translate" => "translate.svg",
    "bold" => "bold.svg",
    "italic" => "italic.svg",
    "strikethrough" => "strikethrough.svg",
    "code" => "code.svg",
    "pencil-off" => "pencil-off.svg",
    "text-case" => "text-case.svg",
    "bot" => "bot.svg",
    "sparkles" => "sparkles.svg",
    "chevron-left" => "chevron-left.svg",
    "chevron-right" => "chevron-right.svg",
    "id" => "id-filled.svg",
    "external" => "external-link.svg",
    "chain" => "link.svg",
    "arrows-left-right" => "arrows-left-right.svg",
}

/// A button drawn as the kit icon `icon`, as `small_button` draws a label:
/// `label` is what a screen reader and the tip say.
pub(crate) fn icon_button(
    look: &Look,
    key: String,
    icon: &'static Icon,
    label: &str,
    kind: Kind,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let (ground, ink): (Color, Color) = match kind {
        Kind::Primary => (look.accent, look.on_accent),
        Kind::Plain => (look.raised, look.text),
        Kind::Danger => (look.danger, look.on_accent),
    };
    row()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(30.0, 30.0)
        .center()
        .radius(6.0)
        .fill(ground)
        .hover(ground.mix(look.text, 0.08))
        .child(rune::icon(icon, 16.0).color(ink))
        .on_press(press)
}

/// The kit icon a plugin names `name` (`ui::ICONS`), if Icebreak has it.
pub(crate) fn kit_icon(name: &str) -> Option<&'static Icon> {
    KIT.iter().find(|icon| icon.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_a_plugin_may_name_is_drawn() {
        for name in icebreak_core::plugins::ui::ICONS {
            assert!(kit_icon(name).is_some(), "no icon for {name}");
        }
        assert!(kit_icon("no-such-icon").is_none());
        assert_eq!(
            KIT.len(),
            icebreak_core::plugins::ui::ICONS.len(),
            "an icon Icebreak draws that no plugin may name"
        );
    }
}
