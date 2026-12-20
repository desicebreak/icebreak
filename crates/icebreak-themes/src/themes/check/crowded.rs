use super::*;

/// Reserves that leave a pane's content little room at the window's
/// smallest: about 480 pixels of height, and each pane's narrowest width.
pub(super) fn crowded(variant: &Resolved) -> Vec<String> {
    use super::super::package::art::ArtSurface;
    let mut warnings = Vec::new();
    for (surface, width) in [
        (ArtSurface::Sidebar, 200.0),
        (ArtSurface::Members, 200.0),
        (ArtSurface::Chat, 360.0),
        (ArtSurface::Composer, 360.0),
    ] {
        let Some(reserve) = variant.art.reserve(surface) else {
            continue;
        };
        let height = if surface == ArtSurface::Composer {
            0.0
        } else {
            480.0
        };
        if (height > 0.0 && reserve.top + reserve.bottom > height * 0.7)
            || reserve.left + reserve.right > width * 0.5
        {
            warnings.push(format!(
                "the {} art's reserve leaves its content little room in a small window",
                surface.name()
            ));
        }
    }
    warnings
}

/// What a variant's `layout` changes, as the cost line lists it:
/// `layout: irc, rail top, ransom names (3 fonts)`.
pub(super) fn looks(variant: &Resolved) -> Vec<String> {
    let layout = &variant.layout;
    let mut changes: Vec<String> = Vec::new();
    if let Some(style) = layout.messages {
        changes.push(style.name().to_owned());
    }
    if let Some(side) = layout.rail {
        changes.push(format!("rail {}", side.name()));
    }
    if let Some(side) = layout.members {
        changes.push(format!("members {}", side.name()));
    }
    let bubble_art = layout.bubbles.own_art.len() + layout.bubbles.other_art.len();
    if bubble_art > 0 {
        changes.push(format!(
            "{bubble_art} picture{} on bubbles",
            if bubble_art == 1 { "" } else { "s" }
        ));
    }
    if let Some(stagger) = layout.cards.stagger.filter(|stagger| *stagger > 0.0) {
        changes.push(format!("cards staggered {stagger}px"));
    }
    if let Some(side) = layout.composer {
        changes.push(format!("composer {}", side.name()));
    }
    if let Some(width) = layout.chat_max_width {
        changes.push(format!("chat at most {width}px"));
    }
    if layout.chat_avatars == Some(false) {
        changes.push("no chat avatars".to_owned());
    }
    if layout.irc.rule == Some(true) {
        changes.push("irc rule".to_owned());
    }
    if let Some(width) = layout.outline_width {
        changes.push(format!("{width}px outlines"));
    }
    if !layout.borders.is_empty() {
        changes.push(format!(
            "{} cut outline{}",
            layout.borders.len(),
            if layout.borders.len() == 1 { "" } else { "s" }
        ));
    }
    if layout.cards.shadow.is_some() {
        changes.push("card shadows".to_owned());
    }
    if !layout.cards.art.is_empty() {
        let count = layout.cards.art.len();
        let choices: usize = layout.cards.art.iter().map(|art| art.choices.len()).sum();
        changes.push(format!(
            "{count} picture{} on each card{}",
            if count == 1 { "" } else { "s" },
            if choices > 0 {
                format!(" ({} to pick from)", count + choices)
            } else {
                String::new()
            }
        ));
    }
    if layout.cards.tab.is_some() {
        changes.push("words on card tabs".to_owned());
    }
    if layout.members_style == Some(super::super::layout::MembersStyle::Grid) {
        changes.push(format!("member tiles ({} across)", layout.grid.columns));
    }
    for (surface, what) in [
        (super::super::package::Surface::Label, "label bars"),
        (super::super::package::Surface::Header, "own header"),
        (
            super::super::package::Surface::CardSection,
            "boxed profile sections",
        ),
    ] {
        if variant.shapes.contains_key(&surface) {
            changes.push(what.to_owned());
        }
    }
    if variant
        .shapes
        .get(&super::super::package::Surface::Row)
        .is_some_and(|shape| shape.stripe.is_some())
    {
        changes.push("striped rows".to_owned());
    }
    if let Some(names) = &layout.names {
        changes.push(if names.fonts.is_empty() {
            "ransom names".to_owned()
        } else {
            format!("ransom names ({} fonts)", names.fonts.len())
        });
    }
    for surface in super::super::package::art::RESERVING {
        if let Some(reserve) = variant.art.reserve(surface) {
            let edges: Vec<String> = [
                ("top", reserve.top),
                ("bottom", reserve.bottom),
                ("left", reserve.left),
                ("right", reserve.right),
            ]
            .into_iter()
            .filter(|(_, pixels)| *pixels > 0.0)
            .map(|(edge, pixels)| format!("{pixels}px {edge}"))
            .collect();
            if !edges.is_empty() {
                changes.push(format!(
                    "{} content clear of its art ({})",
                    surface.name(),
                    edges.join(", ")
                ));
            }
        }
    }
    let mut out = Vec::new();
    if !changes.is_empty() {
        out.push(format!("layout: {}", changes.join(", ")));
    }
    if variant.layout.rail == Some(super::super::layout::RailSide::Hidden) {
        out.push("rail: hidden, the top bar switches servers".into());
    } else if let Some(tiles) = &variant.layout.rail_tiles {
        out.push(tiles.summary());
    }
    out.extend(
        variant
            .layout
            .channel_rows
            .as_ref()
            .map(|rows| rows.summary()),
    );
    out.extend(
        variant
            .layout
            .member_rows
            .as_ref()
            .map(|rows| rows.summary()),
    );
    out.extend(variant.content.summary());
    if variant
        .art
        .events
        .contains_key(&super::super::package::art::EventSlot::NameHover)
    {
        out.push("names decrypt under the pointer".into());
    }
    let chrome = variant.chrome.summary();
    if !chrome.is_empty() {
        out.push(format!("chrome: {}", chrome.join(", ")));
    }
    out
}

