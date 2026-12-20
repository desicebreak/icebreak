use super::*;

/// An art slot: one picture, or with `most` > 1 a list of up to that many
/// that items pick between by their seed.
pub fn read_tile_art(
    value: &Value,
    place: &str,
    most: usize,
    notes: &mut Vec<String>,
) -> Result<Vec<TileArt>, Error> {
    let items: Vec<&Value> = match value {
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    if items.is_empty() || items.len() > most {
        return Err(Error(if most == 1 {
            format!("\"{place}\" is one picture")
        } else {
            format!("\"{place}\" is one picture or a list of up to {most}")
        }));
    }
    items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let at = if value.is_array() {
                format!("{place}[{index}]")
            } else {
                place.to_owned()
            };
            read_one(item, &at, notes)
        })
        .collect()
}

pub(super) fn one_art(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<TileArt, Error> {
    Ok(read_tile_art(value, place, 1, notes)?.remove(0))
}

pub(super) fn glyph(value: &Value, place: &str, notes: &mut Vec<String>) -> Result<Glyph, Error> {
    if value.is_string() {
        return Ok(Glyph::Text(text(value, place, 3)?));
    }
    Ok(Glyph::Art(one_art(value, place, notes)?))
}

pub(super) fn font(value: &Value, place: &str) -> Result<FontRole, Error> {
    named(value, place, FontRole::ALL, FontRole::name)
}

pub(super) fn case(value: &Value, place: &str) -> Result<Case, Error> {
    named(value, place, Case::ALL, Case::name)
}

pub(super) fn read_separator(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Separator, Error> {
    let fields = object(value, place)?;
    if fields.contains_key("image") || fields.contains_key("texture") {
        let height = fields.get("height").map_or(Ok(1.0), |height| {
            number(height, &format!("{place}.height"), (1.0, 16.0))
        })?;
        let picture: serde_json::Map<String, Value> = fields
            .iter()
            .filter(|(key, _)| key.as_str() != "height")
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        return Ok(Separator::Art {
            art: one_art(&Value::Object(picture), place, notes)?,
            height,
        });
    }
    let mut line = Separator::Line {
        colour: 0xff00_0000,
        width: 1.0,
        inset: (0.0, 0.0),
    };
    let Separator::Line {
        colour,
        width,
        inset,
    } = &mut line
    else {
        unreachable!()
    };
    for (key, value) in fields {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "colour" => *colour = colour_at(value, &here)?,
            "width" => *width = number(value, &here, (1.0, 3.0))?,
            "inset" => {
                let [left, right] = numbers::<2>(value, &here, (0.0, 64.0), "left, right")?;
                *inset = (left, right);
            }
            _ => notes.push(format!(
                "\"{here}\" isn't something a separator takes; ignored"
            )),
        }
    }
    Ok(line)
}

pub(super) fn read_hover(
    fields: &serde_json::Map<String, Value>,
    place: &str,
    most_magnify: f32,
) -> Result<(Option<HoverKind>, Option<f32>, f32), Error> {
    let hover = fields
        .get("hover")
        .map(|value| {
            named(
                value,
                &format!("{place}.hover"),
                HoverKind::ALL,
                HoverKind::name,
            )
        })
        .transpose()?;
    let amount = match (hover, fields.get("hover_amount")) {
        (Some(kind), Some(value)) if kind != HoverKind::None => {
            let (_, (low, high)) = kind.amount();
            let high = if kind == HoverKind::Magnify {
                high.min(most_magnify)
            } else {
                high
            };
            Some(number(
                value,
                &format!("{place}.hover_amount"),
                (low, high),
            )?)
        }
        (Some(HoverKind::Magnify), None) if most_magnify < 1.12 => Some(most_magnify),
        (Some(kind), None) if kind != HoverKind::None => Some(kind.amount().0),
        _ => None,
    };
    let ms = fields.get("hover_ms").map_or(Ok(120.0), |value| {
        number(value, &format!("{place}.hover_ms"), (60.0, 300.0))
    })?;
    Ok((hover, amount, ms))
}

pub(super) fn read_headers(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Headers, Error> {
    let mut headers = Headers::default();
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "font" => headers.font = Some(font(value, &here)?),
            "size" => headers.size = Some(number(value, &here, (9.0, 28.0))?),
            "weight" => headers.weight = Some(number(value, &here, (100.0, 900.0))?),
            "case" => headers.case = Some(case(value, &here)?),
            "text" => {
                headers.text = text(value, &here, 40)?;
                // A heading shows its group's name, so it can't pass for
                // other words.
                if !headers.text.contains("{name}") && !headers.text.contains("{role}") {
                    return Err(Error(format!(
                        "\"{here}\" has to show {{name}} or {{role}}"
                    )));
                }
            }
            "style" => headers.style = named(value, &here, HeaderStyle::ALL, HeaderStyle::name)?,
            "height" => headers.height = Some(number(value, &here, (24.0, 56.0))?),
            "colour" => headers.colour = Some(colour_at(value, &here)?),
            "frame" => headers.frame = Some(one_art(value, &here, notes)?),
            "fill" => headers.fill = boolean(value, &here)?,
            "inset" => headers.inset = Some(number(value, &here, (0.0, 32.0))?),
            "chevron" => headers.chevron = Some(boolean(value, &here)?),
            "shadow" => headers.shadow = Some(read_offset_shadow(value, &here)?),
            _ => notes.push(format!("\"{here}\" isn't something headers take; ignored")),
        }
    }
    Ok(headers)
}

