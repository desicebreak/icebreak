use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    /// ARGB.
    pub colour: u32,
    pub duration: f32,
}

/// Everything a variant's `art` asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Art {
    pub surfaces: BTreeMap<ArtSurface, Vec<Layer>>,
    pub overlays: Vec<Overlay>,
    pub glass: Option<Glass>,
    pub text: BTreeMap<TextRole, TextLook>,
    pub particles: Vec<Particles>,
    pub events: BTreeMap<EventSlot, Event>,
    pub foil: Option<Foil>,
    pub transition: Option<Transition>,
    /// Pixels of the room the `footer` surface keeps at the member list's
    /// foot, for stickers and blinkies; 64 when it has art and this isn't set.
    pub footer_height: Option<f32>,
    /// Keys drawn under the composer's buttons, each pressed with its
    /// button: Bubblegum's candy keys.
    pub keys: BTreeMap<KeySlot, Key>,
}

/// The most logical pixels a key moves down while pressed.
pub const MAX_KEY_TRAVEL: f32 = 6.0;

/// The most logical pixels a key is drawn across or down; one with no
/// `size` takes half its picture's, at most this. Its pictures are kept
/// at twice its size, for a 2x screen.
pub const MAX_KEY_SIZE: f32 = 96.0;

/// The pixels a key's pictures are kept at, at most, for its size (none
/// set: the largest a key is).
pub fn key_picture(size: Option<(f32, f32)>) -> (u32, u32) {
    let (width, height) = size.unwrap_or((MAX_KEY_SIZE, MAX_KEY_SIZE));
    ((width * 2.0).ceil() as u32, (height * 2.0).ceil() as u32)
}

/// A picture under one of the composer's buttons that goes down with it:
/// a key with travel rather than art painted on the composer.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    /// The key at rest, centred on its button.
    pub image: PathBuf,
    /// The key held down; without one the resting picture moves down by
    /// `travel` instead.
    pub pressed: Option<PathBuf>,
    /// Logical pixels, width and height; half the picture's own (a 2x
    /// picture) when not set.
    pub size: Option<(f32, f32)>,
    /// Logical pixels the button's glyph (and a key without a pressed
    /// picture) moves down while pressed.
    pub travel: f32,
}

/// A holographic band over cards that follows the pointer while it's on one,
/// and otherwise sweeps across by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Foil {
    pub surfaces: Vec<FoilSurface>,
    /// Three colours across the band, ARGB.
    pub colours: [u32; 3],
    pub opacity: f32,
    /// Milliseconds a sweep takes when the pointer isn't on the card.
    pub period: f32,
}

/// A channel change: the conversation as it was, going over `duration`.
/// Heavy: only Full plays it, and never with reduced motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: f32,
}

impl Art {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The room a surface's content keeps clear of its art, the largest
    /// any of its layers asks at each edge; none when no layer does.
    pub fn reserve(&self, surface: ArtSurface) -> Option<Reserve> {
        self.surfaces
            .get(&surface)?
            .iter()
            .filter_map(|layer| layer.reserve)
            .reduce(Reserve::max)
    }

    /// Every file it names, once each.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let mut add = |path: &PathBuf| {
            if !files.contains(path) {
                files.push(path.clone());
            }
        };
        for layers in self.surfaces.values() {
            for layer in layers {
                if let Source::Image(path) = &layer.source {
                    add(path);
                }
            }
        }
        for overlay in &self.overlays {
            if let Some(Layer {
                source: Source::Image(path),
                ..
            }) = &overlay.layer
            {
                add(path);
            }
        }
        for particles in &self.particles {
            if let Some(sprite) = &particles.sprite {
                add(sprite);
            }
        }
        for key in self.keys.values() {
            add(&key.image);
            if let Some(pressed) = &key.pressed {
                add(pressed);
            }
        }
        files
    }

    /// Layers and overlays that move, and how many of them are heavy.
    pub fn moving(&self) -> (usize, usize) {
        let layers = self
            .surfaces
            .values()
            .flatten()
            .filter(|layer| layer.moves());
        let overlays = self.overlays.iter().filter(|overlay| overlay.moves());
        let (mut count, mut heavy) = (0, 0);
        for heavy_one in layers
            .map(|layer| layer.heavy)
            .chain(overlays.map(|overlay| overlay.heavy))
        {
            count += 1;
            heavy += usize::from(heavy_one);
        }
        if self.foil.is_some() {
            count += 1;
        }
        if self.transition.is_some() {
            count += 1;
            heavy += 1;
        }
        let ambient = self
            .particles
            .iter()
            .filter(|particles| particles.on == Trigger::Ambient);
        for particles in ambient {
            count += 1;
            heavy += usize::from(particles.heavy);
        }
        (count, heavy)
    }
}

