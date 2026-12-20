use super::*;

/// A theme.toml for one of the person's own colour themes, so it can be
/// shared as a package: every colour it has, over the built-in theme it
/// began as. `colours` are by their name in [`COLOURS`], as ARGB.
pub fn export(name: &str, author: &str, base: &str, dark: bool, colours: &[(&str, u32)]) -> String {
    let colours: serde_json::Map<String, Value> = colours
        .iter()
        .filter(|(token, _)| !LOCKED_COLOURS.contains(token))
        .map(|(token, colour)| ((*token).to_owned(), Value::String(hex(*colour))))
        .collect();
    let mode = if dark { "dark" } else { "light" };
    let author = author.trim();
    let value = serde_json::json!({
        "theme_api": THEME_API,
        "id": format!("local.{}", slug(name)),
        "name": name,
        "version": "1.0.0",
        "description": format!("{name}, a colour theme made in Icebreak."),
        "authors": if author.is_empty() { Vec::new() } else { vec![author] },
        "license": "CC0-1.0",
        "source": "",
        "preview": [],
        "variants": { mode: { "base": base, "colours": colours } },
    });
    value_to_toml(&value)
}

/// One of the person's own themes as a package's `theme.toml`, through
/// [`export_with`]: its colours, and the parts it colours on its own under a
/// package's names for them, its pill as the `pill` colour and its header
/// as the `header` surface's ground. Like its colours, they win over its
/// folder's `layers`.
pub fn export_custom(
    custom: &crate::theme::Custom,
    author: &str,
    layers: Option<&str>,
) -> Result<String, String> {
    let mut colours: Vec<(&str, u32)> = crate::theme::Theme::TOKENS
        .iter()
        .enumerate()
        .filter_map(|(index, token)| Some((*token, custom.theme.colour(index)?.argb())))
        .collect();
    if let Some(pill) = custom.parts.pill {
        colours.push(("pill", pill.argb()));
    }
    let text = export_with(
        &custom.name,
        author,
        custom.base,
        custom.theme.dark,
        &colours,
        layers,
    )?;
    let Some(header) = custom.parts.header else {
        return Ok(text);
    };
    let mut value: Value = toml::from_str(&text).expect("just written");
    let mode = if custom.theme.dark { "dark" } else { "light" };
    let variant = &mut value["variants"][mode];
    if !variant["shape"].is_object() {
        variant["shape"] = Value::Object(serde_json::Map::new());
    }
    if !variant["shape"]["header"].is_object() {
        variant["shape"]["header"] = Value::Object(serde_json::Map::new());
    }
    variant["shape"]["header"]["ground"] = Value::String(hex(header.argb()));
    let text = value_to_toml(&value);
    Package::parse(&text).map_err(|error| error.0)?;
    Ok(text)
}

/// A folder name for an exported theme.
pub fn folder_name(name: &str) -> String {
    slug(name)
}

/// Fields of an exported theme that are its own, never taken from the
/// custom theme's folder: [`export_with`].
pub(super) const OWN_FIELDS: [&str; 6] =
    ["theme_api", "id", "name", "version", "authors", "source"];

/// [`export`], with the layers of a custom theme's own `theme.toml` beside
/// its colours: its type, art, sounds and every other layer, its variant's
/// layers beside the colours (the custom theme's colours win), and its
/// `license` and `description` when it names them. The files those layers
/// name come along in [`write_export`].
pub fn export_with(
    name: &str,
    author: &str,
    base: &str,
    dark: bool,
    colours: &[(&str, u32)],
    layers: Option<&str>,
) -> Result<String, String> {
    let text = export(name, author, base, dark, colours);
    let Some(layers) = layers else {
        return Ok(text);
    };
    let mut value: Value = toml::from_str(&text).expect("just written");
    let layers: Value = toml::from_str(layers)
        .map_err(|error| format!("the theme's {MANIFEST} doesn't read: {error}"))?;
    let Value::Object(layers) = layers else {
        return Err(format!("the theme's {MANIFEST} isn't a table"));
    };
    let mode = if dark { "dark" } else { "light" };
    let top = value.as_object_mut().expect("written as an object");
    for (key, layer) in layers {
        match key.as_str() {
            key if OWN_FIELDS.contains(&key) => {}
            "description" | "license"
                if layer.as_str().is_none_or(|text| text.trim().is_empty()) => {}
            "variants" => {
                let Some(Value::Object(own)) = layer.get(mode).cloned() else {
                    continue;
                };
                let variant = top["variants"][mode]
                    .as_object_mut()
                    .expect("written as an object");
                for (key, layer) in own {
                    match key.as_str() {
                        "base" => {}
                        "colours" => {
                            let Value::Object(mut merged) = layer else {
                                continue;
                            };
                            if let Some(Value::Object(mine)) = variant.get("colours") {
                                merged.extend(mine.clone());
                            }
                            variant.insert(key, Value::Object(merged));
                        }
                        _ => {
                            variant.insert(key, layer);
                        }
                    }
                }
            }
            _ => {
                top.insert(key, layer);
            }
        }
    }
    let text = value_to_toml(&value);
    Package::parse(&text).map_err(|error| error.0)?;
    Ok(text)
}

