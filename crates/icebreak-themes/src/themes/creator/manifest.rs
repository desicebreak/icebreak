use super::*;

/// The theme's `theme.toml`: its id is `local.creator.<id>`.
pub fn manifest(spec: &Spec, name: &str, id: &str, derived: &Derived) -> String {
    let mode = if derived.dark { "dark" } else { "light" };
    let colours: serde_json::Map<String, Value> = derived
        .colours
        .iter()
        .map(|(token, colour)| ((*token).to_owned(), Value::String(hex(*colour))))
        .collect();
    let mut theme = json!({
        "theme_api": THEME_API,
        "id": format!("local.creator.{}", slug(id)),
        "name": if name.trim().is_empty() { "My theme" } else { name.trim() },
        "version": "1.0.0",
        "description": description(spec),
        "authors": [],
        "license": "CC0-1.0 AND OFL-1.1",
        "source": "",
        "preview": [],
        "variants": { mode: { "base": derived.base, "colours": colours } },
    });
    let object = theme.as_object_mut().expect("an object");
    if let Some(shape) = shape(spec) {
        object.insert("shape".to_owned(), shape);
    }
    let mut types = serde_json::Map::new();
    let body = font_file(spec, &spec.body);
    let headings = match &spec.headings {
        None => body.clone(),
        Some(key) => font_file(spec, key),
    };
    if let Some(file) = &body {
        types.insert("body".to_owned(), json!({ "font": file }));
        types.insert("labels".to_owned(), json!({ "font": file }));
    }
    if let Some(file) = &headings {
        types.insert("headings".to_owned(), json!({ "font": file }));
    }
    if !types.is_empty() {
        object.insert("type".to_owned(), Value::Object(types));
    }
    match spec.density {
        Density::Cozy => {}
        Density::Compact => {
            object.insert("spacing".to_owned(), json!({ "density": "compact" }));
        }
        Density::Roomy => {
            object.insert("spacing".to_owned(), json!({ "density": "roomy" }));
        }
    }
    let layout = match spec.messages {
        Messages::Flat => None,
        Messages::Bubbles => Some(json!({
            "messages": "bubbles",
            "bubbles": { "max_width": 72, "radius": radius(spec.corners, 16.0, 22.0) },
        })),
        Messages::Cards => Some(json!({
            "messages": "cards",
            "cards": { "tilt": 0, "gap": 8, "padding": 12,
                       "shadow": { "blur": 10, "y": 2, "colour": if derived.dark { "#00000040" } else { "#0000001a" } } },
        })),
        Messages::Irc => Some(json!({
            "messages": "irc",
            "chat_avatars": false,
            "irc": { "time_width": 52, "nick_width": 120, "separator": "│" },
        })),
    };
    if let Some(layout) = layout {
        object.insert("layout".to_owned(), layout);
    }
    let window = spec.window;
    if window.amount > 0 {
        object.insert(
            "window".to_owned(),
            json!({
                "see_through": window.amount.min(super::super::window::MOST),
                "look": window.look.name(),
                "frost": window.frost.min(100),
                "edges": window.edges,
                "grain": window.grain,
                "each_pane": window.each_pane,
            }),
        );
    }
    let picture = spec.background == Background::Picture && spec.picture.is_some();
    let blur = (f64::from(spec.blur.min(100)) / 100.0 * 48.0).round();
    let dim = (f64::from(derived.dim) * 100.0).round() / 100.0;
    let mut art = serde_json::Map::new();
    if spec.glass {
        let image = if picture { PICTURE } else { BACKDROP };
        let mut window = json!({ "image": image, "fit": "cover" });
        if picture && dim > 0.0 {
            window["dim"] = json!(dim);
        }
        art.insert("surfaces".to_owned(), json!({ "window": [window] }));
        let opacity = (f64::from(derived.glass_opacity) * 100.0).round() / 100.0;
        art.insert(
            "glass".to_owned(),
            json!({
                "surfaces": ["rail", "sidebar", "chat", "members", "account"],
                "blur": if picture { blur.max(8.0) } else { 24.0 },
                "opacity": opacity,
                "gap": 10,
                "radius": radius(spec.corners, 12.0, 24.0).min(32.0),
                "highlight": if derived.dark { "#ffffff14" } else { "#ffffff99" },
            }),
        );
    } else if picture {
        let mut layer = json!({ "image": PICTURE, "fit": "cover" });
        if blur > 0.0 {
            layer["blur"] = json!(blur);
        }
        if dim > 0.0 {
            layer["dim"] = json!(dim);
        }
        art.insert("surfaces".to_owned(), json!({ "chat": [layer] }));
    }
    if !art.is_empty() {
        object.insert("art".to_owned(), Value::Object(art));
    }
    super::super::package::value_to_toml(&theme)
}