pub(super) const LAYER_FIELDS: [&str; 15] = [
    "image", "texture", "fit", "position", "opacity", "blend", "blur", "dim", "scale", "colour",
    "drift", "frames", "heavy", "size", "reserve",
];

/// The largest a fixed-size layer is, in logical pixels on either side.
pub const MAX_LAYER_SIDE: f32 = 1600.0;

/// Reads `art` into what the variant had, each key it names replacing the
/// one before; surfaces and text roles one by one.
pub(in super::super) fn read_art(
    value: &Value,
    place: &str,
    art: &mut Art,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "surfaces" => {
                for (name, layers) in object(value, &here)? {
                    let at = format!("{here}.{name}");
                    let Some(surface) = ArtSurface::read(name) else {
                        notes.push(format!("\"{at}\" isn't a surface art lies on; ignored"));
                        continue;
                    };
                    let items: Vec<&Value> = match layers {
                        Value::Array(items) => items.iter().collect(),
                        other => vec![other],
                    };
                    if items.len() > MAX_LAYERS {
                        return Err(Error(format!(
                            "\"{at}\" stacks at most {MAX_LAYERS} layers"
                        )));
                    }
                    let mut read = Vec::new();
                    for (index, item) in items.into_iter().enumerate() {
                        let layer = read_layer(item, &format!("{at}[{index}]"), notes)?;
                        if layer.reserve.is_some() && !RESERVING.contains(&surface) {
                            notes.push(format!(
                                "\"{at}[{index}].reserve\": only sidebar, members, chat and composer keep their content clear of art; ignored"
                            ));
                        }
                        read.push(layer);
                    }
                    art.surfaces.insert(surface, read);
                }
            }
            "overlays" => {
                let items = value
                    .as_array()
                    .ok_or_else(|| Error(format!("\"{here}\" is a list of overlays")))?;
                if items.len() > MAX_OVERLAYS {
                    return Err(Error(format!(
                        "\"{here}\" lists at most {MAX_OVERLAYS} overlays"
                    )));
                }
                art.overlays = items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| read_overlay(item, &format!("{here}[{index}]"), notes))
                    .collect::<Result<_, _>>()?;
            }
            "glass" => art.glass = Some(read_glass(value, &here, notes)?),
            "text" => {
                for (name, look) in object(value, &here)? {
                    let at = format!("{here}.{name}");
                    let Some(role) = TextRole::named(name) else {
                        notes.push(format!("\"{at}\" isn't text a theme can light; ignored"));
                        continue;
                    };
                    art.text.insert(role, read_text(look, &at, notes)?);
                }
            }
            "particles" => {
                let items = value
                    .as_array()
                    .ok_or_else(|| Error(format!("\"{here}\" is a list of particle sets")))?;
                if items.len() > MAX_PARTICLES {
                    return Err(Error(format!(
                        "\"{here}\" lists at most {MAX_PARTICLES} particle sets"
                    )));
                }
                art.particles = items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| read_particles(item, &format!("{here}[{index}]"), notes))
                    .collect::<Result<_, _>>()?;
            }
            "events" => {
                for (name, event) in object(value, &here)? {
                    let at = format!("{here}.{name}");
                    let Some(slot) = EventSlot::named(name) else {
                        notes.push(format!("\"{at}\" isn't an event slot; ignored"));
                        continue;
                    };
                    match read_event(slot, event, &at, notes)? {
                        Some(event) => art.events.insert(slot, event),
                        None => art.events.remove(&slot),
                    };
                }
            }
            "foil" => art.foil = Some(read_foil(value, &here, notes)?),
            "footer_height" => art.footer_height = Some(number(value, &here, (16.0, 240.0))?),
            "keys" => art.keys = read_keys(value, &here, notes)?,
            "transition" => {
                let fields = object(value, &here)?;
                let kind = named(
                    fields
                        .get("kind")
                        .ok_or_else(|| Error(format!("\"{here}\" needs a \"kind\"")))?,
                    &format!("{here}.kind"),
                    TransitionKind::ALL,
                    TransitionKind::name,
                )?;
                let duration = fields.get("duration").map_or(Ok(420.0), |value| {
                    number(value, &format!("{here}.duration"), (100.0, 2000.0))
                })?;
                art.transition = Some(Transition { kind, duration });
            }
            _ => notes.push(format!("\"{here}\" isn't something art takes; ignored")),
        }
    }
    Ok(())
}

