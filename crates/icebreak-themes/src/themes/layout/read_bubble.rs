use super::*;

/// A bubble's ground: a colour or gradient, or `{ "ground": …, "art": […] }`
/// with pictures laid on it, and a drawn gel: `gloss`, `glow`, `rim` and
/// `shadow`.
pub(super) fn read_bubble(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<(Option<Paint>, Vec<Layer>, Gel), Error> {
    let Value::Object(fields) = value else {
        return Ok((Some(paint_at(value, place)?), Vec::new(), Gel::default()));
    };
    let mut ground = None;
    let mut art = Vec::new();
    let mut gel = Gel::default();
    for (key, value) in fields {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "ground" => ground = Some(paint_at(value, &here)?),
            "gloss" => gel.gloss = Some(read_gloss(value, &here, notes)?),
            "glow" => gel.glow = Some(read_glow(value, &here, notes)?),
            "rim" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "light" => gel.rim_light = Some(colour_at(value, &at)?),
                        "dark" => gel.rim_dark = Some(colour_at(value, &at)?),
                        _ => notes.push(format!("\"{at}\" isn't something a rim takes; ignored")),
                    }
                }
            }
            "shadow" => gel.shadow = Some(read_shadow(value, &here)?),
            "art" => {
                let items: Vec<&Value> = match value {
                    Value::Array(items) => items.iter().collect(),
                    other => vec![other],
                };
                if items.len() > MAX_LAYERS {
                    return Err(Error(format!(
                        "\"{here}\" stacks at most {MAX_LAYERS} layers"
                    )));
                }
                for (index, item) in items.into_iter().enumerate() {
                    let at = format!("{here}[{index}]");
                    let layer = read_layer(item, &at, notes)?;
                    if layer.moves() {
                        return Err(Error(format!(
                            "\"{at}\" stays still on its bubble: no drift or frames"
                        )));
                    }
                    art.push(layer);
                }
            }
            _ => notes.push(format!(
                "\"{here}\" isn't something a bubble takes; ignored"
            )),
        }
    }
    Ok((ground, art, gel))
}

/// The outlines in `shape`: `outline_width`, every hairline's width, and
/// `borders`, the outlines dashed or dotted. [`super::package`] reads the
/// rest of `shape` and leaves these two to this.
pub(in super::super) fn read_outlines(
    value: &Value,
    place: &str,
    layout: &mut Layout,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    let fields = object(value, place)?;
    if let Some(width) = fields.get("outline_width") {
        layout.outline_width = Some(number(
            width,
            &format!("{place}.outline_width"),
            (0.0, 4.0),
        )?);
    }
    if let Some(borders) = fields.get("borders") {
        let here = format!("{place}.borders");
        for (name, value) in object(borders, &here)? {
            let at = format!("{here}.{name}");
            let Some(place) = BorderPlace::named(name) else {
                notes.push(format!(
                    "\"{at}\" isn't an outline Icebreak dashes; ignored"
                ));
                continue;
            };
            layout
                .borders
                .insert(place, read_border(value, &at, notes)?);
        }
    }
    Ok(())
}

/// The keys of `type.names` that cut names as ransom notes; the rest of the
/// role is [`super::package`]'s.
pub(in super::super) const RANSOM_KEYS: [&str; 3] = ["style", "fonts", "papers"];

/// `type.names.style`: `"ransom"` cuts names into letters.
pub(in super::super) fn read_ransom(
    value: &Value,
    place: &str,
    layout: &mut Layout,
) -> Result<(), Error> {
    let Some(names) = object(value, place)?.get("names") else {
        return Ok(());
    };
    let at = format!("{place}.names");
    if object(names, &at)?.contains_key("style") {
        layout.names = Some(read_names(names, &at)?);
    }
    Ok(())
}

/// `"dashed"`, or `{ "style": "dotted", "dash": 2, "gap": 4, "width": 2,
/// "colour": "#141414" }`.
pub(super) fn read_border(
    value: &Value,
    at: &str,
    notes: &mut Vec<String>,
) -> Result<Border, Error> {
    let stock = |stroke: Stroke| Border {
        stroke,
        dash: if stroke == Stroke::Dotted { 2.0 } else { 6.0 },
        gap: 4.0,
        width: None,
        colour: None,
    };
    if value.is_string() {
        return Ok(stock(named(value, at, Stroke::ALL, Stroke::name)?));
    }
    let fields = object(value, at)?;
    let stroke = match fields.get("style") {
        Some(style) => named(style, &format!("{at}.style"), Stroke::ALL, Stroke::name)?,
        None => Stroke::Dashed,
    };
    let mut border = stock(stroke);
    for (key, value) in fields {
        let here = format!("{at}.{key}");
        match key.as_str() {
            "style" => {}
            "dash" => border.dash = number(value, &here, (1.0, 24.0))?,
            "gap" => border.gap = number(value, &here, (1.0, 24.0))?,
            "width" => border.width = Some(number(value, &here, (1.0, 4.0))?),
            "colour" => border.colour = Some(colour_at(value, &here)?),
            _ => notes.push(format!(
                "\"{here}\" isn't something an outline takes; ignored"
            )),
        }
    }
    Ok(border)
}