/// Whether a file in a theme's folder is a licence or credit for what it
/// ships, which an export carries wherever it lies, as `fonts/OFL.txt`.
pub(super) fn licence_like(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    [
        "LICENSE", "LICENCE", "OFL", "COPYING", "CREDITS", "AUTHORS", "NOTICE",
    ]
    .iter()
    .any(|word| name.starts_with(word))
}

/// Writes an exported theme into `folder`, made if it isn't there: its
/// `theme.toml`, every file it names, copied from `source` (the custom
/// theme's own folder), the licences and credits there, and a licence to
/// fill in when `source` has none at its top. Returns the files written, by
/// their path in the folder.
pub fn write_export(
    folder: &Path,
    theme_json: &str,
    source: Option<&Path>,
) -> Result<Vec<PathBuf>, String> {
    let io = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
    let package = Package::parse(theme_json).map_err(|error| error.0)?;
    let mut copies: Vec<PathBuf> = package.files();
    if let Some(source) = source {
        let mut folders = vec![source.to_path_buf()];
        while let Some(at) = folders.pop() {
            let Ok(entries) = std::fs::read_dir(&at) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    folders.push(path);
                } else if kind.is_file() && licence_like(&path) {
                    let relative = path.strip_prefix(source).expect("walked from it");
                    if !copies.iter().any(|copy| copy == relative) {
                        copies.push(relative.to_path_buf());
                    }
                }
            }
        }
    }
    std::fs::create_dir_all(folder).map_err(|error| io(folder, error))?;
    std::fs::write(folder.join(MANIFEST), theme_json)
        .map_err(|error| io(&folder.join(MANIFEST), error))?;
    let mut written = vec![PathBuf::from(MANIFEST)];
    let root = source.and_then(|source| std::fs::canonicalize(source).ok());
    for relative in copies {
        // Only files inside the folder, as a theme's paths always are.
        if relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(format!(
                "{} isn't inside the theme",
                super::super::theme_path(&relative)
            ));
        }
        let from = source
            .map(|source| source.join(&relative))
            .filter(|from| {
                std::fs::symlink_metadata(from).is_ok_and(|meta| meta.is_file())
                    && super::super::check::within(root.as_deref(), from)
            })
            .ok_or_else(|| {
                format!(
                    "the theme names {}, which isn't in its folder",
                    super::super::theme_path(&relative)
                )
            })?;
        let to = folder.join(&relative);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|error| io(parent, error))?;
        }
        std::fs::copy(&from, &to).map_err(|error| io(&from, error))?;
        written.push(relative);
    }
    if !written.iter().any(|path| {
        super::super::check::LICENCE_FILES
            .iter()
            .any(|name| path == Path::new(name))
    }) {
        std::fs::write(folder.join("LICENSE"), LICENCE_PLACEHOLDER)
            .map_err(|error| io(&folder.join("LICENSE"), error))?;
        written.push(PathBuf::from("LICENSE"));
    }
    Ok(written)
}

/// A text field of an object, if it's there.
pub(super) fn string(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<String>, Error> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(Error(format!("\"{key}\" has to be text"))),
    }
}

/// Reverse-DNS: lowercase letters, digits, `-` and `_` in at
/// least two parts.
pub(super) fn check_id(id: &str) -> Result<(), Error> {
    let parts: Vec<&str> = id.split('.').collect();
    let fine = id.len() <= 128
        && parts.len() >= 2
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || byte == b'-'
                        || byte == b'_'
                })
        });
    if fine {
        Ok(())
    } else {
        Err(Error(format!(
            "\"id\" is reverse-DNS in lowercase, such as com.example.vaporwave, not \"{id}\""
        )))
    }
}

