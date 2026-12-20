use super::*;

pub(super) fn read_dither(
    fields: &serde_json::Map<String, Value>,
    here: &str,
) -> Result<Dither, Error> {
    let at = format!("{here}.palette");
    let items = fields
        .get("palette")
        .and_then(Value::as_array)
        .filter(|items| (2..=MAX_DITHER).contains(&items.len()))
        .ok_or_else(|| {
            Error(format!(
                "\"{at}\" is a list of 2 to {MAX_DITHER} colours, such as the theme's darkest and lightest"
            ))
        })?;
    let mut colours = items
        .iter()
        .enumerate()
        .map(|(index, item)| colour_at(item, &format!("{at}[{index}]")))
        .collect::<Result<Vec<u32>, Error>>()?;
    // The pattern steps through them by brightness.
    colours.sort_by_key(|colour| luma(&channels(*colour)));
    let mut palette = [0; MAX_DITHER];
    palette[..colours.len()].copy_from_slice(&colours);
    let mut dither = Dither {
        palette,
        len: colours.len() as u8,
        matrix: 4,
        scale: 1,
    };
    for (key, value) in fields {
        let spot = format!("{here}.{key}");
        match key.as_str() {
            "palette" => {}
            "matrix" => {
                dither.matrix = match value.as_u64() {
                    Some(side @ (2 | 4 | 8)) => side as u8,
                    _ => return Err(Error(format!("\"{spot}\" is 2, 4 or 8"))),
                }
            }
            "scale" => dither.scale = number(value, &spot, (1.0, 4.0))?.round() as u8,
            _ => {
                return Err(Error(format!(
                    "\"{spot}\" isn't something dither takes: \"palette\", \"matrix\" or \"scale\""
                )));
            }
        }
    }
    Ok(dither)
}

pub(super) fn read_avatars(
    value: &Value,
    here: &str,
    avatars: &mut Avatars,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, here)? {
        let at = format!("{here}.{key}");
        match key.as_str() {
            "shape" => match value {
                Value::Object(fields) => {
                    let radius = fields.get("rounded").ok_or_else(|| {
                        Error(format!("\"{at}\" is a shape name or {{ \"rounded\": 8 }}"))
                    })?;
                    avatars.shape = AvatarShape::Rounded;
                    avatars.radius = number(radius, &format!("{at}.rounded"), (0.0, 24.0))?;
                }
                _ => {
                    avatars.shape = named(value, &at, AvatarShape::ALL, AvatarShape::name)?;
                    if avatars.shape == AvatarShape::Rounded && avatars.radius == 0.0 {
                        avatars.radius = 8.0;
                    }
                }
            },
            "decorations" => avatars.decorations = named(value, &at, Shown::ALL, Shown::name)?,
            "mode" => match value.as_str() {
                Some("initial") => {
                    avatars.initials.get_or_insert_with(Initials::default);
                }
                Some("picture") => avatars.initials = None,
                _ => {
                    return Err(Error(format!("\"{at}\" is \"picture\" or \"initial\"")));
                }
            },
            "initial" => {
                let initials = avatars.initials.get_or_insert_with(Initials::default);
                read_initial(value, &at, initials, notes)?;
            }
            "ring" => {
                let fields = object(value, &at)?;
                let colour = fields
                    .get("colour")
                    .ok_or_else(|| Error(format!("\"{at}\" needs \"colour\"")))
                    .and_then(|value| colour_at(value, &format!("{at}.colour")))?;
                let width = match fields.get("width") {
                    Some(width) => number(width, &format!("{at}.width"), (1.0, 4.0))?,
                    None => 2.0,
                };
                avatars.ring = Some((colour, width));
            }
            _ => notes.push(format!("\"{at}\" isn't something avatars takes; ignored")),
        }
    }
    Ok(())
}