/// `layout.rail_tiles`.
pub fn read_rail_tiles(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<RailTiles, Error> {
    let fields = object(value, place)?;
    let shape = fields.get("shape").map_or(Ok(RailShape::Square), |value| {
        named(
            value,
            &format!("{place}.shape"),
            RailShape::ALL,
            RailShape::name,
        )
    })?;
    let (width, height) = shape.size();
    let (hover, hover_amount, hover_ms) = read_hover(fields, place, 1.25)?;
    let mut tiles = RailTiles {
        shape,
        width,
        height,
        radius: 12.0,
        gap: 8.0,
        pad: 4.0,
        tilt: 0.0,
        label: LabelPlace::None,
        label_font: FontRole::Labels,
        label_size: 8.0,
        label_colour: None,
        label_ground: None,
        label_case: Case::AsIs,
        label_box: None,
        frame: Vec::new(),
        over: Vec::new(),
        below: None,
        between: None,
        between_height: 0.0,
        reflection: false,
        hover: hover.unwrap_or(HoverKind::None),
        hover_amount: hover_amount.unwrap_or(0.0),
        hover_ms,
        selected: RailSelected::default(),
        pill: PillMode::On,
        focus: FocusPlace::Tile,
        folder_frame: None,
        folder_open_frame: None,
        divider: None,
        badge: MentionBadge::default(),
        focus_radius: None,
        folder_colour: None,
        folder_mini: None,
        foot: None,
        ground: Vec::new(),
        add_gap: None,
    };
    for (key, value) in fields {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "shape" | "hover" | "hover_amount" | "hover_ms" => {}
            "width" => tiles.width = number(value, &here, (32.0, 64.0))?,
            "height" => tiles.height = number(value, &here, (32.0, 72.0))?,
            "radius" => tiles.radius = number(value, &here, (0.0, 32.0))?,
            "gap" => tiles.gap = number(value, &here, (0.0, 24.0))?,
            "pad" => tiles.pad = number(value, &here, (0.0, 12.0))?,
            "tilt" => tiles.tilt = number(value, &here, (0.0, 12.0))?,
            "label" => tiles.label = named(value, &here, LabelPlace::ALL, LabelPlace::name)?,
            "label_font" => tiles.label_font = font(value, &here)?,
            "label_size" => tiles.label_size = number(value, &here, (6.0, 14.0))?,
            "label_colour" => tiles.label_colour = Some(colour_at(value, &here)?),
            "label_ground" => tiles.label_ground = Some(colour_at(value, &here)?),
            "label_case" => tiles.label_case = case(value, &here)?,
            "label_lines" => {
                if number(value, &here, (1.0, 1.0)).is_err() {
                    return Err(Error(format!("\"{here}\" is always 1")));
                }
            }
            "label_box" => {
                tiles.label_box = Some(numbers::<4>(
                    value,
                    &here,
                    (0.0, 72.0),
                    "x, y, width, height",
                )?);
            }
            "frame" => tiles.frame = read_tile_art(value, &here, MOST_CHOICES, notes)?,
            "over" => tiles.over = read_tile_art(value, &here, MOST_CHOICES, notes)?,
            "below" => tiles.below = Some(one_art(value, &here, notes)?),
            "between" => tiles.between = Some(one_art(value, &here, notes)?),
            "between_height" => tiles.between_height = number(value, &here, (0.0, 32.0))?,
            "reflection" => {
                tiles.reflection = match value {
                    Value::Bool(on) => *on,
                    other => number(other, &here, (0.0, 1.0))? >= 1.0,
                }
            }
            "pill" => {
                tiles.pill = match value {
                    Value::Bool(true) => PillMode::On,
                    Value::Bool(false) => PillMode::Off,
                    other => named(other, &here, PillMode::ALL, PillMode::name)?,
                }
            }
            "focus" => tiles.focus = named(value, &here, FocusPlace::ALL, FocusPlace::name)?,
            "badge" => tiles.badge = read_badge(value, &here, notes)?,
            "focus_radius" => tiles.focus_radius = Some(number(value, &here, (0.0, 40.0))?),
            "foot" => tiles.foot = Some(one_art(value, &here, notes)?),
            "ground" => tiles.ground = read_tile_art(value, &here, MOST_CHOICES, notes)?,
            "add" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "gap" => tiles.add_gap = Some(number(value, &at, (0.0, 48.0))?),
                        _ => notes.push(format!("\"{at}\" isn't something add takes; ignored")),
                    }
                }
            }
            "divider" => {
                let mut divider = Divider {
                    size: (32.0, 2.0),
                    colour: 0xff80_8080,
                    dotted: false,
                };
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "size" => {
                            let [width, height] =
                                numbers::<2>(value, &at, (1.0, 64.0), "width, height")?;
                            divider.size = (width, height);
                        }
                        "colour" => divider.colour = colour_at(value, &at)?,
                        "style" => {
                            divider.dotted = match value.as_str() {
                                Some("dotted") => true,
                                Some("solid") => false,
                                _ => return Err(Error(format!("\"{at}\" is solid or dotted"))),
                            }
                        }
                        _ => notes.push(format!("\"{at}\" isn't something divider takes; ignored")),
                    }
                }
                tiles.divider = Some(divider);
            }
            "selected" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "frame" => tiles.selected.frame = Some(one_art(value, &at, notes)?),
                        "over" => tiles.selected.over = Some(one_art(value, &at, notes)?),
                        "offset" => {
                            let [x, y] = numbers::<2>(value, &at, (-12.0, 12.0), "x, y")?;
                            tiles.selected.offset = (x, y);
                        }
                        "scale" => tiles.selected.scale = Some(number(value, &at, (0.9, 1.2))?),
                        "stamp_ms" => tiles.selected.stamp_ms = number(value, &at, (0.0, 600.0))?,
                        _ => {
                            notes.push(format!("\"{at}\" isn't something selected takes; ignored"));
                        }
                    }
                }
            }
            "folder" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "frame" => tiles.folder_frame = Some(one_art(value, &at, notes)?),
                        "open_frame" => tiles.folder_open_frame = Some(one_art(value, &at, notes)?),
                        "colour" => tiles.folder_colour = Some(colour_at(value, &at)?),
                        "mini" => tiles.folder_mini = Some(number(value, &at, (8.0, 24.0))?),
                        _ => notes.push(format!("\"{at}\" isn't something folder takes; ignored")),
                    }
                }
            }
            _ => notes.push(format!(
                "\"{here}\" isn't something rail_tiles takes; ignored"
            )),
        }
    }
    // What a hovered, lifted, turned or pushed tile needs round it.
    let reach = match tiles.hover {
        HoverKind::Magnify => tiles.height * (tiles.hover_amount - 1.0),
        HoverKind::Lift => tiles.hover_amount,
        HoverKind::Tilt | HoverKind::None => 0.0,
    };
    if reach > tiles.gap + 2.0 * tiles.pad + 0.5 {
        return Err(Error(format!(
            "\"{place}\": a hovered tile reaches {reach:.1}px past its own, more than the gap and pad leave"
        )));
    }
    if tiles.frame.iter().any(|frame| frame.layer.frames.is_some()) {
        notes.push(format!(
            "\"{place}.frame\" plays frames on every tile; mind the cost"
        ));
    }
    Ok(tiles)
}
