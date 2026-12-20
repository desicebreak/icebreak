use super::*;

/// Reads any picture the person chose: decodes it under limits, scales it
/// to at most 1920 pixels, re-encodes it as a JPEG under the themes' 2 MiB,
/// and reads its colours.
pub fn prepare_picture(bytes: &[u8]) -> Result<PreparedPicture, String> {
    let refused = || "That file isn't a picture Icebreak can use".to_owned();
    let format = image::guess_format(bytes).map_err(|_| refused())?;
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let picture = reader.decode().map_err(|_| refused())?;
    let picture = if picture.width().max(picture.height()) > PICTURE_SIDE {
        picture.resize(
            PICTURE_SIDE,
            PICTURE_SIDE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        picture
    };
    let rgb = image::DynamicImage::ImageRgb8(picture.to_rgb8());
    let mut quality = 88;
    let jpeg = loop {
        let mut bytes = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
        rgb.write_with_encoder(encoder).map_err(|_| refused())?;
        if bytes.len() as u64 <= MAX_IMAGE_BYTES || quality <= 40 {
            break bytes;
        }
        quality -= 12;
    };
    // Read back as the checks will read it.
    let stored = image::load_from_memory(&jpeg).map_err(|_| refused())?;
    let mean = sample_mean(&stored);
    let found = palette(&stored);
    let thumbnail = stored.thumbnail(480, 480).to_rgba8();
    Ok(PreparedPicture {
        jpeg,
        picture: Picture {
            mean,
            palette: found.colours,
        },
        accent: found.accent,
        ground: found.ground,
        thumbnail,
    })
}

/// A picture's colours, as [`palette`] reads them.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    /// Up to six colours made usable as accents, the most used first.
    pub colours: Vec<u32>,
    /// The one that makes the best accent: lively and well used.
    pub accent: u32,
    /// The one whose hue tints the grounds: its darkest well-used colour.
    pub ground: u32,
}

/// Finds a picture's main colours with k-means in OKLab over a 64 × 64
/// sample, seeded the same way every time, so a picture always gives the
/// same palette.
pub fn palette(picture: &image::DynamicImage) -> Palette {
    let small = picture.thumbnail_exact(64, 64).to_rgb8();
    let points: Vec<[f64; 3]> = small
        .pixels()
        .map(|pixel| {
            let colour = (u32::from(pixel.0[0]) << 16)
                | (u32::from(pixel.0[1]) << 8)
                | u32::from(pixel.0[2]);
            let [lightness, chroma, hue] = lch(colour);
            [
                lightness,
                chroma * hue.to_radians().cos(),
                chroma * hue.to_radians().sin(),
            ]
        })
        .collect();
    let distance = |one: &[f64; 3], two: &[f64; 3]| {
        (0..3)
            .map(|axis| (one[axis] - two[axis]).powi(2))
            .sum::<f64>()
    };
    // Seeds: the mean, then each time the point farthest from every seed.
    const K: usize = 6;
    let mean = points.iter().fold([0.0; 3], |sum, point| {
        std::array::from_fn(|axis| sum[axis] + point[axis] / points.len() as f64)
    });
    let mut centres = vec![mean];
    while centres.len() < K {
        let farthest = points
            .iter()
            .max_by(|one, two| {
                let near = |point: &[f64; 3]| {
                    centres
                        .iter()
                        .map(|centre| distance(point, centre))
                        .fold(f64::INFINITY, f64::min)
                };
                near(one).total_cmp(&near(two))
            })
            .copied()
            .unwrap_or(mean);
        centres.push(farthest);
    }
    let mut counts = vec![0usize; K];
    for _ in 0..12 {
        let mut sums = [[0.0; 3]; K];
        counts = vec![0; K];
        for point in &points {
            let nearest = (0..K)
                .min_by(|one, two| {
                    distance(point, &centres[*one]).total_cmp(&distance(point, &centres[*two]))
                })
                .unwrap_or(0);
            counts[nearest] += 1;
            for axis in 0..3 {
                sums[nearest][axis] += point[axis];
            }
        }
        for index in 0..K {
            if counts[index] > 0 {
                centres[index] = sums[index].map(|sum| sum / counts[index] as f64);
            }
        }
    }
    let total = points.len().max(1) as f64;
    let mut clusters: Vec<([f64; 3], f64)> = (0..K)
        .filter(|index| counts[*index] > 0)
        .map(|index| {
            let [lightness, a, b] = centres[index];
            (
                [
                    lightness,
                    a.hypot(b),
                    b.atan2(a).to_degrees().rem_euclid(360.0),
                ],
                counts[index] as f64 / total,
            )
        })
        .collect();
    clusters.sort_by(|one, two| two.1.total_cmp(&one.1));
    // As accents: lively and light enough to read on a dark ground.
    let usable = |[lightness, chroma, hue]: [f64; 3]| {
        from_lch([lightness.clamp(0.62, 0.82), chroma.clamp(0.07, 0.2), hue])
    };
    let mut colours: Vec<u32> = Vec::new();
    for (colour, _) in &clusters {
        let candidate = usable(*colour);
        let [l1, c1, h1] = lch(candidate);
        let close = colours.iter().any(|kept| {
            let [l2, c2, h2] = lch(*kept);
            let hue = ((h1 - h2 + 540.0) % 360.0 - 180.0).abs();
            (l1 - l2).abs() < 0.05 && (c1 - c2).abs() < 0.04 && (hue < 18.0 || c1.min(c2) < 0.03)
        });
        if !close {
            colours.push(candidate);
        }
    }
    let accent = clusters
        .iter()
        .max_by(|(one, weight_one), (two, weight_two)| {
            let score = |[lightness, chroma, _]: [f64; 3], weight: f64| {
                let light = 1.0 - ((lightness - 0.68).abs() * 1.5).min(0.9);
                chroma * weight.sqrt().max(0.12) * light
            };
            score(*one, *weight_one).total_cmp(&score(*two, *weight_two))
        })
        .map_or(0xffbf47, |(colour, _)| {
            let [lightness, chroma, hue] = *colour;
            from_lch([lightness.clamp(0.66, 0.8), chroma.clamp(0.1, 0.2), hue])
        });
    let ground = clusters
        .iter()
        .filter(|(_, weight)| *weight >= 0.05)
        .min_by(|(one, _), (two, _)| one[0].total_cmp(&two[0]))
        .map_or(0x1e1f24, |(colour, _)| from_lch(*colour));
    Palette {
        colours,
        accent,
        ground,
    }
}

