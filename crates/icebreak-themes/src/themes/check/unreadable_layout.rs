use super::*;

/// Text on the grounds a layout sets: bubbles and cards. Each pair under
/// 4.5:1 is a sentence naming its place.
pub fn unreadable_layout(variant: &Resolved) -> Vec<String> {
    let layout = &variant.layout;
    let colours = |set: Option<u32>, token: &str| match set {
        Some(colour) => Some(vec![colour]),
        None => shown_colours(variant, token),
    };
    let paints = |set: Option<&Paint>, token: &str| match set {
        Some(paint) => Some(paint.colours()),
        None => shown_colours(variant, token),
    };
    // (text's name, its colours, ground's name, its colours)
    type Pair<'a> = (&'a str, Option<Vec<u32>>, &'a str, Option<Vec<u32>>);
    let mut pairs: Vec<Pair<'_>> = Vec::new();
    // Only a theme that lays messages out on these grounds, or sets one,
    // is held to them.
    let bubbles = layout.messages == Some(super::super::layout::MessageStyle::Bubbles);
    if bubbles || layout.bubbles.own.is_some() || layout.bubbles.own_text.is_some() {
        // Unset, the text on your own bubbles is `on-accent` on the accent,
        // and `text` on a ground the theme sets.
        let own_ink = if layout.bubbles.own.is_some() {
            "text"
        } else {
            "on-accent"
        };
        pairs.push((
            if layout.bubbles.own_text.is_some() {
                "layout.bubbles.own_text"
            } else {
                own_ink
            },
            colours(layout.bubbles.own_text, own_ink),
            if layout.bubbles.own.is_some() {
                "layout.bubbles.own"
            } else {
                "accent"
            },
            paints(layout.bubbles.own.as_ref(), "accent"),
        ));
    }
    if bubbles || layout.bubbles.other.is_some() {
        pairs.push((
            "text",
            shown_colours(variant, "text"),
            if layout.bubbles.other.is_some() {
                "layout.bubbles.other"
            } else {
                "raised"
            },
            paints(layout.bubbles.other.as_ref(), "raised"),
        ));
    }
    // A drawn gel lays its gloss and glow where text can be: the band
    // reaches the text's first line, past the bubble's top padding, and the
    // glow its last, over the bottom padding. Each is laid at the most it
    // lays there, on every bubble, over each ground colour.
    let (_, pad) = layout.bubbles.padding.unwrap_or(BUBBLE_PADDING);
    let own_text_name = if layout.bubbles.own_text.is_some() {
        "layout.bubbles.own_text"
    } else if layout.bubbles.own.is_some() {
        "text"
    } else {
        "on-accent"
    };
    let own_ink = colours(
        layout.bubbles.own_text,
        if layout.bubbles.own.is_some() {
            "text"
        } else {
            "on-accent"
        },
    );
    let sides = [
        (
            &layout.bubbles.own_gel,
            ["layout.bubbles.own.gloss", "layout.bubbles.own.glow"],
            own_text_name,
            own_ink,
            paints(layout.bubbles.own.as_ref(), "accent"),
        ),
        (
            &layout.bubbles.other_gel,
            ["layout.bubbles.other.gloss", "layout.bubbles.other.glow"],
            "text",
            shown_colours(variant, "text"),
            paints(layout.bubbles.other.as_ref(), "raised"),
        ),
    ];
    for (gel, [gloss_name, glow_name], ink_name, ink, grounds) in sides {
        let Some(grounds) = grounds else { continue };
        let laid = |colour: u32, alpha: f32| {
            Some(
                grounds
                    .iter()
                    .map(|ground| over_at(colour, alpha, *ground))
                    .collect(),
            )
        };
        let gloss = gel
            .gloss
            .map(|gloss| (gloss_name, gloss.colour, gloss.alpha_below(pad)));
        let glow = gel
            .glow
            .map(|glow| (glow_name, glow.colour, glow.alpha_above(pad)));
        for (name, colour, alpha) in [gloss, glow].into_iter().flatten() {
            if alpha > 0.0 {
                // The alpha already holds the colour's own.
                pairs.push((
                    ink_name,
                    ink.clone(),
                    name,
                    laid(colour | 0xff00_0000, alpha),
                ));
            }
        }
    }
    if let Some(ground) = layout.cards.ground {
        pairs.push((
            "text",
            shown_colours(variant, "text"),
            "layout.cards.ground",
            Some(vec![ground]),
        ));
    }
    // A translucent ground lies over the surface under it.
    let laid = |grounds: Vec<u32>, under: &str| -> Option<Vec<u32>> {
        let unders = shown_colours(variant, under)?;
        Some(
            grounds
                .iter()
                .flat_map(|ground| unders.iter().map(move |under| laid_over(*ground, *under)))
                .collect(),
        )
    };
    // A card tab's words, on its own ground.
    if let Some(tab) = &layout.cards.tab
        && let Some(ground) = tab.ground
    {
        pairs.push((
            "layout.cards.tab.colour",
            colours(tab.colour, "text"),
            "layout.cards.tab.ground",
            Some(vec![ground]),
        ));
    }
    // Framed surfaces' words on their grounds, and a section's on its bar.
    for (surface, stock) in [
        (super::super::package::Surface::Label, "sidebar"),
        (super::super::package::Surface::Header, "chat"),
        (super::super::package::Surface::CardSection, "raised"),
    ] {
        let Some(shape) = variant.shapes.get(&surface) else {
            continue;
        };
        let text = colours(shape.text, "text");
        let ground = match shape.ground.as_ref() {
            Some(paint) => laid(paint.colours(), stock),
            None => shown_colours(variant, stock),
        };
        let (text_name, ground_name) = match surface {
            super::super::package::Surface::Label => ("shape.label.text", "shape.label.ground"),
            super::super::package::Surface::Header => ("shape.header.text", "shape.header.ground"),
            _ => ("shape.card_section.text", "shape.card_section.ground"),
        };
        pairs.push((text_name, text.clone(), ground_name, ground.clone()));
        if let Some(bar) = &shape.bar {
            pairs.push((
                "shape.card_section.bar_text",
                shape.bar_text.map(|colour| vec![colour]).or(text),
                "shape.card_section.bar",
                ground.map(|grounds| {
                    bar.colours()
                        .iter()
                        .flat_map(|bar| grounds.iter().map(move |ground| laid_over(*bar, *ground)))
                        .collect()
                }),
            ));
        }
    }
    // Every text colour still reads on a striped row.
    if let Some(stripe) = variant
        .shapes
        .get(&super::super::package::Surface::Row)
        .and_then(|shape| shape.stripe)
    {
        pairs.push((
            "text",
            shown_colours(variant, "text"),
            "shape.row.stripe",
            laid(vec![stripe.colour], "chat"),
        ));
    }
    // A tree row's mention count, in the colour the theme names for it.
    if let Some(ink) = variant.chrome.counts.as_ref().and_then(|counts| counts.ink) {
        for ground in ["sidebar", "rail"] {
            pairs.push((
                "chrome.tree.counts.colour",
                shown_colours(variant, ink.name()),
                ground,
                shown_colours(variant, ground),
            ));
        }
    }
    let mut refused = Vec::new();
    for (text, fronts, ground, backs) in pairs {
        let (Some(fronts), Some(backs)) = (fronts, backs) else {
            continue;
        };
        let worst = fronts
            .iter()
            .flat_map(|front| backs.iter().map(move |back| contrast(*front, *back)))
            .fold(f64::INFINITY, f64::min);
        if worst < READABLE - 0.005 {
            refused.push(format!(
                "{text} on {ground} contrasts {worst:.1}:1, under {READABLE:.1}:1; text has to stay readable"
            ));
        }
    }
    refused
}

