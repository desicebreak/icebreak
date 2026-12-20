use super::*;

/// The colours the window's `Theme` holds that the creator sets: all but
/// the protected red.
pub const BASE_TOKENS: [&str; 34] = [
    "rail",
    "sidebar",
    "panel",
    "chat",
    "stage",
    "raised",
    "field",
    "sunken",
    "hover",
    "active",
    "row-hover",
    "line",
    "edge",
    "outline",
    "outline-chat",
    "outline-field",
    "text",
    "secondary",
    "muted",
    "faint",
    "accent",
    "accent-hover",
    "on-accent",
    "accent-soft",
    "live",
    "loud",
    "link",
    "button-default",
    "button-default-hover",
    "overlay",
    "shimmer",
    "reply-spine",
    "tooltip",
    "avatar",
];

/// Whether a spec makes a dark theme.
pub fn is_dark(spec: &Spec) -> bool {
    spec.background != Background::Light
}

/// `hover` and `row-hover` are washes laid over whatever the row sits on, a
/// ground or a picture, never a ground of their own: white on dark themes,
/// black on light, at these alphas out of 255 (about 8% and 6%; 6% and 4%).
pub(super) const HOVER: u32 = 0x14;

pub(super) const ROW_HOVER: u32 = 0x0f;

pub(super) const HOVER_LIGHT: u32 = 0x0f;

pub(super) const ROW_HOVER_LIGHT: u32 = 0x0a;

/// The washes that light a row under the pointer.
pub(super) const WASHES: [&str; 2] = ["hover", "row-hover"];

/// The grounds and inks of a spec, before any is nudged: each ground a step
/// of lightness in the ground's hue, as Yap's own steps go.
pub(super) fn ramp(spec: &Spec) -> Vec<(&'static str, u32)> {
    let dark = is_dark(spec);
    let [_, ground_chroma, ground_hue] = lch(spec.ground);
    let tint = ground_chroma.min(if dark { 0.03 } else { 0.022 });
    let ground = |lightness: f64, scale: f64| from_lch([lightness, tint * scale, ground_hue]);
    let ink = |lightness: f64| from_lch([lightness, tint * 0.35, ground_hue]);
    let accent = spec.accent & 0xff_ffff;
    let [accent_lightness, accent_chroma, accent_hue] = lch(accent);
    let alpha = |colour: u32, alpha: u32| (alpha << 24) | (colour & 0xff_ffff);
    let colours: Vec<(&'static str, u32)> = if dark {
        let line = ground(0.32, 0.9);
        vec![
            ("rail", ground(0.175, 1.0)),
            ("sidebar", ground(0.2, 1.0)),
            ("panel", ground(0.18, 1.0)),
            ("chat", ground(0.235, 1.0)),
            ("stage", ground(0.235, 1.0)),
            ("raised", ground(0.27, 0.95)),
            ("field", ground(0.285, 0.9)),
            ("sunken", ground(0.15, 1.0)),
            ("hover", alpha(0xffffff, HOVER)),
            ("active", ground(0.305, 0.9)),
            ("row-hover", alpha(0xffffff, ROW_HOVER)),
            ("line", line),
            ("edge", ground(0.13, 1.0)),
            ("outline", line),
            ("outline-chat", line),
            ("outline-field", line),
            ("text", ink(0.955)),
            ("secondary", ink(0.82)),
            ("muted", ink(0.7)),
            ("faint", ink(0.5)),
            ("accent", accent),
            (
                "accent-hover",
                from_lch([
                    (accent_lightness + 0.06).min(0.97),
                    accent_chroma,
                    accent_hue,
                ]),
            ),
            ("on-accent", 0),
            ("accent-soft", alpha(accent, 0x26)),
            ("live", 0x3ecf7e),
            ("loud", 0xff8c42),
            ("link", from_lch([0.74, 0.13, 250.0])),
            ("button-default", ground(0.335, 0.8)),
            ("button-default-hover", ground(0.37, 0.8)),
            ("overlay", 0xffffff),
            ("shimmer", 0x10ff_ffff),
            ("reply-spine", ground(0.44, 0.6)),
            ("tooltip", ground(0.13, 1.0)),
            ("avatar", from_lch([0.58, 0.03, ground_hue])),
        ]
    } else {
        let line = ground(0.87, 1.0);
        vec![
            ("rail", ground(0.915, 1.0)),
            ("sidebar", ground(0.948, 0.9)),
            ("panel", ground(0.93, 1.0)),
            ("chat", ground(0.985, 0.4)),
            ("stage", ground(0.985, 0.4)),
            ("raised", ground(0.995, 0.25)),
            ("field", ground(0.93, 0.9)),
            ("sunken", ground(0.895, 1.0)),
            ("hover", alpha(0x000000, HOVER_LIGHT)),
            ("active", ground(0.895, 1.0)),
            ("row-hover", alpha(0x000000, ROW_HOVER_LIGHT)),
            ("line", line),
            ("edge", ground(0.84, 1.0)),
            ("outline", line),
            ("outline-chat", line),
            ("outline-field", ground(0.82, 1.0)),
            ("text", ink(0.24)),
            ("secondary", ink(0.38)),
            ("muted", ink(0.48)),
            ("faint", ink(0.68)),
            ("accent", accent),
            (
                "accent-hover",
                from_lch([
                    (accent_lightness - 0.06).max(0.05),
                    accent_chroma,
                    accent_hue,
                ]),
            ),
            ("on-accent", 0),
            ("accent-soft", alpha(accent, 0x2e)),
            ("live", 0x1f9d55),
            ("loud", 0xd9622b),
            ("link", from_lch([0.52, 0.16, 255.0])),
            ("button-default", ground(0.89, 1.0)),
            ("button-default-hover", ground(0.86, 1.0)),
            ("overlay", 0x000000),
            ("shimmer", 0x66ff_ffff),
            ("reply-spine", ground(0.78, 1.0)),
            ("tooltip", ground(0.995, 0.25)),
            ("avatar", from_lch([0.62, 0.03, ground_hue])),
        ]
    };
    colours
        .into_iter()
        .map(|(token, colour)| {
            (
                token,
                if colour >> 24 == 0 {
                    opaque(colour)
                } else {
                    colour
                },
            )
        })
        .collect()
}