/// `{ "style": "ransom", "fonts": [...], "papers": [[ground, ink], ...] }`.
pub(super) fn read_names(value: &Value, at: &str) -> Result<Names, Error> {
    let fields = object(value, at)?;
    match fields.get("style").and_then(Value::as_str) {
        Some("ransom") => {}
        other => {
            return Err(Error(format!(
                "\"{at}.style\" is ransom, not \"{}\"",
                other.unwrap_or("")
            )));
        }
    }
    let fonts = match fields.get("fonts") {
        None => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .ok_or_else(|| Error(format!("\"{at}.fonts\" is a list of font files")))
                    .and_then(|text| relative(text, &format!("{at}.fonts")))
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err(Error(format!("\"{at}.fonts\" is a list of font files"))),
    };
    if fonts.len() == 1 || fonts.len() > 8 {
        return Err(Error(format!("\"{at}.fonts\" lists 2 to 8 fonts")));
    }
    let papers = match fields.get("papers") {
        None => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let here = format!("{at}.papers[{index}]");
                match item.as_array().map(Vec::as_slice) {
                    Some([ground, ink]) => Ok((colour_at(ground, &here)?, colour_at(ink, &here)?)),
                    _ => Err(Error(format!(
                        "\"{here}\" is a pair of colours, the scrap's and its letter's"
                    ))),
                }
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => {
            return Err(Error(format!(
                "\"{at}.papers\" is a list of [ground, ink] colour pairs"
            )));
        }
    };
    if papers.len() > 6 {
        return Err(Error(format!("\"{at}.papers\" lists at most 6 pairs")));
    }
    Ok(Names { fonts, papers })
}

pub(super) fn boolean(value: &Value, place: &str) -> Result<bool, Error> {
    value
        .as_bool()
        .ok_or_else(|| Error(format!("\"{place}\" has to be true or false")))
}

/// A short text, at most `most` characters and without control characters.
pub(super) fn short(value: &Value, place: &str, most: usize) -> Result<String, Error> {
    let text = value
        .as_str()
        .ok_or_else(|| Error(format!("\"{place}\" has to be text")))?;
    if text.chars().count() > most || text.chars().any(super::super::refused_char) {
        return Err(Error(format!(
            "\"{place}\" is plain text, at most {most} characters, on one line"
        )));
    }
    Ok(text.to_owned())
}

/// Whether a face draws small letters as capitals (Bungee, Rubik Mono
/// One): its `l` is its `L`, or it has no `l`. A ransom-note name keeps
/// such a face off the letters whose case would then read as another
/// letter (`l` as `I` or `L`, `o` as `O` or `0`).
pub fn draws_small_as_capitals(font: &[u8]) -> bool {
    let Ok(face) = ttf_parser::Face::parse(font, 0) else {
        return false;
    };
    ['l', 'i', 'o'].iter().any(|&small| {
        let capital = small.to_ascii_uppercase();
        match (face.glyph_index(small), face.glyph_index(capital)) {
            (None, _) => true,
            (Some(small), Some(capital)) if small == capital => true,
            (Some(small), Some(capital)) => {
                // Same outline under another glyph id: compare their boxes.
                face.glyph_bounding_box(small) == face.glyph_bounding_box(capital)
            }
            _ => false,
        }
    })
}

/// Letters whose case, flipped, reads as another letter or a digit.
pub fn case_sensitive_letter(letter: char) -> bool {
    matches!(letter, 'i' | 'l' | 'o' | 'I' | 'L' | 'O' | '1' | '0')
}

/// A face's line, ascent to descent, in ems: how tall Slint lays a line of
/// it out, and so how tall a ransom-note letter's scrap stands.
pub fn line_ems(font: &[u8]) -> Option<f32> {
    let face = ttf_parser::Face::parse(font, 0).ok()?;
    let em = f32::from(face.units_per_em().max(1));
    Some((f32::from(face.ascender()) - f32::from(face.descender())) / em)
}
