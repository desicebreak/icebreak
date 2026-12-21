use super::*;

pub(crate) fn read_layer(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Layer, Error> {
    let fields = object(value, place)?;
    let source = match (fields.get("image"), fields.get("texture")) {
        (Some(image), None) => Source::Image(relative(
            image
                .as_str()
                .ok_or_else(|| Error(format!("\"{place}.image\" is a file name")))?,
            &format!("{place}.image"),
        )?),
        (None, Some(texture)) => Source::Texture(named(
            texture,
            &format!("{place}.texture"),
            Texture::ALL,
            Texture::name,
        )?),
        _ => {
            return Err(Error(format!(
                "\"{place}\" needs an \"image\" or a \"texture\", not both"
            )));
        }
    };
    let textured = matches!(source, Source::Texture(_));
    let mut layer = Layer {
        source,
        fit: if textured { Fit::Tile } else { Fit::Cover },
        position: (0.5, 0.5),
        opacity: 1.0,
        blend: Blend::Normal,
        blur: 0.0,
        dim: 0.0,
        scale: 1.0,
        colour: 0xff00_0000,
        drift: (0.0, 0.0),
        frames: None,
        heavy: false,
        size: None,
        reserve: None,
    };
    for (key, value) in fields {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "image" | "texture" => {}
            "fit" => layer.fit = named(value, &here, Fit::ALL, Fit::name)?,
            "position" => layer.position = position(value, &here)?,
            "opacity" => layer.opacity = number(value, &here, (0.0, 1.0))?,
            "blend" => layer.blend = named(value, &here, Blend::ALL, Blend::name)?,
            "blur" => layer.blur = number(value, &here, (0.0, 64.0))?,
            "dim" => layer.dim = number(value, &here, (0.0, 1.0))?,
            "scale" => layer.scale = number(value, &here, (0.25, 4.0))?,
            "colour" => layer.colour = colour_at(value, &here)?,
            "drift" => layer.drift = pair(value, &here, (-200.0, 200.0))?,
            "frames" => {
                let frames = object(value, &here)?;
                let count = frames.get("count").map_or(Ok(1.0), |count| {
                    number(count, &format!("{here}.count"), (1.0, 64.0))
                })? as u32;
                let columns = frames.get("columns").map_or(Ok(count as f32), |columns| {
                    number(columns, &format!("{here}.columns"), (1.0, 64.0))
                })? as u32;
                let period = frames.get("period").map_or(Ok(1000.0), |period| {
                    number(period, &format!("{here}.period"), (100.0, 60_000.0))
                })?;
                layer.frames = Some(Frames {
                    count,
                    columns: columns.min(count),
                    period,
                });
            }
            "heavy" => layer.heavy = value.as_bool().unwrap_or(false),
            "size" => layer.size = Some(pair(value, &here, (4.0, MAX_LAYER_SIDE))?),
            "reserve" => layer.reserve = Some(read_reserve(value, &here, notes)?),
            _ => notes.push(format!("\"{here}\" isn't something a layer takes; ignored")),
        }
    }
    if layer.frames.is_some() && layer.fit == Fit::Tile {
        return Err(Error(format!(
            "\"{place}\" can't both tile and play frames"
        )));
    }
    Ok(layer)
}

/// `{ "bottom": 300 }`: pixels at each edge named, 0 to 1200.
pub(super) fn read_reserve(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Reserve, Error> {
    let mut reserve = Reserve::default();
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        let edge = match key.as_str() {
            "top" => &mut reserve.top,
            "bottom" => &mut reserve.bottom,
            "left" => &mut reserve.left,
            "right" => &mut reserve.right,
            _ => {
                notes.push(format!(
                    "\"{here}\" isn't an edge (top, bottom, left, right); ignored"
                ));
                continue;
            }
        };
        *edge = number(value, &here, (0.0, MAX_RESERVE))?;
    }
    Ok(reserve)
}

