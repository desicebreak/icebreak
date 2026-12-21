use super::*;

pub(super) fn read_colours(
    value: &Value,
    place: &str,
    colours: &mut Vec<(&'static str, Paint)>,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (name, written) in object(value, place)? {
        let Some(token) = COLOURS
            .iter()
            .chain(EXTRA_COLOURS.iter())
            .copied()
            .find(|token| token == name)
        else {
            notes.push(format!(
                "\"{place}.{name}\" isn't a colour Icebreak has; ignored"
            ));
            continue;
        };
        if LOCKED_COLOURS.contains(&token) {
            notes.push(format!(
                "\"{place}.{name}\" can't be set: warnings and destructive actions keep Icebreak's own red"
            ));
            continue;
        }
        let Some(text) = written.as_str() else {
            bail!("\"{place}.{name}\" has to be a colour such as #1e1f24");
        };
        let paint = if text.trim_start().starts_with("linear(") {
            if !BRUSHES.contains(&token) {
                bail!(
                    "\"{place}.{name}\" can't be a gradient; only {} take one",
                    BRUSHES.join(", ")
                );
            }
            parse_linear(text).ok_or_else(|| {
                Error(format!(
                    "\"{place}.{name}\" isn't a gradient Icebreak reads: write linear(135deg, #ff71ce, #01cdfe)"
                ))
            })?
        } else {
            Paint::Colour(parse_colour(text).ok_or_else(|| {
                Error(format!(
                    "\"{place}.{name}\" is \"{text}\", which isn't a colour such as #1e1f24"
                ))
            })?)
        };
        colours.retain(|(set, _)| *set != token);
        colours.push((token, paint));
    }
    Ok(())
}

pub(super) fn read_shapes(
    value: &Value,
    place: &str,
    shapes: &mut BTreeMap<Surface, Shape>,
    radii: &mut [Option<f32>; 3],
    shadows: &mut Option<Option<Shadow>>,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (name, written) in object(value, place)? {
        if name == "radii" {
            let at = format!("{place}.radii");
            for (key, value) in object(written, &at)? {
                let index = match key.as_str() {
                    "small" => 0,
                    "medium" => 1,
                    "large" => 2,
                    _ => {
                        notes.push(format!(
                            "\"{at}.{key}\" isn't small, medium or large; ignored"
                        ));
                        continue;
                    }
                };
                radii[index] = Some(number(value, &format!("{at}.{key}"), (0.0, 999.0))?);
            }
            continue;
        }
        // Outlines are the layout's: see super::layout::read_outlines.
        if name == "outline_width" || name == "borders" {
            continue;
        }
        if name == "shadows" {
            let at = format!("{place}.shadows");
            *shadows = Some(if written.as_str() == Some("none") {
                None
            } else {
                Some(read_shadow(written, &at)?)
            });
            continue;
        }
        let Some(surface) = Surface::named(name) else {
            notes.push(format!(
                "\"{place}.{name}\" isn't a surface Icebreak has; ignored"
            ));
            continue;
        };
        let at = format!("{place}.{name}");
        let shape = shapes.entry(surface).or_default();
        for (key, value) in object(written, &at)? {
            let here = format!("{at}.{key}");
            match key.as_str() {
                "radius" => shape.radius = Some(number(value, &here, (0.0, surface.max_radius()))?),
                "border" => shape.border = Some(number(value, &here, (0.0, 4.0))?),
                "border_colour" => shape.border_colour = Some(colour_at(value, &here)?),
                "inset" if surface == Surface::Row => {
                    shape.inset = Some(match value {
                        Value::Array(items) if items.len() == 2 => (
                            number(&items[0], &format!("{here}[0]"), (0.0, 32.0))?,
                            number(&items[1], &format!("{here}[1]"), (0.0, 8.0))?,
                        ),
                        _ => (number(value, &here, (0.0, 32.0))?, 0.0),
                    });
                }
                "inset_top" if surface == Surface::Card => {
                    shape.inset_top = Some(number(value, &here, (0.0, 64.0))?);
                }
                "ground" | "bar"
                    if surface.framed() && (key == "ground" || surface == Surface::CardSection) =>
                {
                    let paint = read_paint(value, &here)?;
                    if key == "ground" {
                        shape.ground = Some(paint);
                    } else {
                        shape.bar = Some(paint);
                    }
                }
                "text" if surface.framed() => shape.text = Some(colour_at(value, &here)?),
                "bar_text" if surface == Surface::CardSection => {
                    shape.bar_text = Some(colour_at(value, &here)?);
                }
                "stripe" if surface == Surface::Row => {
                    shape.stripe = Some(read_stripe(value, &here)?);
                }
                "case" if surface.framed() => {
                    shape.case = Some(match value.as_str() {
                        Some("lower") => 1,
                        Some("upper") => 2,
                        Some("as written") => 0,
                        _ => bail!("\"{here}\" is lower, upper or \"as written\""),
                    });
                }
                "width" if surface == Surface::Scrollbar => {
                    shape.width = Some(number(value, &here, (1.0, 8.0))?);
                }
                "hover_width" if surface == Surface::Scrollbar => {
                    shape.hover_width = Some(number(value, &here, (2.0, 10.0))?);
                }
                "shadow" => {
                    shape.shadow = if value.as_str() == Some("none") {
                        Some(Shadow {
                            blur: 0.0,
                            x: 0.0,
                            y: 0.0,
                            colour: 0,
                        })
                    } else {
                        Some(read_shadow(value, &here)?)
                    };
                }
                _ => notes.push(format!(
                    "\"{here}\" isn't something a surface takes; ignored"
                )),
            }
        }
    }
    Ok(())
}