/// Derives a spec's every colour from its accent and ground.
pub fn derive(spec: &Spec) -> Derived {
    finish(spec, ramp(spec))
}

/// A spec's colours from a set the person may have fine-tuned (Appearance's
/// Advanced): the theme-only colours, the inks' contrast, and the picture's
/// dim worked out again from them.
pub fn finish(spec: &Spec, colours: Vec<(&'static str, u32)>) -> Derived {
    let dark = is_dark(spec);
    let mut derived = Derived {
        dark,
        base: if dark { "yap" } else { "catppuccin-latte" },
        colours,
        dim: f32::from(spec.dim.min(100)) / 100.0 * 0.85,
        glass_opacity: if dark { 0.55 } else { 0.62 },
    };
    let get = |derived: &Derived, token: &str| derived.colour(token).unwrap_or(0xff00_0000);
    let accent = get(&derived, "accent");
    // On the accent: white, or a dark ink in its hue, whichever reads.
    let [_, _, accent_hue] = lch(accent & 0xff_ffff);
    let dark_ink = from_lch([0.2, 0.03, accent_hue]);
    let on_accent = [0xffffff, dark_ink, 0x000000]
        .into_iter()
        .max_by(|one, two| {
            let score = |ink: u32| {
                let reads = worst(ink, &[accent, get(&derived, "accent-hover")]);
                // White when it reads: it's the brighter look on most accents.
                reads
                    + if ink == 0xffffff && reads >= TEXT {
                        2.0
                    } else {
                        0.0
                    }
            };
            score(*one).total_cmp(&score(*two))
        })
        .unwrap_or(0xffffff);
    derived.set("on-accent", opaque(on_accent));
    // The theme-only grounds, set to what they'd follow, so the checks and
    // the window agree on them.
    let raised = get(&derived, "raised");
    let field = get(&derived, "field");
    let panel = get(&derived, "panel");
    let sidebar = get(&derived, "sidebar");
    derived.set("menu", raised);
    derived.set("composer", field);
    derived.set("code", panel);
    derived.set("embed", sidebar);
    derived.set("account", panel);
    derived.set("actions", raised);
    let mut surfaces: Vec<u32> = ["sidebar", "panel", "chat", "field"]
        .iter()
        .map(|token| get(&derived, token))
        .collect();
    // A row under the pointer shows its wash over the ground it's on, and
    // its text has to read there too.
    let mut lit = Vec::new();
    for ground in ["sidebar", "panel", "chat", "field", "raised"] {
        for wash in WASHES {
            lit.push(washed(get(&derived, wash), get(&derived, ground)));
        }
    }
    surfaces.extend(lit);
    let mut under_text = surfaces.clone();
    under_text.extend(
        [
            "raised", "menu", "composer", "code", "embed", "account", "actions", "active",
            "tooltip",
        ]
        .iter()
        .map(|token| get(&derived, token)),
    );
    let lighter = dark;
    let text = nudge(get(&derived, "text"), &under_text, TEXT, lighter);
    derived.set("text", opaque(text));
    let mut under_quiet = surfaces.clone();
    under_quiet.push(get(&derived, "account"));
    for token in ["secondary", "muted"] {
        let ink = nudge(get(&derived, token), &under_quiet, TEXT, lighter);
        derived.set(token, opaque(ink));
    }
    let link = nudge(get(&derived, "link"), &surfaces, TEXT, lighter);
    derived.set("link", opaque(link));
    // The accent as text or an icon: the accent itself where it reads, a
    // little lighter or darker where it doesn't.
    let accent_text = nudge(accent & 0xff_ffff, &surfaces, TEXT, lighter);
    derived.set("accent-text", opaque(accent_text));
    // Faint stays faint, but never vanishes.
    let faint = nudge(
        get(&derived, "faint"),
        &[get(&derived, "sidebar")],
        2.6,
        lighter,
    );
    derived.set("faint", opaque(faint));
    keep_art_readable(spec, &mut derived);
    derived
}

/// The colour a picture's average shows as once dimmed.
pub(super) fn dimmed(mean: u32, dim: f32) -> u32 {
    let scale =
        |shift: u32| ((f32::from(((mean >> shift) & 0xff) as u8)) * (1.0 - dim)).round() as u32;
    0xff00_0000 | (scale(16) << 16) | (scale(8) << 8) | scale(0)
}

/// Mixes `under` and `over` as a glass pane does, `amount` of `over`.
pub(super) fn mix(under: u32, over: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let (under, over) = (
            ((under >> shift) & 0xff) as f32,
            ((over >> shift) & 0xff) as f32,
        );
        (under * (1.0 - amount) + over * amount).round() as u32
    };
    0xff00_0000 | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// A wash, `0xAARRGGBB`, laid over an opaque `under`, as the window draws it.
pub(super) fn washed(wash: u32, under: u32) -> u32 {
    mix(under, wash, (wash >> 24) as f32 / 255.0)
}

/// What the art under text averages to: `(mean of the art, dimmed)`, and the
/// art's own mean, if the theme has art.
pub fn art_mean(spec: &Spec) -> Option<u32> {
    match (&spec.picture, spec.background) {
        (Some(picture), Background::Picture) => Some(picture.mean),
        _ if spec.glass => Some(backdrop_mean(spec)),
        _ => None,
    }
}

/// Raises the picture's dim, and glass's cover, until text reads over the
/// art as `check::art` measures it.
pub(super) fn keep_art_readable(spec: &Spec, derived: &mut Derived) {
    let Some(mean) = art_mean(spec) else {
        return;
    };
    let picture = spec.background == Background::Picture && spec.picture.is_some();
    if !picture {
        // The backdrop is made to read; it isn't dimmed.
        derived.dim = 0.0;
    }
    let inks: Vec<(u32, f64)> = [("text", TEXT), ("secondary", HINT), ("muted", HINT)]
        .iter()
        .filter_map(|(token, needed)| Some((derived.colour(token)?, *needed)))
        .collect();
    let grounds: Vec<u32> = ["sidebar", "chat", "panel"]
        .iter()
        .filter_map(|token| derived.colour(token))
        .collect();
    let washes: Vec<u32> = WASHES
        .iter()
        .filter_map(|token| derived.colour(token))
        .collect();
    let reads = |derived: &Derived| {
        let art = dimmed(mean, derived.dim);
        let mut unders: Vec<u32> = if spec.glass {
            grounds
                .iter()
                .map(|ground| mix(art, *ground, derived.glass_opacity))
                .collect()
        } else {
            vec![art]
        };
        // A hovered row's wash lies over the art as well.
        let lit: Vec<u32> = unders
            .iter()
            .flat_map(|under| washes.iter().map(move |wash| washed(*wash, *under)))
            .collect();
        unders.extend(lit);
        inks.iter()
            .all(|(ink, needed)| worst(*ink, &unders) >= *needed)
    };
    for _ in 0..60 {
        if reads(derived) {
            return;
        }
        if picture && derived.dark && derived.dim < 0.95 {
            derived.dim = (derived.dim + 0.02).min(0.95);
        } else if derived.glass_opacity < 0.95 {
            derived.glass_opacity = (derived.glass_opacity + 0.02).min(0.95);
        } else {
            break;
        }
    }
}

/// The two colours of the backdrop glass shows without a picture.
pub(super) fn backdrop_colours(spec: &Spec) -> (u32, u32, u32) {
    let dark = is_dark(spec);
    let [_, chroma, hue] = lch(spec.accent & 0xff_ffff);
    let [_, _, ground_hue] = lch(spec.ground);
    let chroma = chroma.clamp(0.04, 0.12);
    if dark {
        (
            from_lch([0.2, 0.03, ground_hue]),
            from_lch([0.42, chroma, hue]),
            from_lch([0.34, chroma * 0.8, (hue + 45.0) % 360.0]),
        )
    } else {
        (
            from_lch([0.95, 0.015, ground_hue]),
            from_lch([0.86, chroma * 0.6, hue]),
            from_lch([0.9, chroma * 0.5, (hue + 45.0) % 360.0]),
        )
    }
}

pub(super) const BACKDROP_SIZE: (u32, u32) = (640, 400);

/// The backdrop as pixels: the ground, with two soft glows of the accent.
pub(super) fn backdrop_pixels(spec: &Spec) -> image::RgbImage {
    let (ground, one, two) = backdrop_colours(spec);
    let rgb = |colour: u32| [16, 8, 0].map(|shift| ((colour >> shift) & 0xff) as f32);
    let (ground, one, two) = (rgb(ground), rgb(one), rgb(two));
    let (width, height) = BACKDROP_SIZE;
    image::RgbImage::from_fn(width, height, |x, y| {
        let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
        let glow = |cx: f32, cy: f32, radius: f32| {
            let distance = ((u - cx).powi(2) + ((v - cy) * 0.62).powi(2)).sqrt() / radius;
            (1.0 - distance).clamp(0.0, 1.0).powf(1.6)
        };
        let (first, second) = (glow(0.18, 0.2, 0.75), glow(0.86, 0.85, 0.7));
        image::Rgb(std::array::from_fn(|channel| {
            let value = ground[channel]
                + (one[channel] - ground[channel]) * first
                + (two[channel] - ground[channel]) * second * (1.0 - first * 0.5);
            value.clamp(0.0, 255.0).round() as u8
        }))
    })
}

/// The backdrop as a JPEG for the theme's folder.
pub fn backdrop_jpeg(spec: &Spec) -> Vec<u8> {
    let mut bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92);
    backdrop_pixels(spec)
        .write_with_encoder(encoder)
        .expect("a JPEG encodes into memory");
    bytes
}

