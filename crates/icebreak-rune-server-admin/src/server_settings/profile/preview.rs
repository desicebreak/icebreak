//! The card of a server as an invite shows it, from the draft, and Private
//! Profile with the card those outside the server see instead.

use icebreak_app_state::{
    ProfileInput, ProfilePage, ServerSettings, network_id,
    state::{emoji_card::grouped, server_settings::audit_log::DISCORD_EPOCH},
};
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{Color, El, col, el, row, text};

use super::{picture_box, send};
use icebreak_rune_kit::{
    form,
    look::{Look, rgb, type_},
    widgets::{server_corner, server_letters},
    window::Window,
};

/// The card's width.
pub(super) const WIDTH: f32 = 340.0;
/// Its banner's height, and its icon's side with the edge round it.
const BANNER: f32 = 128.0;
const ICON: f32 = 72.0;
const EDGE: f32 = 4.0;

/// A banner's ground: its colour, lit from under its middle as Discord's
/// is, or a plain one while none was chosen.
pub(super) fn ground(look: &Look, color: Option<u32>) -> El {
    match color {
        Some(color) => {
            let color = rgb(color);
            el().fill(color)
                .gradient(color, color.mix(rgb(0xffffff), 0.35))
        }
        None => el().fill(look.raised),
    }
}

/// The server as an invite shows it, with what's drafted.
pub(super) fn card(w: &Window, core: &ServerSettings, page: &ProfilePage) -> El {
    let look = &w.look;
    let (url, new) = page.icon();
    let icon = picture_box(w, url, new, ICON, ICON, server_corner(ICON))
        .unwrap_or_else(|| server_letters(look, &page.name, ICON));
    let count = |count: u64, words: &str, dot: Color| {
        row()
            .gap(5.0)
            .items_center()
            .child(el().size(8.0, 8.0).radius(4.0).fill(dot))
            .child(small(look, &format!("{} {words}", grouped(count))))
    };
    let known = &page.original;
    let members = if known.members == 1 {
        tr("Member")
    } else {
        tr("Members")
    };
    let mut words = col()
        .w_full()
        .gap(4.0)
        .child(
            text(page.name.trim().to_owned())
                .font(type_::TITLE)
                .color(look.text)
                .w_full()
                .wrap(),
        )
        .child(
            row()
                .gap(12.0)
                .child(count(known.online, tr("Online"), rgb(0x23a55a)))
                .child(count(known.members, members, look.muted)),
        );
    let made = network_id(&core.server)
        .parse::<u64>()
        .map(|id| clock::month(((id >> 22) + DISCORD_EPOCH) / 1000));
    if let Ok(month) = made {
        words = words.child(small(look, &i18n::fill(tr("Est. {}"), &[&month])));
    }
    let traits = page.written_traits().map(|known| {
        let words = match &known.emoji {
            Some(emoji) => format!("{emoji} {}", known.label),
            None => known.label,
        };
        row()
            .max_w_full()
            .h(24.0)
            .px(8.0)
            .items_center()
            .radius(6.0)
            .fill(look.raised)
            .child(
                text(words)
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .truncate(),
            )
    });
    let traits: Vec<El> = traits.collect();
    if !traits.is_empty() {
        words = words.child(row().w_full().pt(6.0).gap(6.0).flex_wrap().children(traits));
    }
    let description = page.description.trim();
    if !description.is_empty() {
        words = words.child(el().w_full().pt(6.0).child(small(look, description)));
    }
    frame(look, page.banner, icon, words).key("server-settings/preview")
}

fn small(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::MENU)
        .color(look.secondary)
        .wrap()
}

/// A card: the banner, the icon over its foot, and `words`.
fn frame(look: &Look, banner: Option<u32>, icon: El, words: El) -> El {
    let side = ICON + 2.0 * EDGE;
    let top = BANNER - side * 0.55;
    col()
        .w_full()
        .radius(12.0)
        .clip_rounded(12.0)
        .border(1.0, look.line)
        .fill(look.panel)
        .child(
            el().w_full()
                .h(top + side)
                .child(ground(look, banner).absolute(0.0, 0.0).w_full().h(BANNER))
                .child(
                    el().absolute(16.0 - EDGE, top)
                        .size(side, side)
                        .center()
                        .radius(server_corner(side))
                        .fill(look.panel)
                        .child(icon),
                ),
        )
        .child(col().w_full().px(16.0).pt(8.0).pb(16.0).child(words))
}

/// Private Profile's switch, with what anyone without an invite then sees.
pub(super) fn private(w: &Window, page: &ProfilePage, width: f32, ready: bool) -> El {
    /// The narrowest both fit side by side.
    const BESIDE: f32 = 460.0;
    let look = &w.look;
    let mut switch = row()
        .key("server-settings/private")
        .role("switch")
        .label(tr("Private Profile"))
        .focusable(ready)
        .w_full()
        .gap(12.0)
        .items_center()
        .child(form::heading(look, tr("Private Profile")).grow(1.0))
        .child(form::track(look, page.private));
    if ready {
        switch = switch.on_press(|w: &mut Window| send(w, ProfileInput::TogglePrivate));
    }
    let words = col().gap(8.0).child(switch).child(form::note(
        look,
        tr(
            "When enabled, only server members can view profile content. Non-members won't be able to see this content unless they have an invite.",
        ),
    ));
    if !page.private {
        return words.w_full();
    }
    let icon = el()
        .size(ICON, ICON)
        .radius(server_corner(ICON))
        .fill(look.rail)
        .center()
        .child(text("?").font(type_::HERO).color(look.text));
    let hidden = frame(
        look,
        page.banner,
        icon,
        col()
            .w_full()
            .gap(4.0)
            .child(
                text(tr("Private Server"))
                    .font(type_::TITLE)
                    .color(look.text),
            )
            .child(small(
                look,
                tr("The server has limited who can see this profile."),
            )),
    )
    .key("server-settings/private-preview");
    if width < BESIDE {
        return col().w_full().gap(16.0).child(words.w_full()).child(hidden);
    }
    row()
        .w_full()
        .gap(24.0)
        .items_start()
        .child(words.grow(1.0).flex_basis(0.0).min_w(0.0))
        .child(col().w(240.0).child(hidden))
}
