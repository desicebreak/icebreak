//! Icebreak's own icons, from the SVGs under `assets/icons/ui`, named as
//! the iced window named them (`ChevronDown` is [`CHEVRON_DOWN`]), and the
//! buttons drawn with them.
//!
//! Each is a `static`: Rune keys an icon's rasterised mask by the address of
//! its `&'static Icon` (with the pixel size and stroke scale), so an icon is
//! parsed and drawn once per size into the glyph atlas and tinted as it's
//! painted. A `const` would be a new address at every use; two statics of one
//! SVG would be drawn twice, so a second name is a `pub use` of the first.

use rune::{Color, El, Icon, row};

use crate::{look::Look, motion, widgets::Kind, window::Window};

macro_rules! kit_icons {
    ($($name:ident => $file:literal,)*) => {
        $(
            #[doc = concat!("`assets/icons/ui/", $file, ".svg`")]
            pub static $name: Icon =
                Icon::svg($file, include_str!(concat!("../../../assets/icons/ui/", $file, ".svg")));
        )*
        /// Every icon, once.
        pub static ALL: &[&Icon] = &[$(&$name),*];
    };
}

kit_icons! {
    ACCESSIBILITY => "accessibility",
    APPS => "apps",
    BLUETOOTH => "bluetooth",
    ARROW_DOWN => "arrow-down",
    ARROW_LEFT => "arrow-left",
    ARROW_RIGHT => "arrow-right",
    ARROWS_LEFT_RIGHT => "arrows-left-right",
    ARROWS_UP_DOWN => "arrows-up-down",
    ARROW_UP => "arrow-up",
    AT_SIGN => "at-sign",
    BAN => "ban",
    BELL_OFF => "bell-off",
    BELL => "bell",
    BOLD => "bold",
    BOLT => "bolt",
    BOOKMARK => "bookmark",
    BOOKMARK_FILLED => "bookmark-filled",
    BOT => "bot",
    BRUSH => "brush",
    BULB => "bulb",
    CALENDAR_FILLED => "calendar-filled",
    CALENDAR => "calendar",
    CAMERA => "camera",
    CAPTION_CLOSE => "caption-close",
    CAPTION_MAX => "caption-max",
    CAPTION_MIN => "caption-min",
    CAPTION_RESTORE => "caption-restore",
    CHART_BAR => "chart-bar",
    CHECK_DOUBLE => "check-double",
    CHECK => "check",
    CHEVRON_DOWN => "chevron-down",
    CHEVRON_LEFT => "chevron-left",
    CHEVRON_RIGHT => "chevron-right",
    CHEVRONS_RIGHT => "chevrons-right",
    CIRCLE_INFO_FILLED => "circle-info-filled",
    PLUS => "circle-plus",
    CIRCLE_STOP => "circle-stop",
    PASTE => "clipboard-paste",
    CLOCK => "clock",
    CODE => "code",
    COMMUNITY => "community",
    COMPASS => "compass",
    COPY_PLUS => "copy-plus",
    COPY => "copy",
    CROWN => "crown",
    CUP => "cup",
    DISCORD => "discord",
    DOWNLOAD => "download",
    ELLIPSIS => "ellipsis",
    ELLIPSIS_VERTICAL => "ellipsis-vertical",
    LINK => "external-link",
    EYEDROPPER => "eyedropper",
    EYE_OFF => "eye-off",
    EYE_PLUS => "eye-plus",
    EYE => "eye",
    FILE => "file",
    FILTERS_HORIZONTAL => "filters-horizontal",
    FLAG => "flag",
    FOLDER_PLUS => "folder-plus",
    FOLDER => "folder",
    FORWARD => "forward",
    GAMEPAD => "gamepad",
    GAVEL => "gavel",
    GEM => "gem",
    GIF => "gif",
    GITHUB => "github",
    GLOBE => "globe",
    HAND => "hand",
    FRIENDS => "friends",
    HASH_LOCK => "hash-lock",
    HASH => "hash",
    HASH_WARNING => "hash-warning",
    HEADPHONE_OFF => "headphone-off",
    HEADPHONES => "headphones",
    HEART => "heart",
    HELP => "help-circle",
    HISTORY => "history",
    ID => "id-filled",
    MEDIA_LOCK => "image-lock",
    IMAGE => "image",
    MEDIA_WARNING => "image-warning",
    INBOX => "inbox",
    MAIL => "mail",
    ITALIC => "italic",
    KEYBOARD => "keyboard",
    LEAF => "leaf",
    LIST_SEARCH => "list-search",
    CHAIN => "link",
    LOCK => "lock",
    LOGO => "logo",
    LOG_OUT => "log-out",
    MARK_READ => "mark-read",
    MARK_UNREAD => "mark-unread",
    MAXIMIZE => "maximize",
    ANNOUNCEMENT_LOCK => "megaphone-lock",
    ANNOUNCEMENT => "megaphone",
    ANNOUNCEMENT_WARNING => "megaphone-warning",
    MESSAGE_CIRCLE_PLUS => "message-circle-plus",
    MESSAGE_CIRCLE => "message-circle",
    FORUM_LOCK => "message-square-text-lock",
    FORUM => "message-square-text",
    FORUM_WARNING => "message-square-text-warning",
    MIC_OFF => "mic-off",
    MIC => "mic",
    MINIMIZE => "minimize",
    MINUS => "minus",
    MOON => "moon",
    MUSIC => "music",
    NOISE_BARS_OFF => "noise-bars-off",
    NOISE_BARS => "noise-bars",
    NOTICE_NOTCH => "notice-notch",
    PALETTE => "palette",
    PAPERCLIP => "paperclip",
    PAUSE => "pause",
    PENCIL_OFF => "pencil-off",
    PENCIL => "pencil",
    PEN => "pen",
    PHONE_OFF => "phone-off",
    PHONE => "phone",
    PIN_OFF => "pin-off",
    PIN => "pin",
    PLANE => "plane",
    PLATFORM_CONSOLE => "platform-console",
    PLATFORM_DESKTOP => "platform-desktop",
    PLATFORM_MOBILE => "platform-mobile",
    PLATFORM_VR => "platform-vr",
    PLATFORM_WEB => "platform-web",
    PLAY => "play",
    PLUGINS => "plugins",
    ADD => "plus",
    REFRESH => "refresh-cw",
    REPEAT_ONE => "repeat-one",
    REPEAT => "repeat",
    REPLY => "reply",
    RESTORE => "restore",
    RULES => "rules",
    SCALLOP => "scallop",
    SCISSORS => "scissors",
    SCREEN_SHARE_OFF => "screen-share-off",
    SCREEN_SHARE => "screen-share",
    SEARCH => "search",
    SEND => "send-horizontal",
    SETTINGS => "settings",
    SHARE => "share",
    SHIELD => "shield",
    SHOP => "shop",
    SHUFFLE => "shuffle",
    SIGNAL_HIGH => "signal-high",
    SIGNAL_LOW => "signal-low",
    SIGNAL_MEDIUM => "signal-medium",
    SKIP_BACK => "skip-back",
    SKIP_FORWARD => "skip-forward",
    SLASH => "slash",
    SMILE_PLUS => "smile-plus",
    SMILE => "smile",
    SOUNDBOARD => "soundboard",
    SPARKLES => "sparkles",
    SPEAK => "speak",
    SQUARE_PEN => "square-pen",
    SQUARE => "square",
    STAGE_LOCK => "stage-lock",
    STAGE => "stage",
    STAR_FILLED => "star-filled",
    STAR => "star",
    STICKER => "sticker",
    STICKY_NOTE => "sticky-note",
    STRIKETHROUGH => "strikethrough",
    SUN => "sun",
    TEXT_CASE => "text-case",
    TEXT_SELECT => "text-select",
    THREAD => "thread",
    TIMER => "timer",
    TRANSLATE => "translate",
    TRASH => "trash-2",
    TRENDING_UP => "trending-up",
    TRIANGLE_ALERT => "triangle-alert",
    TROPHY => "trophy",
    TV => "tv",
    USER_CHECK => "user-check",
    USER_CIRCLE => "user-circle",
    USER_MINUS => "user-minus",
    USER_PEN => "user-pen",
    USER_PLUS => "user-plus",
    USERS => "users",
    USER => "user",
    USER_X => "user-x",
    VERIFIED => "verified",
    VIDEO_OFF => "video-off",
    VIDEO => "video",
    SPEAKER => "volume-2-bold",
    VOICE_LOCK => "volume-2-lock",
    VOLUME => "volume-2",
    VOICE_WARNING => "volume-2-warning",
    VOLUME_OFF => "volume-x",
    WINDOW_RETURN => "window-return",
    X => "x",
    ZOOM_IN => "zoom-in",
    ZOOM_OUT => "zoom-out",
}