/// The backdrop's average, as the checks will sample its JPEG.
pub(super) fn backdrop_mean(spec: &Spec) -> u32 {
    let picture = image::DynamicImage::ImageRgb8(backdrop_pixels(spec));
    sample_mean(&picture)
}

/// The mean of a picture's 16 × 16 sample, as `check::art` reads it.
pub(super) fn sample_mean(picture: &image::DynamicImage) -> u32 {
    let small = picture.thumbnail_exact(16, 16).to_rgb8();
    let mut sum = [0.0f32; 3];
    for pixel in small.pixels() {
        for (total, value) in sum.iter_mut().zip(pixel.0) {
            *total += f32::from(value) / 255.0;
        }
    }
    let count = (small.width() * small.height()).max(1) as f32;
    let byte = |total: f32| ((total / count).clamp(0.0, 1.0) * 255.0).round() as u32;
    (byte(sum[0]) << 16) | (byte(sum[1]) << 8) | byte(sum[2])
}

// Pictures.

/// A picture made ready for a theme: re-encoded small enough to ship, its
/// colours read, and a thumbnail for the creator.
pub struct PreparedPicture {
    pub jpeg: Vec<u8>,
    pub picture: Picture,
    /// A suggested accent and ground from it.
    pub accent: u32,
    pub ground: u32,
    /// RGBA, about 480 pixels wide.
    pub thumbnail: image::RgbaImage,
}

/// The largest picture a creator theme keeps, on its long side.
pub(super) const PICTURE_SIDE: u32 = 1920;