/// `colour`'s red, green and blue at `alpha` (times its own alpha) over an
/// opaque `back`.
pub(super) fn over_at(colour: u32, alpha: f32, back: u32) -> u32 {
    let alpha = f64::from(alpha) * f64::from(colour >> 24) / 255.0;
    let mix = |shift: u32| {
        let front = f64::from((colour >> shift) & 0xff);
        let behind = f64::from((back >> shift) & 0xff);
        ((front * alpha + behind * (1.0 - alpha)).round() as u32).min(255) << shift
    };
    0xff00_0000 | mix(16) | mix(8) | mix(0)
}

/// `top` laid over the opaque `under`, by its alpha, as an opaque colour.
pub(super) fn laid_over(top: u32, under: u32) -> u32 {
    let alpha = f64::from(top >> 24) / 255.0;
    let mix = |shift: u32| {
        let (a, b) = (
            f64::from((top >> shift) & 0xff),
            f64::from((under >> shift) & 0xff),
        );
        ((a * alpha + b * (1.0 - alpha)).round() as u32) << shift
    };
    0xff00_0000 | mix(16) | mix(8) | mix(0)
}

/// How much two colours contrast, from 1 to 21, as WCAG measures it; a
/// translucent foreground is laid over the background first.
pub fn contrast(foreground: u32, background: u32) -> f64 {
    let channel = |colour: u32, shift: u32| f64::from((colour >> shift) & 0xff) / 255.0;
    let alpha = f64::from(foreground >> 24) / 255.0;
    let back = [16, 8, 0].map(|shift| channel(background, shift));
    let front = [16, 8, 0].map(|shift| channel(foreground, shift));
    let mixed = [0, 1, 2].map(|index| front[index] * alpha + back[index] * (1.0 - alpha));
    let (one, two) = (relative_luminance(mixed), relative_luminance(back));
    (one.max(two) + 0.05) / (one.min(two) + 0.05)
}

pub(super) fn relative_luminance(rgb: [f64; 3]) -> f64 {
    let linear = |value: f64| {
        if value <= 0.039_28 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
}

/// Checks one file by what its name says it is.
pub fn check_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match extension.as_str() {
        "ttf" | "otf" => check_font(bytes),
        "png" | "jpg" | "jpeg" | "webp" => check_image(bytes),
        "svg" => check_svg(bytes),
        "wav" | "ogg" | "opus" | "mp3" => media::decode_sound(path, bytes).map(|_| ()),
        _ => Err("isn't a kind of file a theme holds: fonts are .ttf or .otf, pictures .png, .jpg, .webp or .svg, sounds .wav, .ogg, .opus or .mp3".into()),
    }
}