/// A colour, or a gradient as `colours` writes one.
pub(super) fn read_paint(value: &Value, here: &str) -> Result<Paint, Error> {
    let text = value
        .as_str()
        .ok_or_else(|| Error(format!("\"{here}\" has to be a colour such as #1e1f24")))?;
    if text.trim_start().starts_with("linear(") {
        return parse_linear(text).ok_or_else(|| {
            Error(format!(
                "\"{here}\" isn't a gradient Icebreak reads: write linear(135deg, #ff71ce, #01cdfe)"
            ))
        });
    }
    parse_colour(text).map(Paint::Colour).ok_or_else(|| {
        Error(format!(
            "\"{here}\" is \"{text}\", which isn't a colour such as #1e1f24"
        ))
    })
}

/// `"stripe": "#241521"`, or `{ "colour": "#241521", "lists": ["channels",
/// "members", "messages"] }` (all three when `lists` is left out).
pub(super) fn read_stripe(value: &Value, here: &str) -> Result<Stripe, Error> {
    if value.is_string() {
        return Ok(Stripe {
            colour: colour_at(value, here)?,
            channels: true,
            members: true,
            messages: true,
        });
    }
    let fields = object(value, here)?;
    let colour = colour_at(
        fields
            .get("colour")
            .ok_or_else(|| Error(format!("\"{here}\" needs a \"colour\"")))?,
        &format!("{here}.colour"),
    )?;
    let mut stripe = Stripe {
        colour,
        channels: true,
        members: true,
        messages: true,
    };
    if let Some(lists) = fields.get("lists") {
        let at = format!("{here}.lists");
        let items = lists.as_array().ok_or_else(|| {
            Error(format!(
                "\"{at}\" is a list of channels, members and messages"
            ))
        })?;
        stripe.channels = false;
        stripe.members = false;
        stripe.messages = false;
        for item in items {
            match item.as_str() {
                Some("channels") => stripe.channels = true,
                Some("members") => stripe.members = true,
                Some("messages") => stripe.messages = true,
                _ => bail!("\"{at}\" lists channels, members or messages"),
            }
        }
    }
    Ok(stripe)
}