pub use self::{FORUM as FORUM_POST, IMAGE as MEDIA, MESSAGE_CIRCLE as DM, VOLUME as VOICE};

/// The chevron turned over, as an open menu's; iced drew it inline too.
pub static CHEVRON_UP: Icon = Icon::svg(
    "chevron-up",
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 15 6-6 6 6" /></svg>"#,
);

/// `icon` at `size` points in `ink`.
pub fn draw(icon: &'static Icon, size: f32, ink: Color) -> El {
    rune::icon(icon, size).color(ink)
}

/// A filled square button drawn as `icon`, as `small_button` draws a label:
/// `label` is what a screen reader and the tip say.
pub fn icon_button(
    look: &Look,
    key: impl Into<String>,
    icon: &'static Icon,
    label: &str,
    kind: Kind,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let (ground, ink): (Color, Color) = match kind {
        Kind::Primary => (look.accent, look.on_accent),
        Kind::Plain => (look.button(), look.text),
        Kind::Danger => (look.danger, look.on_danger),
    };
    row()
        .key(key.into())
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(30.0, 30.0)
        .center()
        .radius(6.0)
        .fill(ground)
        .hover(look.lift(ground))
        .press_scale(motion::PRESSED_ICON)
        .child(draw(icon, 16.0, ink))
        .on_press(press)
}