/// The colour `content.names` draws every name in, against the grounds names
/// sit on. Clamped role colours are made readable as they're drawn, so only
/// a set colour is held to it here.
pub fn unreadable_content(variant: &Resolved) -> Vec<String> {
    let mut refused = unreadable_initials(variant);
    refused.extend(unreadable_topbar(variant));
    // Each colour of a names palette, on the chat.
    for (index, colour) in variant.content.names.palette().iter().enumerate() {
        let worst = shown_colours(variant, "chat")
            .unwrap_or_default()
            .iter()
            .map(|back| contrast(*colour, *back))
            .fold(f64::INFINITY, f64::min);
        if worst < READABLE - 0.005 {
            refused.push(format!(
                "content.names.palette[{index}] on chat contrasts {worst:.1}:1, under {READABLE:.1}:1; text has to stay readable"
            ));
        }
    }
    let Some(colour) = variant.content.names.colour else {
        return refused;
    };
    for ground in ["chat", "sidebar", "members"] {
        let Some(backs) = shown_colours(variant, ground) else {
            continue;
        };
        let worst = backs
            .iter()
            .map(|back| contrast(colour, *back))
            .fold(f64::INFINITY, f64::min);
        if worst < READABLE - 0.005 {
            refused.push(format!(
                "content.names.colour on {ground} contrasts {worst:.1}:1, under {READABLE:.1}:1; text has to stay readable"
            ));
        }
    }
    refused
}

/// An illuminated initial is a large letter, held to 3:1 against its ground
/// (or the chat's, without one), as large text is.
pub(super) fn unreadable_initials(variant: &Resolved) -> Vec<String> {
    let Some(initials) = variant.content.avatars.initials else {
        return Vec::new();
    };
    let colours = match initials.colour {
        Some(colour) => vec![colour],
        None => shown_colours(variant, "accent-text").unwrap_or_default(),
    };
    let grounds = match initials.ground.filter(|ground| ground >> 24 == 0xff) {
        Some(ground) => vec![ground],
        None => shown_colours(variant, "chat").unwrap_or_default(),
    };
    let worst = colours
        .iter()
        .flat_map(|colour| grounds.iter().map(|ground| contrast(*colour, *ground)))
        .fold(f64::INFINITY, f64::min);
    if worst < 3.0 - 0.005 {
        return vec![format!(
            "content.avatars.initial's letter contrasts {worst:.1}:1 with its ground, under 3.0:1; it has to stay readable"
        )];
    }
    Vec::new()
}

/// The top bar's words on its ground.
pub(super) fn unreadable_topbar(variant: &Resolved) -> Vec<String> {
    let Some(bar) = &variant.chrome.topbar else {
        return Vec::new();
    };
    let pick = |set: Option<u32>, token: &str| match set {
        Some(colour) => vec![colour],
        None => shown_colours(variant, token).unwrap_or_default(),
    };
    let grounds = pick(bar.ground, "rail");
    let mut refused = Vec::new();
    // Its words are dim, as `muted` is, and held to 3:1 as `muted` is; the
    // open workspace to 4.5:1.
    for (name, colours, least) in [
        ("colour", pick(bar.text, "muted"), 3.0),
        ("current", pick(bar.current, "text"), READABLE),
    ] {
        let worst = colours
            .iter()
            .flat_map(|colour| grounds.iter().map(|ground| contrast(*colour, *ground)))
            .fold(f64::INFINITY, f64::min);
        if worst < least - 0.005 {
            refused.push(format!(
                "chrome.topbar.{name} contrasts {worst:.1}:1 with the bar, under {least:.1}:1; text has to stay readable"
            ));
        }
    }
    refused
}

/// A colour as a variant shows it: its own, the base's, or what it follows.
pub(super) fn shown_colours(variant: &Resolved, token: &str) -> Option<Vec<u32>> {
    variant
        .paint(token)
        .map(Paint::colours)
        .or_else(|| base_colour(&variant.base, token).map(|colour| vec![colour]))
        .or_else(|| follows(token).and_then(|follow| shown_colours(variant, follow)))
}
