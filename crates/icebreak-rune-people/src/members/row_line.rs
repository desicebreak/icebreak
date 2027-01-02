//! The line under someone's name in the member list and the DM list: their
//! custom status, or what they're doing as Discord draws it, its name behind
//! a green icon: a controller, a music note or a screen.

use icebreak_model::{activity::Activity, chat::ActivityKind};
use icebreak_rune_kit::{discord::status_parts, icons, status_text, window::Window};
use rune::{Color, El, row, text};

use super::{rgb, type_};

/// The icon's green, on a dark and on a light theme.
const GREEN: (u32, u32) = (0x43b581, 0x157347);

/// `status` is what the list gives: the custom status, else a line for what
/// they're doing. A game comes before whatever else they're doing.
pub fn view(w: &Window, activities: &[Activity], status: &str, ink: Color) -> El {
    let Some((doing, icon)) = activities
        .iter()
        .find(|activity| activity.kind == ActivityKind::Playing)
        .or_else(|| activities.first())
        .and_then(|activity| Some((activity, icon(activity.kind)?)))
    else {
        return status_text::view(w, status, ink);
    };
    let custom = doing.line().is_none_or(|line| line != status);
    // A status with words of its own outranks it; a lone emoji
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
        .child(icons::draw(icon, 14.0, green))
        .child(
            text(doing.short().unwrap_or_else(|| doing.name.to_string()))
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

/// What an activity's words follow; none for a Hang status.
fn icon(kind: ActivityKind) -> Option<&'static rune::Icon> {
    match kind {
        ActivityKind::Playing | ActivityKind::Competing => Some(&icons::GAMEPAD),
        ActivityKind::Listening => Some(&icons::MUSIC),
        ActivityKind::Watching | ActivityKind::Streaming => Some(&icons::TV),
        ActivityKind::Hang => None,
    }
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