pub(super) fn read_overlay(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Overlay, Error> {
    let fields = object(value, place)?;
    let kind = match (fields.get("kind"), fields.get("image")) {
        (Some(kind), _) => named(
            kind,
            &format!("{place}.kind"),
            OverlayKind::ALL,
            OverlayKind::name,
        )?,
        (None, Some(_)) => OverlayKind::Image,
        (None, None) => {
            return Err(Error(format!(
                "\"{place}\" needs a \"kind\" (scanlines, grain, vignette, band, flare) or an \"image\""
            )));
        }
    };
    let (size, period, colour, opacity) = match kind {
        OverlayKind::Scanlines => (3.0, 0.0, 0xff00_0000, 0.15),
        OverlayKind::Grain => (0.0, 0.0, 0xff80_8080, 0.08),
        OverlayKind::Vignette => (0.0, 0.0, 0xff00_0000, 0.45),
        OverlayKind::Band => (120.0, 6000.0, 0xffff_ffff, 0.06),
        OverlayKind::Flare => (480.0, 0.0, 0xffff_ffff, 0.25),
        OverlayKind::Lcd => (3.0, 0.0, 0xff00_0000, 0.18),
        OverlayKind::Image => (0.0, 0.0, 0, 1.0),
    };
    let mut overlay = Overlay {
        kind,
        layer: None,
        colour,
        opacity,
        size,
        at: (0.85, 0.1),
        period,
        heavy: false,
        chat: false,
        ghost: false,
    };
    let mut heavy = None;
    for (key, value) in fields {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "kind" => {}
            "colour" => overlay.colour = colour_at(value, &here)?,
            "opacity" => overlay.opacity = number(value, &here, (0.0, 1.0))?,
            "size" => overlay.size = number(value, &here, (1.0, 2000.0))?,
            "at" => overlay.at = position(value, &here)?,
            "period" => overlay.period = number(value, &here, (0.0, 60_000.0))?,
            "heavy" => heavy = value.as_bool(),
            "on" => {
                overlay.chat = match value.as_str() {
                    Some("chat") => true,
                    Some("window") => false,
                    _ => return Err(Error(format!("\"{here}\" is window or chat"))),
                }
            }
            "ghost" if kind == OverlayKind::Lcd => overlay.ghost = value.as_bool().unwrap_or(false),
            "image" if kind == OverlayKind::Image => {}
            _ if kind == OverlayKind::Image && LAYER_FIELDS.contains(&key.as_str()) => {}
            _ => notes.push(format!(
                "\"{here}\" isn't something an overlay takes; ignored"
            )),
        }
    }
    if kind == OverlayKind::Image {
        let mut fields = fields.clone();
        fields.remove("kind");
        fields.remove("at");
        fields.remove("size");
        fields.remove("period");
        fields.remove("on");
        let layer = read_layer(&Value::Object(fields), place, notes)?;
        overlay.opacity = layer.opacity;
        overlay.layer = Some(layer);
    }
    if matches!(kind, OverlayKind::Scanlines | OverlayKind::Lcd) && overlay.size < 2.0 {
        return Err(Error(format!(
            "\"{place}.size\" is at least 2 for scanlines"
        )));
    }
    if overlay.period > 0.0 && overlay.period < 100.0 {
        return Err(Error(format!("\"{place}.period\" is 0 or 100 to 60000")));
    }
    // A layer over the whole window that moves is heavy unless it says
    // otherwise.
    overlay.heavy = heavy.unwrap_or(overlay.moves());
    Ok(overlay)
}