pub(super) fn read_initial(
    value: &Value,
    here: &str,
    initials: &mut Initials,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, here)? {
        let at = format!("{here}.{key}");
        match key.as_str() {
            "font" => initials.font = named(value, &at, &Role::ALL, Role::name)?,
            "colour" => initials.colour = Some(colour_at(value, &at)?),
            "size" => initials.size = number(value, &at, (0.4, 1.2))?,
            "ground" => initials.ground = Some(colour_at(value, &at)?),
            "border" => {
                let fields = object(value, &at)?;
                let colour = fields
                    .get("colour")
                    .ok_or_else(|| Error(format!("\"{at}\" needs \"colour\"")))
                    .and_then(|value| colour_at(value, &format!("{at}.colour")))?;
                let width = match fields.get("width") {
                    Some(width) => number(width, &format!("{at}.width"), (1.0, 4.0))?,
                    None => 1.0,
                };
                initials.border = Some((colour, width));
            }
            "hover" => {
                initials.reveal = match value.as_str() {
                    Some("picture") => true,
                    Some("initial") => false,
                    _ => {
                        return Err(Error(format!(
                            "\"{at}\" is \"picture\" (the avatar shows under the pointer) or \"initial\""
                        )));
                    }
                }
            }
            "members" => {
                initials.members = value
                    .as_bool()
                    .ok_or_else(|| Error(format!("\"{at}\" is true or false")))?;
            }
            _ => notes.push(format!(
                "\"{at}\" isn't something an initial takes; ignored"
            )),
        }
    }
    Ok(())
}

pub(super) fn read_names(
    value: &Value,
    here: &str,
    names: &mut Names,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    let range = |value: &Value, at: &str| -> Result<(f32, f32), Error> {
        match value.as_array().map(Vec::as_slice) {
            Some([low, high]) => {
                let (low, high) = (number(low, at, (0.0, 1.0))?, number(high, at, (0.0, 1.0))?);
                if low > high {
                    return Err(Error(format!("\"{at}\" goes from low to high")));
                }
                Ok((low, high))
            }
            _ => Err(Error(format!("\"{at}\" is [low, high], each 0 to 1"))),
        }
    };
    for (key, value) in object(value, here)? {
        let at = format!("{here}.{key}");
        match key.as_str() {
            "colours" => names.colours = named(value, &at, NameColours::ALL, NameColours::name)?,
            "colour" => names.colour = Some(colour_at(value, &at)?),
            "saturation" => names.saturation = Some(range(value, &at)?),
            "lightness" => names.lightness = Some(range(value, &at)?),
            "palette" => {
                let items = value
                    .as_array()
                    .filter(|items| (2..=MAX_PALETTE).contains(&items.len()))
                    .ok_or_else(|| {
                        Error(format!("\"{at}\" is a list of 2 to {MAX_PALETTE} colours"))
                    })?;
                names.palette = [0; MAX_PALETTE];
                for (index, item) in items.iter().enumerate() {
                    names.palette[index] = colour_at(item, &format!("{at}[{index}]"))?;
                }
                names.palette_len = items.len() as u8;
                if names.colours == NameColours::Keep {
                    names.colours = NameColours::Palette;
                }
            }
            "styles" => names.styles = named(value, &at, Follow::ALL, Follow::name)?,
            "nameplates" => {
                names.nameplates = named(value, &at, Nameplates::ALL, Nameplates::name)?;
            }
            _ => notes.push(format!("\"{at}\" isn't something names takes; ignored")),
        }
    }
    Ok(())
}

