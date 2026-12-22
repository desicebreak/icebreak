//! The line under a member's name: their custom status, or the game they're
//! playing as Discord draws it, behind a controller.

use icebreak_model::chat::{ActivityKind, ChatMember};
use icebreak_rune_kit::{discord::status_parts, icons, status_text, window::Window};
use rune::{Color, El, row, text};

use super::{rgb, type_};

/// The controller's green, on a dark and on a light theme.
const GREEN: (u32, u32) = (0x43b581, 0x157347);

/// `status` is what the member list gives: the custom status, else a line
/// for what they're doing.
pub(super) fn view(w: &Window, member: &ChatMember, status: &str, ink: Color) -> El {
    let Some(game) = member
        .activities
        .iter()
        .find(|activity| activity.kind == ActivityKind::Playing)
    else {
        return status_text::view(w, status, ink);
    };
    let custom = game.line().is_none_or(|line| line != status);
    // A status with words of its own outranks the game; a lone emoji
    // follows it.
    if custom && !lone_emoji(status) {
        return status_text::view(w, status, ink);
    }
    let green = rgb(if w.look.chat.luminance() < 0.5 {
        GREEN.0
    } else {
        GREEN.1
    });
    let mut line = row()
        .key("member/game")
        .min_w(0.0)
        .gap(4.0)
        .items_center()
        .child(icons::draw(&icons::GAMEPAD, 14.0, green))
        .child(
            text(game.short().unwrap_or_else(|| game.name.to_string()))
                .font(type_::SMALL)
                .color(ink)
                .shrink()
                .min_w(0.0)
                .truncate(),
        );
    if custom {
        line = line
            .child(text("\u{2022}").font(type_::SMALL).color(ink))
            .child(status_text::view(w, status, ink));
    }
    line
}

/// One emoji and no words.
fn lone_emoji(status: &str) -> bool {
    let (picture, words) = status_parts(status);
    let words = words.trim();
    if picture.is_some() {
        words.is_empty()
    } else {
        !words.is_empty()
            && words
                .chars()
                .all(|c| !c.is_ascii() && !c.is_alphanumeric() && !c.is_whitespace())
    }
}

#[cfg(test)]
mod tests {
    use super::lone_emoji;

    #[test]
    fn only_an_emoji_alone_follows_a_game() {
        assert!(lone_emoji("\u{1f370}"));
        assert!(lone_emoji("<:cake:5>"));
        assert!(!lone_emoji("<:cake:5> baking"));
        assert!(!lone_emoji("baking"));
        assert!(!lone_emoji("\u{1f370} baking"));
        assert!(!lone_emoji(""));
    }
}