pub(in super::super) fn read_shadow(value: &Value, here: &str) -> Result<Shadow, Error> {
    let fields = object(value, here)?;
    let get = |key: &str, range: (f32, f32), default: f32| {
        fields.get(key).map_or(Ok(default), |value| {
            number(value, &format!("{here}.{key}"), range)
        })
    };
    Ok(Shadow {
        blur: get("blur", (0.0, 48.0), 12.0)?,
        x: get("x", (-16.0, 16.0), 0.0)?,
        y: get("y", (-16.0, 32.0), 4.0)?,
        colour: fields.get("colour").map_or(Ok(0x6600_0000), |value| {
            colour_at(value, &format!("{here}.colour"))
        })?,
    })
}

pub(super) fn read_types(
    value: &Value,
    place: &str,
    types: &mut BTreeMap<Role, Type>,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (name, written) in object(value, place)? {
        let Some(role) = Role::named(name) else {
            notes.push(format!(
                "\"{place}.{name}\" isn't a kind of text Icebreak has; ignored"
            ));
            continue;
        };
        let at = format!("{place}.{name}");
        let kind = types.entry(role).or_default();
        for (key, value) in object(written, &at)? {
            let here = format!("{at}.{key}");
            match key.as_str() {
                "font" => {
                    let text = value.as_str().ok_or_else(|| {
                        Error(format!("\"{here}\" names a font file in the theme"))
                    })?;
                    let path = relative(text, &here)?;
                    let extension = path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .map(str::to_ascii_lowercase);
                    if !matches!(extension.as_deref(), Some("ttf" | "otf")) {
                        bail!("\"{here}\" names \"{text}\": fonts are .ttf or .otf files");
                    }
                    kind.font = Some(path);
                }
                "size" => kind.size = Some(number(value, &here, role.sizes())?),
                "weight" => {
                    let weight = number(value, &here, (100.0, 900.0))?;
                    kind.weight = Some(weight.round() as i32);
                }
                "letter_spacing" => kind.letter_spacing = Some(number(value, &here, (-2.0, 4.0))?),
                "header_size" if role == Role::Headings => {
                    kind.header_size = Some(number(value, &here, (12.0, 32.0))?);
                }
                "title_size" if role == Role::Headings => {
                    kind.title_size = Some(number(value, &here, (12.0, 40.0))?);
                }
                // Ransom names are the layout's: see super::layout::read_ransom.
                key if role == Role::Names && super::super::layout::RANSOM_KEYS.contains(&key) => {}
                "uppercase" if role == Role::Headings => {
                    kind.uppercase = Some(
                        value
                            .as_bool()
                            .ok_or_else(|| Error(format!("\"{here}\" is true or false")))?,
                    );
                }
                _ => notes.push(format!("\"{here}\" isn't something {name} takes; ignored")),
            }
        }
    }
    Ok(())
}

pub(super) fn read_spacing(
    value: &Value,
    place: &str,
    spacing: &mut Spacing,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    let fields = object(value, place)?;
    // A density first, so values named beside it win.
    if let Some(density) = fields.get("density") {
        let name = density.as_str().unwrap_or("");
        let preset = Spacing::density(name).ok_or_else(|| {
            Error(format!(
                "\"{place}.density\" is compact, default or roomy, not \"{name}\""
            ))
        })?;
        for (field, ..) in Spacing::FIELDS {
            let value = preset.clone().slot(field).and_then(|value| *value);
            if value.is_some()
                && let Some(slot) = spacing.slot(field)
            {
                *slot = value;
            }
        }
    }
    for (key, value) in fields {
        if key == "density" {
            continue;
        }
        let here = format!("{place}.{key}");
        let Some(&(_, low, high)) = Spacing::FIELDS.iter().find(|(name, ..)| name == key) else {
            notes.push(format!("\"{here}\" isn't a spacing Icebreak has; ignored"));
            continue;
        };
        let number = number(value, &here, (low, high))?;
        if let Some(slot) = spacing.slot(key) {
            *slot = Some(number);
        }
    }
    Ok(())
}

