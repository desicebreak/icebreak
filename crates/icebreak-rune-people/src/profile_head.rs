//! What every profile starts with, the card, the full profile and a phone's
//! page: the banner with the avatar over its edge, the name and what's under
//! it, and the roles.

use icebreak_model::chat::Profile;
use icebreak_rune_kit::{
    fonts,
    look::{Look, rgb, type_},
    widgets::{avatar, with_presence},
    window::Window,
};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces5;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

use super::{members::tag_chip, profile_actions::enlarge};

/// The room at a profile's sides.
pub(super) const PAD: f32 = 16.0;
/// The ring of the card's ground around the avatar.
const RING: f32 = 6.0;
const NAME: rune::TextStyle = rune::TextStyle::new(20.0, 700.0);

/// The banner, with the avatar over its lower edge on a ring of the card's
/// ground, `beside` it what they say they're up to, and `over` the banner's
/// corner its buttons.
pub(super) fn top(
    w: &Window,
    look: &Look,
    profile: &Profile,
    (banner, side): (f32, f32),
    beside: Option<El>,
    over: Option<El>,
) -> El {
    let picture = w
        .banner(profile.banner.as_deref(), banner)
        .unwrap_or_else(|| {
            el().w_full().h(banner).fill(w.banner_ground(
                profile.theme,
                profile.accent,
                profile.avatar.as_deref(),
            ))
        });
    let ring = side + 2.0 * RING;
    let mut picture_of = avatar(
        w,
        profile.avatar.as_deref(),
        &profile.name,
        side,
        None,
        look.sidebar,
    );
    // The decoration goes over the avatar, and the presence over both.
    let decoration = profile.decoration.as_deref();
    if let Some(art) = w.icon(
        decoration.filter(|_| w.prefs.decorations()),
        side * 1.2,
        0.0,
    ) {
        picture_of = picture_of.child(
            art.key("profile/decoration")
                .absolute(-side * 0.1, -side * 0.1),
        );
    }
    let face = row()
        .key("profile/avatar")
        .role("button")
        .label(tr("View Full Profile"))
        .focusable(true)
        .size(ring, ring)
        .center()
        .radius(ring / 2.0)
        .fill(look.sidebar)
        .on_press(|w: &mut Window| enlarge(w, None))
        .child(with_presence(
            picture_of,
            look,
            side,
            profile.presence,
            look.sidebar,
        ));
    let mut top = el()
        .w_full()
        .h(banner + side / 2.0 + RING + 6.0)
        .child(el().w_full().h(banner).absolute(0.0, 0.0).child(picture))
        .child(
            el().absolute(PAD - RING, banner - side / 2.0 - RING)
                .child(face),
        );
    if let Some(beside) = beside {
        let left = PAD + side + RING + 4.0;
        top = top.child(
            row()
                .pin(Some(left), Some(banner + 6.0), Some(12.0), None)
                .child(beside),
        );
    }
    if let Some(over) = over {
        top = top.child(row().pin(None, Some(10.0), Some(10.0), None).child(over));
    }
    top
}

/// The name, the username with the pronouns, the server tag and the badges.
/// The name is in the style they gave it. On the card a click on it opens
/// the full profile.
pub(super) fn names(w: &Window, look: &Look, profile: &Profile, opens: bool) -> El {
    let style = profile.style.as_ref().filter(|_| w.prefs.name_styles());
    let mut label = fonts::name_text(style.map_or(11, |style| style.font), &profile.name, NAME)
        .color(look.text)
        .wrap()
        .shrink()
        .min_w(0.0);
    if let Some(style) = style {
        label = look.styled(label, style.colors(), look.sidebar);
    }
    let mut name = row().child(label);
    if opens {
        name = name
            .key("profile/name")
            .role("button")
            .label(&profile.name)
            .focusable(true)
            .on_press(|w: &mut Window| enlarge(w, None));
    }
    let mut names = col().w_full().gap(4.0).child(name.max_w_full());
    let said: Vec<&str> = [&profile.handle, &profile.pronouns]
        .into_iter()
        .map(String::as_str)
        .filter(|words| !words.is_empty())
        .collect();
    let tag = profile
        .tag
        .as_ref()
        .filter(|_| w.prefs.server_tags())
        .map(|tag| tag_chip(w, tag));
    if !said.is_empty() || tag.is_some() {
        names = names.child(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .flex_wrap()
                .children((!said.is_empty()).then(|| {
                    text(said.join(" \u{2022} "))
                        .font(type_::MENU)
                        .color(look.secondary)
                        .wrap()
                }))
                .children(tag),
        );
    }
    if !profile.badges.is_empty() {
        let mut badges = row().gap(4.0).flex_wrap();
        for badge in &profile.badges {
            // Its place is kept while its picture comes.
            let picture = w
                .icon(Some(&badge.icon), 20.0, 4.0)
                .unwrap_or_else(|| el().size(20.0, 20.0));
            badges = badges.child(picture.label(&badge.description).help(&badge.description));
        }
        names = names.child(badges);
    }
    names
}

/// The roles as chips, as many to a line as fit.
pub(super) fn roles(w: &Window, look: &Look, profile: &Profile) -> Option<El> {
    if profile.roles.is_empty() || profile.private {
        return None;
    }
    let mut chips = row().w_full().gap(4.0).flex_wrap();
    for role in &profile.roles {
        let chip = row()
            .h(24.0)
            .max_w_full()
            .px(8.0)
            .gap(6.0)
            .items_center()
            .radius(6.0)
            .fill(look.raised)
            .child(
                el().size(10.0, 10.0)
                    .radius(5.0)
                    .fill(role.color.map_or(look.muted, rgb)),
            )
            .child(
                text(&role.name)
                    .font(type_::SMALL)
                    .color(look.text)
                    .truncate()
                    .shrink()
                    .min_w(0.0),
            );
        chips = chips.child(w.plugin_role_line(chip, &role.id));
    }
    Some(chips)
}