// Fonts.

/// What the creator learns of a font the person brings.
#[derive(Clone, Debug, PartialEq)]
pub struct FontFacts {
    pub family: String,
    pub licence: Option<String>,
    /// Some of basic Latin is missing: those characters draw in the default
    /// font.
    pub partial: bool,
    /// `ttf` or `otf`.
    pub extension: &'static str,
}

/// What a font that isn't one gets told.
pub const NOT_A_FONT: &str = "That file isn't a font Icebreak can use";

/// Checks a font the person chose, as a theme's fonts are checked, and reads
/// its family, licence and how much of basic Latin it draws.
pub fn inspect_font(bytes: &[u8]) -> Result<FontFacts, String> {
    if bytes.len() as u64 > MAX_FONT_BYTES {
        return Err(format!(
            "That font is larger than {} MB, the most a theme can carry",
            MAX_FONT_BYTES >> 20
        ));
    }
    check::check_font(bytes).map_err(|reason| {
        if reason.contains("Latin") {
            "That font has no Latin letters, so Icebreak can't draw text with it".to_owned()
        } else {
            NOT_A_FONT.to_owned()
        }
    })?;
    let read = std::panic::catch_unwind(|| {
        let face = ttf_parser::Face::parse(bytes, 0).ok()?;
        let name = |id: u16| {
            face.names()
                .into_iter()
                .filter(|name| name.name_id == id)
                .find_map(|name| name.to_string())
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        };
        let family = name(ttf_parser::name_id::TYPOGRAPHIC_FAMILY)
            .or_else(|| name(ttf_parser::name_id::FAMILY))?;
        let licence =
            name(ttf_parser::name_id::LICENSE).or_else(|| name(ttf_parser::name_id::LICENSE_URL));
        let partial =
            (0x20u8..0x7f).any(|byte| face.glyph_index(char::from(byte)).is_none() && byte != b' ');
        Some((family, licence, partial))
    });
    let Ok(Some((family, licence, partial))) = read else {
        return Err(NOT_A_FONT.to_owned());
    };
    let extension = if bytes.starts_with(b"OTTO") {
        "otf"
    } else {
        "ttf"
    };
    Ok(FontFacts {
        family,
        licence,
        partial,
        extension,
    })
}

/// A short name for a file: lowercase letters, digits and `-`.
pub fn slug(text: &str) -> String {
    let slug = text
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
        "font".to_owned()
    } else {
        slug.chars().take(48).collect()
    }
}