pub(in super::super) fn named<T: Copy>(
    value: &Value,
    place: &str,
    all: &[T],
    name: impl Fn(T) -> &'static str,
) -> Result<T, Error> {
    let text = value.as_str().unwrap_or("");
    all.iter()
        .copied()
        .find(|item| name(*item) == text)
        .ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|item| name(*item)).collect();
            Error(format!(
                "\"{place}\" is one of {}, not \"{text}\"",
                names.join(", ")
            ))
        })
}

pub(super) fn read_motion(
    value: &Value,
    place: &str,
    motion: &mut Motion,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "quick" => motion.quick = Some(number(value, &here, (0.0, 1000.0))?),
            "popup" => motion.popup = Some(number(value, &here, (0.0, 1000.0))?),
            // Popups take a named curve: a cubic-bezier picks the nearest
            // one.
            "curve"
                if value
                    .as_str()
                    .is_some_and(|text| text.starts_with("cubic-bezier(")) =>
            {
                let points = bezier(value, &here)?;
                motion.curve = Some(nearest_curve(points));
            }
            "curve" => motion.curve = Some(named(value, &here, &Curve::ALL, Curve::name)?),
            "hover" => motion.hover = Some(named(value, &here, &Hover::ALL, Hover::name)?),
            "press" => motion.press = Some(named(value, &here, &Press::ALL, Press::name)?),
            "open" => motion.open = Some(named(value, &here, &Transition::ALL, Transition::name)?),
            "close" => motion.close = Some(named(value, &here, &Close::ALL, Close::name)?),
            "hover_in" => motion.hover_in = Some(number(value, &here, (0.0, 2000.0))?),
            "hover_out" => motion.hover_out = Some(number(value, &here, (0.0, 2000.0))?),
            "unfocused" => {
                motion.unfocused = Some(named(value, &here, &Unfocused::ALL, Unfocused::name)?);
            }
            _ => notes.push(format!("\"{here}\" isn't something motion takes; ignored")),
        }
    }
    Ok(())
}

/// `cubic-bezier(x1, y1, x2, y2)`, as CSS writes it: x from 0 to 1, y from
/// -1 to 2.
pub(super) fn bezier(value: &Value, place: &str) -> Result<[f32; 4], Error> {
    let text = value.as_str().unwrap_or("");
    let inner = text
        .trim()
        .strip_prefix("cubic-bezier(")
        .and_then(|rest| rest.strip_suffix(')'));
    let numbers: Option<Vec<f32>> = inner.map(|inner| {
        inner
            .split(',')
            .filter_map(|part| part.trim().parse::<f32>().ok())
            .collect()
    });
    match numbers.as_deref() {
        Some(&[x1, y1, x2, y2])
            if (0.0..=1.0).contains(&x1)
                && (0.0..=1.0).contains(&x2)
                && (-1.0..=2.0).contains(&y1)
                && (-1.0..=2.0).contains(&y2) =>
        {
            Ok([x1, y1, x2, y2])
        }
        _ => {
            bail!("\"{place}\" is \"{text}\", not cubic-bezier(x1, y1, x2, y2) with x from 0 to 1")
        }
    }
}

/// The named curve closest to a cubic-bezier, for where only named ones go.
pub(super) fn nearest_curve(points: [f32; 4]) -> Curve {
    let at = |curve: Curve, t: f32| super::super::motion::ease(curve, t);
    let wanted =
        |t: f32| super::super::motion::cubic_bezier(points[0], points[1], points[2], points[3], t);
    [
        Curve::Linear,
        Curve::Ease,
        Curve::EaseIn,
        Curve::EaseOut,
        Curve::EaseInOut,
        Curve::Spring,
    ]
    .into_iter()
    .min_by(|one, two| {
        let error = |curve: Curve| {
            (1..10)
                .map(|step| (at(curve, step as f32 / 10.0) - wanted(step as f32 / 10.0)).abs())
                .sum::<f32>()
        };
        error(*one).total_cmp(&error(*two))
    })
    .unwrap_or_default()
}
