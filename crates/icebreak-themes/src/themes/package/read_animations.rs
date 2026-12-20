use super::*;

pub(super) fn read_animations(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Vec<Animation>, Error> {
    let items = value
        .as_array()
        .ok_or_else(|| Error(format!("\"{place}\" is a list of animations")))?;
    if items.len() > MAX_ANIMATIONS {
        bail!("\"{place}\" lists at most {MAX_ANIMATIONS} animations");
    }
    let mut animations = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let at = format!("{place}[{index}]");
        let fields = object(item, &at)?;
        let slot_name = fields.get("slot").and_then(Value::as_str).unwrap_or("");
        let Some(slot) = Slot::named(slot_name) else {
            notes.push(format!(
                "\"{at}.slot\" is \"{slot_name}\", which isn't a slot Icebreak has; that animation is left out"
            ));
            continue;
        };
        let property_name = fields.get("property").and_then(Value::as_str).unwrap_or("");
        let Some(property) = Property::named(property_name) else {
            bail!("\"{at}.property\" is \"{property_name}\", which isn't one Icebreak animates");
        };
        if !slot.properties().contains(&property) {
            let names: Vec<&str> = slot
                .properties()
                .iter()
                .map(|property| property.name())
                .collect();
            bail!(
                "\"{at}\" moves {} of {}, which only moves {}",
                property.name(),
                slot.name(),
                names.join(", ")
            );
        }
        let values = fields
            .get("values")
            .and_then(Value::as_array)
            .ok_or_else(|| Error(format!("\"{at}.values\" is a list")))?;
        if !(2..=32).contains(&values.len()) {
            bail!("\"{at}.values\" lists 2 to 32 values");
        }
        let (mut numbers, mut colours) = (Vec::new(), Vec::new());
        for (step, value) in values.iter().enumerate() {
            let here = format!("{at}.values[{step}]");
            if property.is_colour() {
                colours.push(colour_at(value, &here)?);
            } else {
                numbers.push(number(value, &here, property.range())?);
            }
        }
        let period = fields.get("period").map_or(Ok(1000.0), |value| {
            number(value, &format!("{at}.period"), (100.0, 60_000.0))
        })?;
        let steps = fields
            .get("steps")
            .map(|value| {
                number(value, &format!("{at}.steps"), (1.0, 120.0)).map(|steps| steps as u32)
            })
            .transpose()?;
        let written_bezier = fields.get("easing").filter(|value| {
            value
                .as_str()
                .is_some_and(|text| text.starts_with("cubic-bezier("))
        });
        let bezier = written_bezier
            .map(|value| bezier(value, &format!("{at}.easing")))
            .transpose()?;
        let easing = match fields.get("easing") {
            Some(_) if bezier.is_some() => Curve::Linear,
            Some(value) => named(value, &format!("{at}.easing"), &Curve::ALL, Curve::name)?,
            None => Curve::Linear,
        };
        let phase = fields.get("phase").map_or(Ok(0.0), |value| {
            number(value, &format!("{at}.phase"), (0.0, 5000.0))
        })?;
        let repeat = match fields.get("repeat").and_then(Value::as_str) {
            None | Some("loop") => Repeat::Loop,
            Some("alternate") => Repeat::Alternate,
            Some("once") => Repeat::Once,
            Some(other) => bail!("\"{at}.repeat\" is loop, alternate or once, not \"{other}\""),
        };
        let delay = fields.get("delay").map_or(Ok(0.0), |value| {
            number(value, &format!("{at}.delay"), (0.0, 60_000.0))
        })?;
        let heavy = fields.get("heavy").and_then(Value::as_bool).unwrap_or(false)
            // The whole window moving is heavy whatever the theme says.
            || slot == Slot::Window
            || slot == Slot::Accent;
        for key in fields.keys() {
            if ![
                "slot", "property", "values", "period", "steps", "easing", "repeat", "delay",
                "heavy", "name", "phase",
            ]
            .contains(&key.as_str())
            {
                notes.push(format!(
                    "\"{at}.{key}\" isn't something an animation takes; ignored"
                ));
            }
        }
        animations.push(Animation {
            slot,
            property,
            values: numbers,
            colours,
            period,
            steps,
            easing,
            repeat,
            delay,
            heavy,
            bezier,
            phase,
        });
    }
    Ok(animations)
}

pub(super) fn read_effects(
    value: &Value,
    place: &str,
    effects: &mut Vec<TextEffect>,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (name, written) in object(value, place)? {
        let here = format!("{place}.{name}");
        let Some(slot) = TextSlot::named(name) else {
            notes.push(format!(
                "\"{here}\" isn't a text slot Icebreak has; ignored"
            ));
            continue;
        };
        let (effect_name, duration) = match written {
            Value::String(effect) => (effect.as_str(), None),
            Value::Object(fields) => (
                fields.get("effect").and_then(Value::as_str).unwrap_or(""),
                fields.get("duration"),
            ),
            Value::Null => {
                effects.retain(|effect| effect.slot != slot);
                continue;
            }
            _ => bail!("\"{here}\" is an effect's name, or an object with \"effect\""),
        };
        let effect = Effect::named(effect_name).ok_or_else(|| {
            Error(format!(
                "\"{here}\" is decrypt or typewriter, not \"{effect_name}\""
            ))
        })?;
        let duration = duration.map_or(Ok(600.0), |value| {
            number(value, &format!("{here}.duration"), (100.0, 3000.0))
        })?;
        effects.retain(|effect| effect.slot != slot);
        effects.push(TextEffect {
            slot,
            effect,
            duration,
        });
    }
    Ok(())
}

/// Parts aren't drawn yet: each declared part gets a note saying the stock
/// part shows, and why, so its author knows it's waiting on Icebreak and not
/// broken.
pub(super) fn parts_notes(parts: &Value, notes: &mut Vec<String>) {
    let Some(parts) = parts.as_object() else {
        notes.push("\"parts\" has to be an object; ignored".into());
        return;
    };
    for (name, part) in parts {
        if !PARTS.contains(&name.as_str()) {
            notes.push(format!(
                "\"parts.{name}\" isn't a part Icebreak has; ignored"
            ));
            continue;
        }
        let contract = part.get("contract").and_then(Value::as_str).unwrap_or("");
        let offered = PART_CONTRACTS
            .iter()
            .find(|(part, ..)| part == name)
            .map(|(_, major, minor)| (*major, *minor));
        let wanted = contract.split_once('.').and_then(|(major, minor)| {
            Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?))
        });
        let note = match (offered, wanted) {
            (None, _) => format!("\"parts.{name}\" needs a later Icebreak; the stock {name} shows"),
            (Some(_), None) => {
                format!("\"parts.{name}.contract\" is written as 1.0; the stock {name} shows")
            }
            (Some((major, minor)), Some((wanted_major, wanted_minor)))
                if wanted_major != major || wanted_minor > minor =>
            {
                format!(
                    "\"parts.{name}\" is built for contract {wanted_major}.{wanted_minor}, and this \
                     Icebreak offers {major}.{minor}; the stock {name} shows"
                )
            }
            (Some(_), Some(_)) => continue,
        };
        notes.push(note);
    }
}