pub(super) fn read_glass(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Glass, Error> {
    let fields = object(value, place)?;
    let mut glass = Glass {
        surfaces: vec![ArtSurface::Sidebar, ArtSurface::Chat],
        blur: 16.0,
        opacity: 0.6,
        highlight: None,
        inset: None,
        gap: 0.0,
        radius: 12.0,
        rim: None,
    };
    for (key, value) in fields {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "surfaces" => {
                let items = value
                    .as_array()
                    .ok_or_else(|| Error(format!("\"{here}\" is a list of surfaces")))?;
                glass.surfaces.clear();
                for (index, item) in items.iter().enumerate() {
                    let account = Value::from("account");
                    let item = if item.as_str() == Some("panel") {
                        &account
                    } else {
                        item
                    };
                    let surface = named(
                        item,
                        &format!("{here}[{index}]"),
                        ArtSurface::ALL,
                        ArtSurface::name,
                    )?;
                    if surface == ArtSurface::Window {
                        return Err(Error(format!(
                            "\"{here}\": the window is what glass shows, not a glass pane"
                        )));
                    }
                    if surface.over() {
                        return Err(Error(format!(
                            "\"{here}\": card_over lies over the card's content, so it can't be glass"
                        )));
                    }
                    glass.surfaces.push(surface);
                }
            }
            "blur" => glass.blur = number(value, &here, (0.0, 64.0))?,
            "opacity" => glass.opacity = number(value, &here, (0.0, 1.0))?,
            "highlight" => glass.highlight = Some(colour_at(value, &here)?),
            "inset" => glass.inset = Some(read_shadow(value, &here)?),
            "gap" => glass.gap = number(value, &here, (0.0, 64.0))?,
            "radius" => glass.radius = number(value, &here, (0.0, 32.0))?,
            "rim" => {
                let fields = object(value, &here)?;
                let colour = colour_at(
                    fields
                        .get("colour")
                        .ok_or_else(|| Error(format!("\"{here}\" needs a \"colour\"")))?,
                    &format!("{here}.colour"),
                )?;
                let width = fields.get("width").map_or(Ok(1.0), |width| {
                    number(width, &format!("{here}.width"), (0.5, 4.0))
                })?;
                for key in fields
                    .keys()
                    .filter(|key| *key != "colour" && *key != "width")
                {
                    notes.push(format!(
                        "\"{here}.{key}\" isn't something a rim takes; ignored"
                    ));
                }
                glass.rim = Some((colour, width));
            }
            _ => notes.push(format!("\"{here}\" isn't something glass takes; ignored")),
        }
    }
    Ok(glass)
}

pub(super) fn read_text(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<TextLook, Error> {
    let mut look = TextLook::default();
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "shadow" => look.shadow = Some(read_shadow(value, &here)?),
            "glow" => {
                let fields = object(value, &here)?;
                let colour = colour_at(
                    fields
                        .get("colour")
                        .ok_or_else(|| Error(format!("\"{here}\" needs a \"colour\"")))?,
                    &format!("{here}.colour"),
                )?;
                let size = fields.get("size").map_or(Ok(4.0), |size| {
                    number(size, &format!("{here}.size"), (1.0, 12.0))
                })?;
                look.glow = Some((colour, size));
            }
            "outline" => {
                let fields = object(value, &here)?;
                let width = fields.get("width").map_or(Ok(1.0), |width| {
                    number(width, &format!("{here}.width"), (0.5, 4.0))
                })?;
                let colour = colour_at(
                    fields
                        .get("colour")
                        .ok_or_else(|| Error(format!("\"{here}\" needs a \"colour\"")))?,
                    &format!("{here}.colour"),
                )?;
                look.outline = Some((width, colour));
            }
            "emboss" => look.emboss = value.as_bool().unwrap_or(false),
            _ => notes.push(format!("\"{here}\" isn't something text takes; ignored")),
        }
    }
    Ok(look)
}