/// Recolours RGBA pixels, straight alpha, in place, as `media` says. One
/// table of 256 entries a picture, so a large one costs a lookup a pixel.
pub fn recolour(media: Media, rgba: &mut [u8]) {
    let table: [[u8; 3]; 256] = match media {
        Media::Normal => return,
        Media::Mono => std::array::from_fn(|grey| [grey as u8; 3]),
        Media::Duotone { dark, light } => {
            let (dark, light) = (channels(dark), channels(light));
            std::array::from_fn(|level| {
                std::array::from_fn(|channel| {
                    let (from, to) = (f32::from(dark[channel]), f32::from(light[channel]));
                    (from + (to - from) * level as f32 / 255.0).round() as u8
                })
            })
        }
        Media::Dither(dither) => {
            let palette = dither.palette();
            std::array::from_fn(|level| gradient(palette, level as u8))
        }
        Media::Tint { colour, amount } => {
            // A wash by luminance, so the picture's light and shade stay.
            let colour = channels(colour);
            let table: [[u8; 3]; 256] = std::array::from_fn(|level| {
                std::array::from_fn(|channel| {
                    (f32::from(colour[channel]) * level as f32 / 255.0 * amount).round() as u8
                })
            });
            let keep = 1.0 - amount;
            for pixel in rgba.as_chunks_mut::<4>().0 {
                let washed = table[usize::from(luma(pixel))];
                for channel in 0..3 {
                    pixel[channel] = (f32::from(pixel[channel]) * keep + f32::from(washed[channel]))
                        .round()
                        .min(255.0) as u8;
                }
            }
            return;
        }
    };
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let mapped = table[usize::from(luma(pixel))];
        pixel[..3].copy_from_slice(&mapped);
    }
}

/// Draws RGBA pixels, straight alpha, `width` across, in `dither`'s palette
/// with its ordered pattern: each pixel's brightness, plus the pattern's
/// threshold where it falls, picks a colour of the palette. Alpha is kept.
/// Done once a picture, off the window's thread; a few operations a pixel.
pub fn dither(dither: &Dither, rgba: &mut [u8], width: u32) {
    let palette = dither.palette();
    if palette.len() < 2 || width == 0 {
        return;
    }
    let colours: Vec<[u8; 3]> = palette.iter().map(|colour| channels(*colour)).collect();
    let side = usize::from(dither.matrix.clamp(2, 8));
    let matrix = bayer(side);
    let cells = (side * side) as u32;
    let steps = (palette.len() - 1) as u32;
    // Where a brightness falls along the palette, in 1/cells of a step.
    let along: [u32; 256] = std::array::from_fn(|level| level as u32 * steps * cells / 255);
    let scale = usize::from(dither.scale.max(1));
    let width = width as usize;
    for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((index % width) / scale, (index / width) / scale);
        let threshold = u32::from(matrix[(y % side) * side + x % side]);
        let step = ((along[usize::from(luma(pixel))] + threshold) / cells).min(steps);
        pixel[..3].copy_from_slice(&colours[step as usize]);
    }
}

/// The Bayer matrix of side 2, 4 or 8, row by row: the order each cell of
/// the pattern lights in.
pub(super) fn bayer(side: usize) -> Vec<u8> {
    let mut matrix = vec![0u8];
    let mut size = 1;
    while size < side {
        let mut next = vec![0u8; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                let value = matrix[y * size + x] * 4;
                let wide = size * 2;
                next[y * wide + x] = value;
                next[y * wide + x + size] = value + 2;
                next[(y + size) * wide + x] = value + 3;
                next[(y + size) * wide + x + size] = value + 1;
            }
        }
        matrix = next;
        size *= 2;
    }
    matrix
}

/// A brightness's colour along a palette, dark to light, blending between
/// the two it falls between.
pub(super) fn gradient(palette: &[u32], level: u8) -> [u8; 3] {
    let steps = palette.len().saturating_sub(1).max(1);
    let along = f32::from(level) / 255.0 * steps as f32;
    let from = (along.floor() as usize)
        .min(steps - 1)
        .min(palette.len() - 1);
    let to = (from + 1).min(palette.len() - 1);
    let mix = along - from as f32;
    let (from, to) = (channels(palette[from]), channels(palette[to]));
    std::array::from_fn(|channel| {
        (f32::from(from[channel]) + (f32::from(to[channel]) - f32::from(from[channel])) * mix)
            .round() as u8
    })
}

/// Rec. 601 luma in integers.
pub(super) fn luma(pixel: &[u8]) -> u8 {
    ((u32::from(pixel[0]) * 77 + u32::from(pixel[1]) * 150 + u32::from(pixel[2]) * 29) >> 8) as u8
}

pub(super) fn channels(argb: u32) -> [u8; 3] {
    [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8]
}