/// A bare icon button, `side` points square with the icon `glyph` points in
/// `ink`, lit under the pointer: the iced window's `face_button` and dock
/// icons. `label` is what a screen reader and the tip say; without `press`
/// it's greyed and does nothing.
pub fn ghost_button(
    look: &Look,
    key: impl Into<String>,
    icon: &'static Icon,
    label: &str,
    (side, glyph): (f32, f32),
    ink: Color,
    press: Option<impl Fn(&mut Window) + 'static>,
) -> El {
    let enabled = press.is_some();
    let button = row()
        .key(key.into())
        .role("button")
        .label(label)
        .help(label)
        .focusable(enabled)
        .size(side, side)
        .center()
        .radius(6.0)
        .child(draw(icon, glyph, if enabled { ink } else { look.faint }));
    match press {
        Some(press) => button
            .hover(look.hover)
            .press_scale(motion::PRESSED_ICON)
            .on_press(press),
        None => button,
    }
}

/// A choice's checkbox, as the iced kit drew it: 18 points, the accent with
/// a tick in it while `ticked`, else an outline in the muted ink.
pub fn checkbox(look: &Look, ticked: bool) -> El {
    let boxed = row().size(18.0, 18.0).center().radius(4.0);
    if ticked {
        boxed
            .fill(look.accent)
            .child(motion::pop(draw(&CHECK, 12.0, look.on_accent)))
    } else {
        boxed.border(1.5, look.muted)
    }
}

/// A single choice's radio, in the checkbox's style: 18 points, a round
/// outline in the muted ink, or in the accent with a dot in it while `on`.
pub fn radio(look: &Look, on: bool) -> El {
    let ring = row()
        .size(18.0, 18.0)
        .center()
        .radius(9.0)
        .border(1.5, if on { look.accent } else { look.muted });
    if on {
        ring.child(motion::pop(
            row().size(8.0, 8.0).radius(4.0).fill(look.accent),
        ))
    } else {
        ring
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_parses_and_draws() {
        assert_eq!(ALL.len(), 198, "one static for each SVG in assets/icons/ui");
        for icon in ALL.iter().copied().chain([&CHEVRON_UP]) {
            assert!(icon.view_box().is_some(), "{} has no viewBox", icon.name);
            let mask = rune::text::icon::icon_coverage(icon, 24);
            assert_eq!(mask.len(), 24 * 24, "{}", icon.name);
            assert!(mask.iter().any(|&a| a > 0), "{} draws nothing", icon.name);
        }
    }

    /// A colour of its own outside a mask would hide the icon on some theme.
    #[test]
    fn every_icon_takes_the_ink_it_is_drawn_in() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons/ui");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.file_stem().is_some_and(|name| name == "verified") {
                continue;
            }
            let svg = std::fs::read_to_string(&path).unwrap();
            let drawn: String = svg
                .split("<mask")
                .enumerate()
                .map(|(at, part)| match at {
                    0 => part,
                    _ => part.split_once("</mask>").unwrap().1,
                })
                .collect();
            for fixed in ["fill=\"#", "stroke=\"#", "\"white\"", "\"black\""] {
                assert!(!drawn.contains(fixed), "{} has {fixed}", path.display());
            }
        }
    }

    #[test]
    fn a_second_name_is_the_same_icon() {
        assert!(std::ptr::eq(&VOICE, &VOLUME));
        assert!(std::ptr::eq(&DM, &MESSAGE_CIRCLE));
    }
}