/// What the theme says of itself: made with the creator, and its fonts.
pub(super) fn description(spec: &Spec) -> String {
    let mut fonts: Vec<String> = Vec::new();
    for key in std::iter::once(spec.body.as_str()).chain(spec.headings.as_deref()) {
        if let Some(font) = FONTS
            .iter()
            .find(|font| font.key == key && font.file.is_some())
        {
            fonts.push(format!("{} (OFL-1.1)", font.typeface));
        } else if let Some(font) = spec.fonts.iter().find(|font| font.file == key) {
            fonts.push(match &font.licence {
                Some(licence) => format!("{} ({})", font.family, short(licence, 60)),
                None => format!("{} (licence not stated)", font.family),
            });
        }
    }
    fonts.dedup();
    let mut text = "Made with Icebreak's theme creator.".to_owned();
    if !fonts.is_empty() {
        text.push_str(" Fonts: ");
        text.push_str(&fonts.join(", "));
        text.push('.');
    }
    short(&text, 300)
}

pub(super) fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(most - 1).collect();
    cut.push('…');
    cut
}

/// The theme's `LICENSE`: its fonts' licences, and its own.
pub fn licence(spec: &Spec) -> String {
    let mut text = String::from(
        "This theme's colours and settings: CC0-1.0, no rights reserved.\n\n\
         Only share themes with fonts and pictures you're allowed to share.\n",
    );
    for key in std::iter::once(spec.body.as_str()).chain(spec.headings.as_deref()) {
        if let Some(font) = FONTS
            .iter()
            .find(|font| font.key == key && font.file.is_some())
        {
            let line = format!(
                "\nfonts/{}: {}, under the SIL Open Font License 1.1 (https://openfontlicense.org).\n",
                font.file.unwrap_or_default(),
                font.typeface
            );
            if !text.contains(&line) {
                text.push_str(&line);
            }
        } else if let Some(font) = spec.fonts.iter().find(|font| font.file == key) {
            let line = format!(
                "\n{}: {}, {}\n",
                font.file,
                font.family,
                font.licence
                    .as_deref()
                    .unwrap_or("whose licence its file doesn't state.")
            );
            if !text.contains(&line) {
                text.push_str(&line);
            }
        }
    }
    if spec.background == Background::Picture && spec.picture.is_some() {
        let _ = write!(
            text,
            "\n{PICTURE}: chosen by the theme's maker; its rights are theirs to check.\n"
        );
    }
    text
}

/// Writes a creator theme's folder: `theme.toml`, `LICENSE`, the built-in
/// fonts it names (from `font_bytes`, by file name) and the backdrop glass
/// shows. Its picture and imported fonts are already there, from
/// [`store_picture`] and [`store_font`]; files it no longer names are left,
/// since nothing reads them.
pub fn write_folder(
    folder: &Path,
    spec: &Spec,
    name: &str,
    id: &str,
    derived: &Derived,
    font_bytes: impl Fn(&str) -> Option<&'static [u8]>,
) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for file in built_in_files(spec) {
        let path = folder.join("fonts").join(file);
        if !path.exists()
            && let Some(bytes) = font_bytes(file)
        {
            write_file(&path, bytes)?;
        }
    }
    if spec.glass && !(spec.background == Background::Picture && spec.picture.is_some()) {
        write_file(&folder.join(BACKDROP), &backdrop_jpeg(spec))?;
    }
    write_file(&folder.join("LICENSE"), licence(spec).as_bytes())?;
    write_file(
        &folder.join(MANIFEST),
        manifest(spec, name, id, derived).as_bytes(),
    )
}

/// Puts a copy of one theme folder where another stood: the draft into a
/// saved theme, or a saved theme into the draft. The copy is made beside
/// `to` first, so a copy that fails halfway leaves `to` as it was.
pub fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut beside = to.as_os_str().to_owned();
    beside.push(".incoming");
    let beside = PathBuf::from(beside);
    if beside.exists() {
        std::fs::remove_dir_all(&beside)?;
    }
    if let Err(error) = copy_tree(from, &beside) {
        let _ = std::fs::remove_dir_all(&beside);
        return Err(error);
    }
    if to.exists() {
        std::fs::remove_dir_all(to)?;
    }
    std::fs::rename(&beside, to)
}

/// Export: a copy of a theme folder in a new folder. Nothing already there
/// is replaced or removed; a folder that has anything in it is refused.
pub fn export_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(to).is_ok_and(|metadata| !metadata.is_dir())
        || std::fs::read_dir(to).is_ok_and(|mut entries| entries.next().is_some())
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            format!("{} already exists and isn't empty", to.display()),
        ));
    }
    if !from.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "the theme's files are gone",
        ));
    }
    copy_tree(from, to)
}

/// Copies a folder's files and folders into `to`, made if it's missing.
pub(super) fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    let mut stack: Vec<PathBuf> = vec![PathBuf::new()];
    while let Some(relative) = stack.pop() {
        for entry in std::fs::read_dir(from.join(&relative))? {
            let entry = entry?;
            let path = relative.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                std::fs::create_dir_all(to.join(&path))?;
                stack.push(path);
            } else if kind.is_file()
                && path
                    .extension()
                    .is_none_or(|extension| extension != "partial")
            {
                std::fs::copy(from.join(&path), to.join(&path))?;
            }
        }
    }
    Ok(())
}