pub(super) fn read_particles(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Particles, Error> {
    let fields = object(value, place)?;
    let preset = named(
        fields
            .get("preset")
            .ok_or_else(|| Error(format!("\"{place}\" needs a \"preset\"")))?,
        &format!("{place}.preset"),
        Preset::ALL,
        Preset::name,
    )?;
    let on = fields.get("on").map_or(Ok(Trigger::Ambient), |on| {
        named(on, &format!("{place}.on"), Trigger::ALL, Trigger::name)
    })?;
    let (size, life, colour) = match preset {
        Preset::Bubbles => (12.0, 2200.0, 0xccff_ffff),
        Preset::Sparkles => (8.0, 900.0, 0xffff_e9a0),
        Preset::Dust => (3.0, 6000.0, 0x80ff_ffff),
        Preset::Scraps => (10.0, 2600.0, 0xfff2_ead8),
    };
    let mut particles = Particles {
        preset,
        on,
        from: match on {
            // A message flies from the message box; the rest from across the
            // window, as each preset spreads.
            Trigger::MessageSent => Emitter::Composer,
            Trigger::ReactionAdded | Trigger::Ambient | Trigger::ThemeApplied => Emitter::Window,
        },
        z: Depth::Over,
        colours: vec![colour],
        sprite: None,
        count: if on == Trigger::Ambient { 24 } else { 14 },
        rate: 2.0,
        size,
        life,
        // Ambient particles run on every frame for as long as the theme
        // shows: heavy unless the theme says otherwise.
        heavy: on == Trigger::Ambient,
    };
    for (key, value) in fields {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "preset" | "on" => {}
            "from" => particles.from = named(value, &here, Emitter::ALL, Emitter::name)?,
            "z" => particles.z = named(value, &here, Depth::ALL, Depth::name)?,
            "colours" | "colour" => {
                particles.colours = match value {
                    Value::Array(items) if !items.is_empty() && items.len() <= 8 => items
                        .iter()
                        .enumerate()
                        .map(|(index, item)| colour_at(item, &format!("{here}[{index}]")))
                        .collect::<Result<_, _>>()?,
                    Value::String(_) => vec![colour_at(value, &here)?],
                    _ => return Err(Error(format!("\"{here}\" is 1 to 8 colours"))),
                }
            }
            "sprite" => {
                particles.sprite = Some(relative(
                    value
                        .as_str()
                        .ok_or_else(|| Error(format!("\"{here}\" is a file name")))?,
                    &here,
                )?);
            }
            "count" => particles.count = number(value, &here, (1.0, 64.0))? as u32,
            "rate" => particles.rate = number(value, &here, (0.1, 20.0))?,
            "size" => particles.size = number(value, &here, (2.0, 48.0))?,
            "life" | "duration" => particles.life = number(value, &here, (300.0, 12_000.0))?,
            "heavy" => particles.heavy = value.as_bool().unwrap_or(particles.heavy),
            _ => notes.push(format!(
                "\"{here}\" isn't something particles take; ignored"
            )),
        }
    }
    Ok(particles)
}

pub(super) fn read_event(
    slot: EventSlot,
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Option<Event>, Error> {
    let (effect, fields) = match value {
        Value::String(_) => (value, None),
        Value::Object(fields) => (
            fields
                .get("effect")
                .ok_or_else(|| Error(format!("\"{place}\" needs an \"effect\"")))?,
            Some(fields),
        ),
        _ => {
            return Err(Error(format!(
                "\"{place}\" is an effect's name or an object"
            )));
        }
    };
    let effect = named(
        effect,
        &format!("{place}.effect"),
        EventEffect::ALL,
        EventEffect::name,
    )?;
    if effect == EventEffect::None {
        return Ok(None);
    }
    if effect != slot.effect() {
        return Err(Error(format!(
            "\"{place}\" plays {} or none, not {}",
            slot.effect().name(),
            effect.name()
        )));
    }
    let mut event = Event {
        colour: match slot {
            EventSlot::Click => 0x40ff_ffff,
            EventSlot::Hover => 0x38ff_ffff,
            EventSlot::Select | EventSlot::Row => 0xffff_e45c,
            EventSlot::Reaction | EventSlot::NameHover => 0,
        },
        duration: match slot {
            EventSlot::Click => 450.0,
            EventSlot::Hover => 600.0,
            EventSlot::Select | EventSlot::Row => 260.0,
            EventSlot::Reaction => 320.0,
            EventSlot::NameHover => 450.0,
        },
    };
    for (key, value) in fields.into_iter().flatten() {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "effect" => {}
            "colour" => event.colour = colour_at(value, &here)?,
            "duration" => event.duration = number(value, &here, (80.0, 3000.0))?,
            _ => notes.push(format!(
                "\"{here}\" isn't something an event takes; ignored"
            )),
        }
    }
    Ok(Some(event))
}