/// Copies a checked font into a theme's `fonts/`, and returns it as the spec
/// keeps it. A font already there under the same name is replaced.
pub fn store_font(folder: &Path, bytes: &[u8]) -> Result<ImportedFont, String> {
    let facts = inspect_font(bytes)?;
    let file = format!("fonts/{}.{}", slug(&facts.family), facts.extension);
    write_file(&folder.join(&file), bytes)
        .map_err(|error| format!("The font couldn't be kept: {error}"))?;
    Ok(ImportedFont {
        file,
        family: facts.family,
        licence: facts.licence,
        partial: facts.partial,
    })
}

/// Keeps a prepared picture in a theme's folder.
pub fn store_picture(folder: &Path, jpeg: &[u8]) -> std::io::Result<()> {
    write_file(&folder.join(PICTURE), jpeg)
}

/// Writes a file whole, through a file beside it, so that one read meanwhile
/// sees the old file or the new one, never half.
pub(super) fn write_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("partial");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, path)
}

// The package.

/// A radius at `corners` (0–100), `stock` at 50, square at 0 and `round` at
/// 100.
pub(super) fn radius(corners: u8, stock: f64, round: f64) -> f64 {
    let t = f64::from(corners.min(100)) / 100.0;
    let value = if t <= 0.5 {
        stock * t / 0.5
    } else {
        stock + (round - stock) * (t - 0.5) / 0.5
    };
    (value * 2.0).round() / 2.0
}

pub(super) fn hex(colour: u32) -> String {
    match colour >> 24 {
        0xff => format!("#{:06x}", colour & 0xff_ffff),
        alpha => format!("#{:06x}{alpha:02x}", colour & 0xff_ffff),
    }
}

/// The `shape` for a spec's corners and outlines; none at Icebreak's own.
pub(super) fn shape(spec: &Spec) -> Option<Value> {
    let outline = spec.outline.min(4);
    if spec.corners == 50 {
        return (outline != 1).then(|| json!({ "outline_width": outline }));
    }
    let corners = spec.corners;
    let round = corners >= 90;
    let mut shape = serde_json::Map::new();
    for (surface, stock, most) in [
        ("button", 6.0, 18.0),
        ("field", 6.0, 18.0),
        ("composer", 10.0, 26.0),
        ("card", 12.0, 22.0),
        ("menu", 8.0, 16.0),
        ("dialog", 12.0, 24.0),
        ("tooltip", 6.0, 12.0),
        ("chip", 8.0, 14.0),
        ("message", 4.0, 12.0),
        ("rail-icon", 16.0, 24.0),
        ("tile", 10.0, 18.0),
        ("code", 4.0, 12.0),
        ("embed", 4.0, 14.0),
        ("actions", 8.0, 14.0),
    ] {
        let value = if round && matches!(surface, "button" | "chip" | "field") {
            999.0
        } else {
            radius(corners, stock, most)
        };
        shape.insert(surface.to_owned(), json!({ "radius": value }));
    }
    shape.insert(
        "avatar".to_owned(),
        json!({ "radius": radius(corners, 50.0, 50.0) }),
    );
    shape.insert(
        "radii".to_owned(),
        json!({
            "small": radius(corners, 4.0, 8.0),
            "medium": radius(corners, 8.0, 14.0),
            "large": radius(corners, 12.0, 20.0),
        }),
    );
    if outline != 1 {
        shape.insert("outline_width".to_owned(), json!(outline));
    }
    Some(Value::Object(shape))
}

/// A font key's file in the theme's folder, if it has one.
pub fn font_file(spec: &Spec, key: &str) -> Option<String> {
    if let Some(font) = FONTS.iter().find(|font| font.key == key) {
        return font.file.map(|file| format!("fonts/{file}"));
    }
    spec.fonts
        .iter()
        .find(|font| font.file == key)
        .map(|font| font.file.clone())
}

/// Every built-in font file a spec's theme ships, by its name in
/// `assets/fonts/`.
pub fn built_in_files(spec: &Spec) -> Vec<&'static str> {
    let mut files = Vec::new();
    for key in std::iter::once(spec.body.as_str()).chain(spec.headings.as_deref()) {
        if let Some(file) = FONTS
            .iter()
            .find(|font| font.key == key)
            .and_then(|font| font.file)
            && !files.contains(&file)
        {
            files.push(file);
        }
    }
    files
}