/// `1.2.0`, `1.2`, or either with a suffix such as `-beta.1`.
pub(super) fn check_version(version: &str) -> Result<(), Error> {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let numbers: Vec<&str> = core.split('.').collect();
    if (2..=3).contains(&numbers.len())
        && numbers
            .iter()
            .all(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
    {
        Ok(())
    } else {
        Err(Error(format!(
            "\"version\" is written as 1.2.0, not \"{version}\""
        )))
    }
}

/// A path inside the theme's folder: relative, with no `..`, no URL, and no
/// backslashes, so it means the same on Windows and Linux.
pub fn relative(text: &str, field: &str) -> Result<PathBuf, Error> {
    if text.contains("://") || text.starts_with("data:") || text.starts_with("//") {
        bail!("\"{field}\" names \"{text}\": a theme bundles its files, it never links to them");
    }
    if text.contains('\\') || text.is_empty() {
        bail!("\"{field}\" names \"{text}\", which isn't a path such as fonts/Body.ttf");
    }
    let path = Path::new(text);
    let inside = path
        .components()
        .all(|component| matches!(component, Component::Normal(_) | Component::CurDir));
    if !inside {
        bail!("\"{field}\" names \"{text}\", which isn't inside the theme's folder");
    }
    for part in path.components() {
        if let Component::Normal(part) = part
            && let Some(problem) = unportable(&part.to_string_lossy())
        {
            bail!("\"{field}\" names \"{text}\": {problem}");
        }
    }
    Ok(path
        .components()
        .filter(|component| matches!(component, Component::Normal(_)))
        .collect())
}

/// Why a file or folder name can't be written on every system Icebreak runs
/// on, if it can't: Windows refuses some characters, its device names and a
/// name that ends in a dot or a space.
pub(super) fn unportable(name: &str) -> Option<&'static str> {
    if name
        .chars()
        .any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Some("a file name can't hold : < > \" | ? * or control characters");
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Some("a file name can't end in a dot or a space");
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    device.then_some("Windows keeps that name for a device")
}

/// A colour as `#rgb`, `#rrggbb` or `#rrggbbaa`, as ARGB.
pub fn parse_colour(text: &str) -> Option<u32> {
    let digits = text.trim().strip_prefix('#')?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        3 => {
            let nibble = |shift: u32| ((value >> shift) & 0xf) * 0x11;
            Some(0xff00_0000 | (nibble(8) << 16) | (nibble(4) << 8) | nibble(0))
        }
        6 => Some(0xff00_0000 | value),
        8 => Some(value.rotate_right(8)),
        _ => None,
    }
}

/// `#rrggbb`, or `#rrggbbaa` when it isn't opaque.
pub fn hex(colour: u32) -> String {
    match colour >> 24 {
        0xff => format!("#{:06x}", colour & 0xff_ffff),
        alpha => format!("#{:06x}{alpha:02x}", colour & 0xff_ffff),
    }
}

/// A gradient written `linear(<angle>deg, #colour [stop%], …)`.
pub(super) fn parse_linear(text: &str) -> Option<Paint> {
    let inner = text.trim().strip_prefix("linear(")?.strip_suffix(')')?;
    let mut parts = inner.split(',').map(str::trim).peekable();
    let angle = match parts.peek() {
        Some(first) if first.ends_with("deg") => {
            let angle = first.trim_end_matches("deg").trim().parse::<f32>().ok()?;
            parts.next();
            angle
        }
        _ => 180.0,
    };
    let written: Vec<&str> = parts.collect();
    if !(2..=8).contains(&written.len()) || !angle.is_finite() {
        return None;
    }
    let count = written.len();
    let mut stops = Vec::with_capacity(count);
    for (index, stop) in written.into_iter().enumerate() {
        let mut words = stop.split_whitespace();
        let colour = parse_colour(words.next()?)?;
        let at = match words.next() {
            Some(percent) => percent.strip_suffix('%')?.parse::<f32>().ok()? / 100.0,
            None => index as f32 / (count - 1) as f32,
        };
        if words.next().is_some() || !(0.0..=1.0).contains(&at) {
            return None;
        }
        stops.push((colour, at));
    }
    Some(Paint::Linear {
        angle: angle.rem_euclid(360.0),
        stops,
    })
}

pub(in super::super) fn object<'a>(
    value: &'a Value,
    place: &str,
) -> Result<&'a serde_json::Map<String, Value>, Error> {
    value
        .as_object()
        .ok_or_else(|| Error(format!("\"{place}\" has to be an object")))
}

pub(in super::super) fn number(
    value: &Value,
    place: &str,
    (low, high): (f32, f32),
) -> Result<f32, Error> {
    let number = value
        .as_f64()
        .ok_or_else(|| Error(format!("\"{place}\" has to be a number")))? as f32;
    if !(low..=high).contains(&number) {
        bail!("\"{place}\" is {number}, outside {low} to {high}");
    }
    Ok(number)
}

pub(in super::super) fn colour_at(value: &Value, place: &str) -> Result<u32, Error> {
    value
        .as_str()
        .and_then(parse_colour)
        .ok_or_else(|| Error(format!("\"{place}\" has to be a colour such as #1e1f24")))
}

/// A colour, or a gradient written `linear(135deg, #ff71ce, #01cdfe)`.
pub(crate) fn paint_at(value: &Value, place: &str) -> Result<Paint, Error> {
    let text = value
        .as_str()
        .ok_or_else(|| Error(format!("\"{place}\" has to be a colour such as #1e1f24")))?;
    if text.trim_start().starts_with("linear(") {
        parse_linear(text).ok_or_else(|| {
            Error(format!(
                "\"{place}\" isn't a gradient Icebreak reads: write linear(135deg, #ff71ce, #01cdfe)"
            ))
        })
    } else {
        colour_at(value, place).map(Paint::Colour)
    }
}