/// A font is parsed in full before anything draws with it: its tables, its
/// name, and a glyph for a letter. A parser that panics on a hostile file is
/// caught, and the file refused.
pub fn check_font(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_FONT_BYTES {
        return Err("a font is at most 4 MiB".into());
    }
    let parsed = std::panic::catch_unwind(|| {
        let face = ttf_parser::Face::parse(bytes, 0)
            .map_err(|error| format!("isn't a font Icebreak reads ({error})"))?;
        if face.number_of_glyphs() == 0 {
            return Err("holds no glyphs".to_owned());
        }
        let named = face
            .names()
            .into_iter()
            .any(|name| name.name_id == ttf_parser::name_id::FAMILY && name.to_string().is_some());
        if !named {
            return Err("has no family name".to_owned());
        }
        if face.glyph_index('a').is_none() && face.glyph_index('A').is_none() {
            return Err("has no Latin letters to draw text with".to_owned());
        }
        Ok(face.names().into_iter().count())
    });
    match parsed {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(error)) => Err(error),
        Err(_) => Err("isn't a font Icebreak reads".into()),
    }
}

/// A picture is PNG, JPEG or WebP, no larger than [`MAX_IMAGE_SIDE`] on a
/// side, and decodes whole.
pub fn check_image(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err("a picture is at most 2 MiB".into());
    }
    let format =
        image::guess_format(bytes).map_err(|_| "isn't a picture Icebreak reads".to_owned())?;
    if !matches!(
        format,
        image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
    ) {
        return Err("is a picture Icebreak doesn't take: use PNG, JPEG or WebP".into());
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    reader.decode().map(|_| ()).map_err(|error| match error {
        image::ImageError::Limits(_) => format!(
            "is too large to decode: at most {MAX_IMAGE_SIDE} pixels on a side, and 8 bits a channel for the largest pictures"
        ),
        _ => "doesn't decode".into(),
    })
}

/// Elements an SVG may not hold: anything that runs, embeds another document
/// or animates.
pub(super) const SVG_REFUSED: [&str; 9] = [
    "script",
    "foreignObject",
    "iframe",
    "embed",
    "object",
    "animate",
    "set",
    "animateTransform",
    "animateMotion",
];

/// An SVG is read as XML and refused if it holds a script, an event handler,
/// another document, or a reference to anything outside itself; then it has
/// to render.
pub fn check_svg(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err("a picture is at most 2 MiB".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "isn't UTF-8 text".to_owned())?;
    if text.contains("<!ENTITY") || text.contains("<!DOCTYPE") {
        return Err("declares entities or a doctype, which an SVG in a theme can't".into());
    }
    let options = resvg::usvg::roxmltree::ParsingOptions {
        allow_dtd: false,
        ..Default::default()
    };
    let document = resvg::usvg::roxmltree::Document::parse_with_options(text, options)
        .map_err(|error| format!("isn't an SVG Icebreak reads ({error})"))?;
    for node in document.descendants().filter(|node| node.is_element()) {
        let name = node.tag_name().name();
        if SVG_REFUSED.contains(&name) {
            return Err(format!("holds <{name}>, which an SVG in a theme can't"));
        }
        for attribute in node.attributes() {
            let key = attribute.name();
            let value = attribute.value().trim();
            if key.to_ascii_lowercase().starts_with("on") {
                return Err(format!(
                    "has an event handler ({key}), which an SVG in a theme can't"
                ));
            }
            if key == "href" && !value.starts_with('#') {
                return Err(format!(
                    "links to \"{}\": an SVG in a theme only refers to itself",
                    value.chars().take(40).collect::<String>()
                ));
            }
            if (key == "style" || name == "style") && outside_reference(value) {
                return Err("its style reaches outside the file".into());
            }
            if outside_reference(value) && value.contains("url(") {
                return Err(format!("{key} reaches outside the file"));
            }
        }
        if name == "style"
            && let Some(css) = node.text()
            && outside_reference(css)
        {
            return Err("its style reaches outside the file".into());
        }
    }
    resvg::usvg::Tree::from_data(
        bytes,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )
    .map(|_| ())
    .map_err(|error| format!("doesn't render ({error})"))
}

/// Whether CSS or an attribute refers to something that isn't in the file:
/// an import, or a `url()` that isn't a `#fragment`.
pub(super) fn outside_reference(text: &str) -> bool {
    if text.contains("@import") {
        return true;
    }
    let mut rest = text;
    while let Some(start) = rest.find("url(") {
        let after = rest[start + 4..]
            .trim_start()
            .trim_start_matches(['"', '\'']);
        if !after.starts_with('#') {
            return true;
        }
        rest = &rest[start + 4..];
    }
    false
}
