//! Member artwork. Request stills for the visible rows and the moving
//! versions only for the row under the pointer.
use super::{ChatMember, El, Window, el, rgb, row, text, type_};
use icebreak_model::chat::Nameplate;
use icebreak_rune_kit::pictures::image_fit;
use rune::{Color, SurfaceFit};

#[derive(Clone, Copy)]
pub(super) struct RowPrefs {
    pub(super) decorations: bool,
    pub(super) nameplates: bool,
    pub(super) moving_cosmetics: bool,
    pub(super) name_styles: bool,
    pub(super) name_colours: bool,
    pub(super) server_tags: bool,
    pub(super) boost_gems: bool,
    pub(super) now_ms: u64,
}

impl RowPrefs {
    pub(super) fn read(w: &Window) -> Self {
        Self {
            decorations: w.prefs.decorations(),
            nameplates: w.prefs.nameplates(),
            moving_cosmetics: w.prefs.flag("moving_cosmetics", true),
            name_styles: w.prefs.name_styles(),
            name_colours: w.prefs.flag("name_colours", true),
            server_tags: w.prefs.server_tags(),
            boost_gems: w.prefs.boost_gems(),
            now_ms: icebreak_text::clock::now_ms(),
        }
    }
}

pub(super) fn urls(
    member: &ChatMember,
    decorations: bool,
    nameplates: bool,
    server_tags: bool,
) -> impl Iterator<Item = &str> {
    [
        member.avatar.as_deref(),
        member.role_icon.as_deref(),
        member.group_icon.as_deref(),
        member.decoration.as_deref().filter(|_| decorations),
        member
            .nameplate
            .as_ref()
            .filter(|_| nameplates)
            .map(|p| p.picture.as_ref()),
        member
            .tag
            .as_ref()
            .filter(|_| server_tags)
            .and_then(|tag| tag.badge.as_deref()),
    ]
    .into_iter()
    .flatten()
}

fn animated(address: &str) -> Option<String> {
    let base = address.strip_suffix("/static")?;
    base.contains("/collectibles-shop/")
        .then(|| format!("{base}/animated"))
}

fn picture(w: &Window, address: &str, moving: bool) -> Option<(El, f32)> {
    let images = &w.client.state().pictures;
    let active = moving.then(|| animated(address)).flatten();
    let source = active
        .as_deref()
        .and_then(|key| images.get(key))
        .or_else(|| images.get(address))?;
    let aspect = source.width as f32 / source.height.max(1) as f32;
    Some((image_fit(source, SurfaceFit::Fill)?, aspect))
}

/// `item`, `height` tall on `ground`, over `plate`: its palette's wash and
/// its picture at the right end, dimmed enough to keep the words readable.
pub fn plate(
    w: &Window,
    plate: &Nameplate,
    mut item: El,
    height: f32,
    ground: Color,
    moving: bool,
) -> El {
    if let Some([dark, light]) = plate.colors {
        let tint = rgb(if w.look.chat.luminance() < 0.5 {
            dark
        } else {
            light
        });
        item = item.linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [(0., tint.alpha(0.06)), (1., tint.alpha(0.52))],
        );
    }
    if let Some((art, aspect)) = picture(w, &plate.picture, moving) {
        // Keep text readable even on a bright full-width collectible.
        item = item.child(
            row()
                .key("member/plate")
                .absolute(0., 0.)
                .w_full()
                .h(height)
                .justify_end()
                .child(art.size(height * aspect, height).radius(6.))
                .child(
                    el().absolute(0., 0.)
                        .w_full()
                        .h(height)
                        .radius(6.)
                        .linear_gradient(
                            std::f32::consts::FRAC_PI_2,
                            [
                                (0., ground.alpha(0.7)),
                                (0.66, ground.alpha(0.8)),
                                (1., ground.alpha(0.35)),
                            ],
                        ),
                ),
        );
    }
    item
}

pub(super) fn adorn(
    w: &Window,
    member: &ChatMember,
    mut item: El,
    mut face: El,
    prefs: RowPrefs,
) -> (El, El) {
    let plate = member.nameplate.as_ref().filter(|_| prefs.nameplates);
    let frame = member.decoration.as_ref().filter(|_| prefs.decorations);
    let animate = (plate.is_some() || frame.is_some()) && prefs.moving_cosmetics;
    let moving = animate
        && (w.roster.pointed.as_deref() == Some(&member.id)
            || w.client
                .state()
                .profile
                .as_ref()
                .is_some_and(|p| p.profile.id == member.id));
    if let Some(plate) = plate {
        let ground = if w.compact() {
            w.look.sidebar
        } else {
            w.look.chat
        };
        item = self::plate(w, plate, item, 40., ground, moving);
    }
    if let Some(url) = frame
        && let Some((art, _)) = picture(w, url, moving)
    {
        face = face.child(
            art.key("member/decoration")
                .absolute(-4., -4.)
                .size(40., 40.),
        );
    }
    if animate {
        let id = member.id.clone();
        let stills = [frame.cloned(), plate.map(|plate| plate.picture.clone())];
        item = item.on_hover_change(move |w: &mut Window, over, _| {
            if over {
                w.roster.pointed = Some(id.clone());
                let moving = stills.each_ref().map(|s| s.as_deref().and_then(animated));
                let urls = w.missing(moving.iter().filter_map(Option::as_deref));
                w.load(urls);
            } else if w.roster.pointed.as_ref() == Some(&id) {
                w.roster.pointed = None;
            }
        });
    }
    (item, face)
}

pub(super) fn badges(w: &Window, member: &ChatMember, mut name: El, prefs: RowPrefs) -> El {
    let look = &w.look;
    if let Some(icon) = w.icon(member.role_icon.as_deref(), 16., 2.) {
        name = name.child(icon.key("member/role"));
    }
    if let Some(tag) = member.tag.as_ref().filter(|_| prefs.server_tags) {
        name = name.child(tag_chip(w, tag).key("member/tag"));
    }
    if member
        .timed_out_until
        .is_some_and(|until| until > prefs.now_ms)
    {
        name = name.child(
            rune::icon(&super::icons::CLOCK, 14.)
                .key("member/timeout")
                .color(look.danger)
                .help(icebreak_text::i18n::tr("Timed out")),
        );
    }
    if member.bot {
        name = name.child(
            el().key("member/app")
                .px(4.)
                .h(16.)
                .radius(4.)
                .center()
                .fill(look.accent)
                .child(
                    text(icebreak_text::i18n::tr("APP"))
                        .font(rune::TextStyle::new(10., 700.))
                        .color(look.on_accent),
                ),
        );
    }
    name
}

/// Discord supplies up to five evenly spaced stops. Role gradients win.
pub fn styled(label: El, colors: &[u32]) -> El {
    match colors {
        [] => label,
        [only] => label.color(rgb(*only)),
        _ => {
            let mut stops = [(0., rgb(0)); 5];
            let n = colors.len().min(stops.len());
            for (i, &color) in colors.iter().take(n).enumerate() {
                stops[i] = (i as f32 / (n - 1) as f32, rgb(color));
            }
            label.text_gradient(rune::Gradient::linear_deg(90., &stops[..n]))
        }
    }
}

pub fn tag_chip(w: &Window, tag: &icebreak_model::chat::ServerTag) -> El {
    row()
        .h(16.)
        .px(4.)
        .radius(4.)
        .items_center()
        .gap(3.)
        .fill(w.look.active)
        .children(w.icon(tag.badge.as_deref(), 12., 2.))
        .child(
            text(tag.text.as_ref())
                .font(type_::SMALL)
                .color(w.look.text),
        )
}
