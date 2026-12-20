use super::*;

/// A plain value as text: a string as it is, a number or a switch written
/// out, which is how a `map` names their values.
pub(super) fn text_of(value: &Json) -> Option<String> {
    match value {
        Json::String(text) => Some(text.clone()),
        Json::Number(number) => Some(match number.as_f64() {
            Some(float) if float.fract() == 0.0 && float.abs() < 1e15 => {
                format!("{}", float as i64)
            }
            _ => number.to_string(),
        }),
        Json::Bool(on) => Some(on.to_string()),
        _ => None,
    }
}

/// A colour as `#rrggbb` (or `#rrggbbaa`): from a number `0xRRGGBB`, or the
/// CSS forms clients save (`#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`).
pub fn colour(value: &Json) -> Option<String> {
    if let Some(number) = value.as_u64() {
        return (number <= 0xff_ffff).then(|| format!("#{number:06x}"));
    }
    let text = value.as_str()?.trim().to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            3 => Some(format!(
                "#{}",
                hex.chars().flat_map(|c| [c, c]).collect::<String>()
            )),
            6 | 8 => Some(format!("#{hex}")),
            _ => None,
        };
    }
    let inner = text
        .strip_prefix("rgba(")
        .or_else(|| text.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts: Vec<&str> = inner
        .split([',', ' ', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    if !(3..=4).contains(&parts.len()) {
        return None;
    }
    let mut out = String::from("#");
    for part in &parts[..3] {
        let channel: f64 = part.parse().ok()?;
        let _ = write!(out, "{:02x}", channel.clamp(0.0, 255.0).round() as u8);
    }
    if let Some(alpha) = parts.get(3) {
        let alpha: f64 = match alpha.strip_suffix('%') {
            Some(percent) => percent.parse::<f64>().ok()? / 100.0,
            None => alpha.parse().ok()?,
        };
        if alpha < 1.0 {
            let _ = write!(out, "{:02x}", (alpha.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    Some(out)
}

/// What a client's settings for one plugin become.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    /// Ours, by our key, still to be checked by the setting's own rules.
    pub values: BTreeMap<String, Json>,
    /// Their keys no rule names: not brought over.
    pub unknown: Vec<String>,
    /// Their keys a rule names whose value couldn't become ours.
    pub dropped: Vec<String>,
}

/// Turns their saved settings into ours by the rules for their family. Their
/// keys are flat for Vencord's family and dotted paths into the config for
/// BetterDiscord.
pub fn translate(spec: Option<&Spec>, family: Family, settings: &Json) -> Brought {
    let rules = spec.map(|spec| spec.rules_for(family)).unwrap_or_default();
    let mut brought = Brought::default();
    let mut leaves: Vec<(String, &Json)> = Vec::new();
    match family {
        Family::BetterDiscord => flatten("", settings, &mut leaves, 0),
        Family::Vencord | Family::Equicord => {
            if let Some(object) = settings.as_object() {
                leaves.extend(object.iter().map(|(key, value)| (key.clone(), value)));
            }
        }
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    for (theirs, rule) in rules {
        let Some(value) = lookup(settings, theirs, family) else {
            continue;
        };
        used.insert(theirs.clone());
        match rule.apply(value) {
            Some(ours) => {
                brought.values.insert(rule.to.clone(), ours);
            }
            None => brought.dropped.push(theirs.clone()),
        }
    }
    for (path, _) in leaves {
        let covered = used.iter().any(|rule| {
            path == *rule
                || path.starts_with(&format!("{rule}."))
                || rule.starts_with(&format!("{path}."))
        });
        if !covered {
            brought.unknown.push(path);
        }
    }
    brought
}

pub(super) fn lookup<'a>(settings: &'a Json, key: &str, family: Family) -> Option<&'a Json> {
    let path = || {
        key.split('.')
            .try_fold(settings, |at, part| at.as_object()?.get(part))
    };
    match family {
        Family::BetterDiscord => path(),
        // Flat, as Vencord keeps a plugin's settings; a dotted key reaches
        // into a setting that holds an object.
        Family::Vencord | Family::Equicord => settings.as_object()?.get(key).or_else(path),
    }
}

/// A config's leaves as dotted paths, a few levels deep (an array is one
/// leaf).
pub(super) fn flatten<'a>(
    prefix: &str,
    value: &'a Json,
    out: &mut Vec<(String, &'a Json)>,
    depth: usize,
) {
    match value.as_object() {
        Some(object) if depth < 4 => {
            for (key, inner) in object {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(&path, inner, out, depth + 1);
            }
        }
        _ if !prefix.is_empty() => out.push((prefix.to_owned(), value)),
        _ => {}
    }
}

/// One original a port names (`ported_from` in its entry).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Original {
    pub family: Option<Family>,
    pub name: String,
}

/// What a client's plugin is here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Match {
    /// A port in the marketplace, by its listing's index.
    Port(usize),
    /// Icebreak does it itself, by the built-in's index.
    BuiltIn(usize),
    /// Nothing yet.
    Missing,
}

/// A port as matching reads it.
pub struct Candidate<'a> {
    pub originals: &'a [Original],
    pub spec: Option<&'a Spec>,
    /// The port's own name, which a client may share.
    pub name: &'a str,
}

/// A built-in feature as matching reads it: the names its plugin has in each
/// client.
pub struct Native<'a> {
    pub names: &'a [(Family, &'a str)],
}

/// Which port or built-in feature `name` (a plugin of a `family` client) is.
/// A port naming it for this family comes first, then one naming it for any
/// family (Vencord's and Equicord's names count for each other), then a
/// built-in: where both exist the port is the whole of the plugin, and a
/// built-in usually a part. Last, a port whose own name is theirs.
pub fn find(name: &str, family: Family, ports: &[Candidate<'_>], natives: &[Native<'_>]) -> Match {
    let wanted = key(name);
    if wanted.is_empty() {
        return Match::Missing;
    }
    let near = |other: Family| {
        other == family
            || matches!(
                (family, other),
                (Family::Vencord, Family::Equicord) | (Family::Equicord, Family::Vencord)
            )
    };
    let names_of = |port: &Candidate<'_>, strict: bool| -> bool {
        let from_originals = port.originals.iter().any(|original| {
            let fits = match original.family {
                Some(of) => !strict || near(of),
                None => false,
            };
            fits && key(&original.name) == wanted
        });
        let from_spec = port.spec.is_some_and(|spec| {
            spec.names.iter().any(|(of, names)| {
                (!strict || near(*of)) && names.iter().any(|named| key(named) == wanted)
            })
        });
        from_originals || from_spec
    };
    if let Some(index) = ports.iter().position(|port| names_of(port, true)) {
        return Match::Port(index);
    }
    if let Some(index) = ports.iter().position(|port| names_of(port, false)) {
        return Match::Port(index);
    }
    if let Some(index) = natives
        .iter()
        .position(|native| native.names.iter().any(|(_, native)| key(native) == wanted))
    {
        return Match::BuiltIn(index);
    }
    // Last, the port's own name, when it is the original's.
    if let Some(index) = ports.iter().position(|port| key(port.name) == wanted) {
        return Match::Port(index);
    }
    Match::Missing
}