pub(super) fn read_keys(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<BTreeMap<KeySlot, Key>, Error> {
    let mut keys = BTreeMap::new();
    for (name, key) in object(value, place)? {
        let at = format!("{place}.{name}");
        let Some(slot) = KeySlot::named(name) else {
            notes.push(format!(
                "\"{at}\" isn't a composer button: plus, gif, sticker or emoji; ignored"
            ));
            continue;
        };
        let fields = object(key, &at)?;
        let file = |field: &str| -> Result<Option<PathBuf>, Error> {
            fields
                .get(field)
                .map(|value| {
                    let here = format!("{at}.{field}");
                    let text = value
                        .as_str()
                        .ok_or_else(|| Error(format!("\"{here}\" is a file name")))?;
                    relative(text, &here)
                })
                .transpose()
        };
        let image = file("image")?.ok_or_else(|| Error(format!("\"{at}\" needs an \"image\"")))?;
        let pressed = file("pressed")?;
        let size = fields
            .get("size")
            .map(|value| pair(value, &format!("{at}.size"), (8.0, MAX_KEY_SIZE)))
            .transpose()?;
        let travel = fields.get("travel").map_or(Ok(2.0), |value| {
            number(value, &format!("{at}.travel"), (0.0, MAX_KEY_TRAVEL))
        })?;
        for field in fields.keys() {
            if !["image", "pressed", "size", "travel"].contains(&field.as_str()) {
                notes.push(format!(
                    "\"{at}.{field}\" isn't something a key takes; ignored"
                ));
            }
        }
        keys.insert(
            slot,
            Key {
                image,
                pressed,
                size,
                travel,
            },
        );
    }
    Ok(keys)
}

pub(super) fn read_foil(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Foil, Error> {
    let mut foil = Foil {
        surfaces: vec![FoilSurface::Card],
        colours: [0xffff_9ad5, 0xff9a_f0ff, 0xffff_f6a8],
        opacity: 0.35,
        period: 6000.0,
    };
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "surfaces" => {
                let items = value
                    .as_array()
                    .ok_or_else(|| Error(format!("\"{here}\" is a list: card, tile")))?;
                foil.surfaces = items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        named(
                            item,
                            &format!("{here}[{index}]"),
                            FoilSurface::ALL,
                            FoilSurface::name,
                        )
                    })
                    .collect::<Result<_, _>>()?;
            }
            "colours" => {
                let items = value
                    .as_array()
                    .filter(|items| items.len() == 3)
                    .ok_or_else(|| Error(format!("\"{here}\" is three colours")))?;
                for (index, item) in items.iter().enumerate() {
                    foil.colours[index] = colour_at(item, &format!("{here}[{index}]"))?;
                }
            }
            "opacity" => foil.opacity = number(value, &here, (0.0, 1.0))?,
            "period" => foil.period = number(value, &here, (1000.0, 60_000.0))?,
            _ => notes.push(format!("\"{here}\" isn't something foil takes; ignored")),
        }
    }
    Ok(foil)
}

pub(super) fn pair(value: &Value, place: &str, range: (f32, f32)) -> Result<(f32, f32), Error> {
    match value {
        Value::Array(items) if items.len() == 2 => Ok((
            number(&items[0], &format!("{place}[0]"), range)?,
            number(&items[1], &format!("{place}[1]"), range)?,
        )),
        Value::Object(fields) => Ok((
            fields
                .get("x")
                .map_or(Ok(0.0), |x| number(x, &format!("{place}.x"), range))?,
            fields
                .get("y")
                .map_or(Ok(0.0), |y| number(y, &format!("{place}.y"), range))?,
        )),
        _ => Err(Error(format!(
            "\"{place}\" is {{ \"x\": …, \"y\": … }} or [x, y]"
        ))),
    }
}

/// `center`, `top`, `bottom left` and the like, or [x, y] from 0 to 1.
pub(super) fn position(value: &Value, place: &str) -> Result<(f32, f32), Error> {
    let Some(text) = value.as_str() else {
        return pair(value, place, (0.0, 1.0));
    };
    let (mut x, mut y) = (0.5, 0.5);
    for word in text.split_whitespace() {
        match word {
            "left" => x = 0.0,
            "right" => x = 1.0,
            "top" => y = 0.0,
            "bottom" => y = 1.0,
            "center" | "centre" => {}
            _ => {
                return Err(Error(format!(
                    "\"{place}\" is made of top, bottom, left, right and center, not \"{text}\""
                )));
            }
        }
    }
    Ok((x, y))
}
