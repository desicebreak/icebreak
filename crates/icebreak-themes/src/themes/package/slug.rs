use super::*;

impl Package {
    /// Reads `theme.toml`'s text. Names Icebreak doesn't know are noted rather
    /// than refused; a value of the wrong kind or out of its range is refused
    /// with the place it's at.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let value: Value = toml::from_str(text)
            .map_err(|error| Error(format!("{MANIFEST} isn't valid TOML: {error}")))?;
        let Value::Object(top) = &value else {
            bail!("{MANIFEST} has to be a table");
        };
        let mut notes = Vec::new();
        let api = top
            .get("theme_api")
            .and_then(Value::as_u64)
            .ok_or_else(|| Error(format!("{MANIFEST} needs \"theme_api\": {THEME_API}")))?;
        if api != u64::from(THEME_API) {
            bail!("this theme is for theme API {api}, and this Icebreak reads {THEME_API}");
        }
        let id = string(top, "id")?.ok_or_else(|| Error("it needs an \"id\"".into()))?;
        check_id(&id)?;
        let name = string(top, "name")?.ok_or_else(|| Error("it needs a \"name\"".into()))?;
        if name.trim().is_empty() || name.chars().count() > 48 {
            bail!("\"name\" has to be 1 to 48 characters");
        }
        plain("name", &name)?;
        let version =
            string(top, "version")?.ok_or_else(|| Error("it needs a \"version\"".into()))?;
        check_version(&version)?;
        let description = string(top, "description")?.unwrap_or_default();
        let length = description.chars().count();
        if length > MAX_DESCRIPTION {
            bail!(
                "\"description\" is {length} characters, and a theme's description is at most {MAX_DESCRIPTION}; shorten it"
            );
        }
        plain("description", &description)?;
        let authors = match top.get("authors") {
            None => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| {
                    item.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| Error("\"authors\" is a list of names".into()))
                })
                .collect::<Result<_, _>>()?,
            Some(_) => bail!("\"authors\" is a list of names"),
        };
        check_authors(&authors)?;
        let preview = match top.get("preview") {
            None => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| {
                    item.as_str()
                        .ok_or_else(|| Error("\"preview\" is a list of file names".into()))
                        .and_then(|text| relative(text, "preview"))
                })
                .collect::<Result<_, _>>()?,
            Some(_) => bail!("\"preview\" is a list of file names"),
        };
        if preview.len() > MAX_PREVIEWS {
            bail!("\"preview\" lists at most {MAX_PREVIEWS} pictures");
        }
        let icon = string(top, "icon")?
            .map(|text| relative(&text, "icon"))
            .transpose()?;
        for key in top.keys() {
            if RETIRED_KEYS.contains(&key.as_str()) {
                notes.push(retired_note(key));
            } else if !TOP_KEYS.contains(&key.as_str()) && !LAYER_KEYS.contains(&key.as_str()) {
                notes.push(format!(
                    "\"{key}\" isn't something this Icebreak reads; ignored"
                ));
            }
        }
        if let Some(parts) = top.get("parts") {
            parts_notes(parts, &mut notes);
        }
        let Some(Value::Object(variants)) = top.get("variants") else {
            bail!("it needs \"variants\" with \"dark\", \"light\" or both");
        };
        for key in variants.keys() {
            if key != "dark" && key != "light" {
                notes.push(format!(
                    "the variant \"{key}\" isn't dark or light; ignored"
                ));
            }
        }
        let dark = variants.get("dark").cloned();
        let light = variants.get("light").cloned();
        if dark.is_none() && light.is_none() {
            bail!("\"variants\" needs \"dark\", \"light\" or both");
        }
        // A set may still change a retired layer (an older theme's cursor
        // colours): read, then ignored with the layer, and noted.
        let readable: Vec<&str> = LAYER_KEYS.iter().chain(&RETIRED_KEYS).copied().collect();
        let options =
            super::super::options::read_options(top.get("options"), top.get("sets"), &readable)?;
        if let Some(Value::Object(sets)) = top.get("sets") {
            for (name, changes) in sets {
                let retired = changes.as_object().is_some_and(|changes| {
                    changes.keys().any(|path| {
                        let steps: Vec<&str> = path.split('.').collect();
                        let layer = match steps.as_slice() {
                            ["variants", "dark" | "light", layer, ..] => *layer,
                            [layer, ..] => *layer,
                            [] => "",
                        };
                        RETIRED_KEYS.contains(&layer)
                    })
                });
                if retired {
                    notes.push(format!(
                        "\"sets.{name}\": its cursor changes are ignored; Icebreak doesn't use custom cursors"
                    ));
                }
            }
        }
        let shared = Value::Object(
            top.iter()
                .filter(|(key, _)| LAYER_KEYS.contains(&key.as_str()))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        );
        let short = |key: &str| -> Result<Option<String>, Error> {
            let text = string(top, key)?;
            if let Some(text) = &text {
                if text.chars().count() > MAX_SHORT_FIELD {
                    bail!("\"{key}\" is at most {MAX_SHORT_FIELD} characters");
                }
                plain(key, text)?;
            }
            Ok(text)
        };
        let (license, source, based_on) = (short("license")?, short("source")?, short("based_on")?);
        let package = Package {
            id,
            name,
            version,
            description,
            authors,
            license,
            source,
            based_on,
            min_icebreak: string(top, "min_icebreak")?,
            preview,
            icon,
            dark,
            light,
            shared,
            notes,
            options,
        };
        // Every variant is resolved once here, so a value out of its range is
        // refused when the theme is read, not when someone switches modes.
        let mut notes = Vec::new();
        // Icebreak's own options, which a theme doesn't declare: ransom names
        // when it cuts them, its sounds' volume when it ships sounds, light
        // or dark when it ships both. One the theme declares under the same
        // id stands instead.
        let (mut ransom, mut sounds) = (false, false);
        for mode in package.modes() {
            let resolved =
                package.resolve_noting(mode, &super::super::options::Choices::new(), &mut notes)?;
            ransom |= resolved.layout.names.is_some();
            sounds |= !resolved.sounds.is_empty();
        }
        let mut package = package;
        let both = package.dark.is_some() && package.light.is_some();
        for (wanted, made) in [
            (ransom, super::super::options::ransom_option as fn() -> _),
            (sounds, super::super::options::sounds_option),
            (both, super::super::options::mode_option),
        ] {
            let option = made();
            if wanted && !package.options.iter().any(|known| known.id == option.id) {
                package.options.push(option);
            }
        }
        for note in notes {
            if !package.notes.contains(&note) {
                package.notes.push(note);
            }
        }
        // Notes quote the theme's own names: shown as Icebreak's words only
        // once they're on one line and short.
        for note in &mut package.notes {
            *note = super::super::shown(note);
        }
        Ok(package)
    }

    /// The variants it ships.
    pub fn modes(&self) -> Vec<Mode> {
        let mut modes = Vec::new();
        if self.dark.is_some() {
            modes.push(Mode::Dark);
        }
        if self.light.is_some() {
            modes.push(Mode::Light);
        }
        modes
    }

    /// The variant to show when the app wants `wanted`: that one if the theme
    /// ships it, its only one otherwise.
    pub fn mode_for(&self, wanted: Mode) -> Mode {
        match wanted {
            Mode::Dark if self.dark.is_some() => Mode::Dark,
            Mode::Light if self.light.is_some() => Mode::Light,
            _ if self.dark.is_some() => Mode::Dark,
            _ => Mode::Light,
        }
    }

    /// One variant with every layer applied over its base, its options at
    /// their defaults.
    pub fn resolve(&self, mode: Mode) -> Result<Resolved, Error> {
        self.resolve_with(mode, &super::super::options::Choices::new())
    }

    /// One variant with every layer applied over its base and the person's
    /// `choices` for its options applied to its layers first.
    pub fn resolve_with(
        &self,
        mode: Mode,
        choices: &super::super::options::Choices,
    ) -> Result<Resolved, Error> {
        self.resolve_noting(mode, choices, &mut Vec::new())
    }

    /// [`Self::resolve_with`], also giving what it ignored: `theme check`
    /// refuses an option whose fields this Icebreak doesn't read.
    pub fn resolve_with_notes(
        &self,
        mode: Mode,
        choices: &super::super::options::Choices,
        notes: &mut Vec<String>,
    ) -> Result<Resolved, Error> {
        self.resolve_noting(mode, choices, notes)
    }

    pub(super) fn resolve_noting(
        &self,
        mode: Mode,
        choices: &super::super::options::Choices,
        notes: &mut Vec<String>,
    ) -> Result<Resolved, Error> {
        let variant = match mode {
            Mode::Dark => self.dark.as_ref(),
            Mode::Light => self.light.as_ref(),
        }
        .ok_or_else(|| Error(format!("it has no {} variant", mode.name())))?;
        // Options rewrite the theme's own JSON, so what they set is read and
        // checked as the theme's own values are. A theme without options
        // reads its JSON as it is.
        let overrides = super::super::options::overrides(&self.options, choices);
        let changed;
        let (shared, variant) = if overrides.is_empty() {
            (&self.shared, variant)
        } else {
            let mut shared = self.shared.clone();
            let mut variant = variant.clone();
            super::super::options::apply(
                &overrides,
                &mut shared,
                &mut [(mode.name(), Some(&mut variant))],
            )?;
            changed = (shared, variant);
            (&changed.0, &changed.1)
        };
        let Value::Object(variant) = variant else {
            bail!("the {} variant has to be an object", mode.name());
        };
        let at = |layer: &str| format!("variants.{}.{layer}", mode.name());
        let base = variant
            .get("base")
            .and_then(Value::as_str)
            .ok_or_else(|| Error(format!("the {} variant needs a \"base\"", mode.name())))?
            .to_owned();
        for key in variant.keys() {
            if RETIRED_KEYS.contains(&key.as_str()) {
                notes.push(retired_note(&at(key)));
            } else if key != "base" && !LAYER_KEYS.contains(&key.as_str()) {
                notes.push(format!(
                    "\"{}\" isn't something this Icebreak reads; ignored",
                    at(key)
                ));
            }
        }
        let mut resolved = Resolved {
            dark: mode == Mode::Dark,
            base,
            ..Resolved::default()
        };
        // The shared layer first, then the variant's, each name the variant
        // sets replacing the shared one.
        let Value::Object(shared) = shared else {
            unreachable!("built as an object");
        };
        for (layers, place) in [(shared, String::new()), (variant, at(""))] {
            let place = |layer: &str| {
                if place.is_empty() {
                    layer.to_owned()
                } else {
                    format!("{place}{layer}")
                }
            };
            if let Some(colours) = layers.get("colours") {
                read_colours(colours, &place("colours"), &mut resolved.colours, notes)?;
            }
            if let Some(shape) = layers.get("shape") {
                read_shapes(
                    shape,
                    &place("shape"),
                    &mut resolved.shapes,
                    &mut resolved.radii,
                    &mut resolved.shadows,
                    notes,
                )?;
                super::super::layout::read_outlines(
                    shape,
                    &place("shape"),
                    &mut resolved.layout,
                    notes,
                )?;
            }
            if let Some(kind) = layers.get("type") {
                read_types(kind, &place("type"), &mut resolved.types, notes)?;
                super::super::layout::read_ransom(kind, &place("type"), &mut resolved.layout)?;
            }
            if let Some(spacing) = layers.get("spacing") {
                read_spacing(spacing, &place("spacing"), &mut resolved.spacing, notes)?;
            }
            if let Some(motion) = layers.get("motion") {
                read_motion(motion, &place("motion"), &mut resolved.motion, notes)?;
            }
            if let Some(animations) = layers.get("animations") {
                resolved.animations = read_animations(animations, &place("animations"), notes)?;
            }
            if let Some(effects) = layers.get("effects") {
                read_effects(effects, &place("effects"), &mut resolved.effects, notes)?;
            }
            if let Some(value) = layers.get("art") {
                art::read_art(value, &place("art"), &mut resolved.art, notes)?;
            }
            if let Some(sounds) = layers.get("sounds") {
                super::super::media::read_sounds(
                    sounds,
                    &place("sounds"),
                    &mut resolved.sounds,
                    notes,
                )?;
            }
            if let Some(icons) = layers.get("icons") {
                super::super::media::read_icons(
                    icons,
                    &place("icons"),
                    &mut resolved.icons,
                    notes,
                )?;
            }
            if let Some(layout) = layers.get("layout") {
                super::super::layout::read_layout(
                    layout,
                    &place("layout"),
                    &mut resolved.layout,
                    notes,
                )?;
            }
            if let Some(content) = layers.get("content") {
                super::super::content::read_content(
                    content,
                    &place("content"),
                    &mut resolved.content,
                    notes,
                )?;
            }
            if let Some(chrome) = layers.get("chrome") {
                super::super::chrome::read_chrome(
                    chrome,
                    &place("chrome"),
                    &mut resolved.chrome,
                    notes,
                )?;
            }
            if let Some(window) = layers.get("window") {
                super::super::window::read_window(
                    window,
                    &place("window"),
                    &mut resolved.window,
                    notes,
                )?;
            }
        }
        super::super::lists::check_with(&resolved, [shared, variant], notes)?;
        Ok(resolved)
    }

    /// Every file the theme names, relative to its folder, once each: what an
    /// install copies and what [`super::check`] reads. A file only an option
    /// names counts too.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = self.preview.clone();
        files.extend(self.icon.clone());
        let combinations = super::super::options::combinations(&self.options);
        for (mode, (_, choices)) in self.modes().into_iter().flat_map(|mode| {
            combinations
                .iter()
                .map(move |combination| (mode, combination))
        }) {
            if let Ok(resolved) = self.resolve_with(mode, choices) {
                let media = resolved
                    .sounds
                    .values()
                    .flat_map(|choice| choice.files.iter())
                    .chain(resolved.icons.values().map(|icon| &icon.file));
                for file in resolved
                    .fonts()
                    .into_iter()
                    .chain(media.map(PathBuf::as_path))
                {
                    if !files.iter().any(|known| known == file) {
                        files.push(file.to_owned());
                    }
                }
                for picture in resolved
                    .art
                    .files()
                    .into_iter()
                    .chain(resolved.layout.files())
                {
                    if !files.contains(&picture) {
                        files.push(picture);
                    }
                }
            }
        }
        files
    }
}

/// A name as the last part of a theme id and its folder's name: lowercase
/// letters and digits joined by `-`, `my-theme` when nothing is left.
pub fn slug(name: &str) -> String {
    let slug = name
        .to_lowercase()
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() {
                letter
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        "my-theme".to_owned()
    } else {
        slug
    }
}

/// Serializes a JSON value tree (with no `null` leaves) as pretty TOML.
/// Converting through `toml::Value` ensures scalar fields are emitted before
/// table sections regardless of map key order.
pub(crate) fn value_to_toml(value: &Value) -> String {
    let toml_value = toml::Value::try_from(value).expect("TOML values serialise");
    let mut text = toml::to_string_pretty(&toml_value).expect("TOML values serialise");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// The licence file an exported or new theme starts with, until its author
/// writes their own.
pub const LICENCE_PLACEHOLDER: &str = "\
This theme's licence goes here. theme.toml names CC0-1.0, which gives the
theme to the public domain (https://creativecommons.org/publicdomain/zero/1.0/);
change both if you choose another, and list every font, picture and sound you
add with its own licence.
";
