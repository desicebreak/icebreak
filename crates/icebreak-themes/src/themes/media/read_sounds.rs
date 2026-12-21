use super::*;

/// Reads `"sounds"`: each slot a file, a list of files, or
/// `{ "file" | "files", "volume" }`. `null` takes a slot's sound away again,
/// as a variant may.
pub(in super::super) fn read_sounds(
    value: &Value,
    place: &str,
    sounds: &mut BTreeMap<SoundSlot, SoundChoice>,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    let Value::Object(slots) = value else {
        bail!("\"{place}\" has to be an object");
    };
    for (name, written) in slots {
        let at = format!("{place}.{name}");
        let Some(slot) = SoundSlot::named(name) else {
            notes.push(format!(
                "\"{at}\" isn't a sound or an event Icebreak plays; ignored"
            ));
            continue;
        };
        let files_at = |value: &Value, here: &str| -> Result<Vec<PathBuf>, Error> {
            match value {
                Value::Array(items) => {
                    if items.is_empty() || items.len() > MAX_SOUND_FILES {
                        bail!("\"{here}\" lists 1 to {MAX_SOUND_FILES} sound files");
                    }
                    items
                        .iter()
                        .enumerate()
                        .map(|(index, item)| sound_file(item, &format!("{here}[{index}]")))
                        .collect()
                }
                value => Ok(vec![sound_file(value, here)?]),
            }
        };
        let choice =
            match written {
                Value::Null => {
                    sounds.remove(&slot);
                    continue;
                }
                Value::Object(fields) => {
                    let mut files = None;
                    let mut volume = 1.0;
                    for (key, value) in fields {
                        let here = format!("{at}.{key}");
                        match key.as_str() {
                            "file" | "files" => files = Some(files_at(value, &here)?),
                            "volume" => {
                                let number = value.as_f64().ok_or_else(|| {
                                    Error(format!("\"{here}\" has to be a number"))
                                })? as f32;
                                if !(0.0..=1.0).contains(&number) {
                                    bail!("\"{here}\" is {number}, outside 0 to 1");
                                }
                                volume = number;
                            }
                            _ => notes
                                .push(format!("\"{here}\" isn't something a sound takes; ignored")),
                        }
                    }
                    SoundChoice {
                        files: files.ok_or_else(|| Error(format!("\"{at}\" needs a \"file\"")))?,
                        volume,
                    }
                }
                value => SoundChoice {
                    files: files_at(value, &at)?,
                    volume: 1.0,
                },
            };
        sounds.insert(slot, choice);
    }
    Ok(())
}

/// Reads `"icons"`: each icon a file, or `{ "file", "colour" }` where the
/// colour is `tint` (the place's own, as stock), `keep` (the SVG's own), a
/// colour's name such as `accent-text`, or `#rrggbb`. `null` gives a variant
/// the stock icon back.
pub(in super::super) fn read_icons(
    value: &Value,
    place: &str,
    icons: &mut BTreeMap<&'static str, IconChoice>,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    let Value::Object(entries) = value else {
        bail!("\"{place}\" has to be an object");
    };
    for (name, written) in entries {
        let at = format!("{place}.{name}");
        let Some(icon) = icon_named(name) else {
            notes.push(format!("\"{at}\" isn't one of Icebreak's icons; ignored"));
            continue;
        };
        let file = |value: &Value, here: &str| -> Result<PathBuf, Error> {
            let text = value
                .as_str()
                .ok_or_else(|| Error(format!("\"{here}\" names an SVG file in the theme")))?;
            let path = relative(text, here)?;
            let svg = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
            if !svg {
                bail!("\"{here}\" names \"{text}\": icons are .svg files");
            }
            Ok(path)
        };
        let choice = match written {
            Value::Null => {
                icons.remove(icon);
                continue;
            }
            Value::Object(fields) => {
                let mut path = None;
                let mut colour = IconColour::Tint;
                for (key, value) in fields {
                    let here = format!("{at}.{key}");
                    match key.as_str() {
                        "file" => path = Some(file(value, &here)?),
                        "colour" | "color" => {
                            let text = value.as_str().unwrap_or_default();
                            colour = match text {
                                "tint" => IconColour::Tint,
                                "keep" => IconColour::Keep,
                                _ => {
                                    if let Some(token) = COLOURS
                                        .iter()
                                        .chain(EXTRA_COLOURS.iter())
                                        .copied()
                                        .find(|token| *token == text)
                                    {
                                        IconColour::Token(token)
                                    } else if let Some(argb) = parse_colour(text) {
                                        IconColour::Colour(argb)
                                    } else {
                                        bail!(
                                            "\"{here}\" is tint, keep, a colour's name such as accent-text, or a colour such as #ff71ce"
                                        );
                                    }
                                }
                            };
                        }
                        _ => {
                            notes
                                .push(format!("\"{here}\" isn't something an icon takes; ignored"));
                        }
                    }
                }
                IconChoice {
                    file: path.ok_or_else(|| Error(format!("\"{at}\" needs a \"file\"")))?,
                    colour,
                }
            }
            value => IconChoice {
                file: file(value, &at)?,
                colour: IconColour::Tint,
            },
        };
        icons.insert(icon, choice);
    }
    Ok(())
}

/// The loudest a theme's sound plays before any volume: Icebreak's own
/// sounds' peak, 12 dB under full scale, so a theme can't be louder than
/// they are. A quieter file stays as quiet.
pub const PEAK: f32 = 0.25;

/// A sound file decoded whole, as 48 kHz interleaved stereo, lowered to
/// [`PEAK`] if it's louder. Refused if it isn't a sound Icebreak decodes,
/// is silent, or lasts longer than 6 seconds. The decoder runs inside a
/// guard that refuses a file it panics on.
pub fn decode_sound(path: &Path, bytes: &[u8]) -> Result<Vec<i16>, String> {
    if bytes.len() as u64 > MAX_SOUND_BYTES {
        return Err("a sound is at most 1 MiB".into());
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let decoded = std::panic::catch_unwind(|| match extension.as_str() {
        "wav" => wav(bytes),
        #[cfg(feature = "discord")]
        "ogg" | "opus" | "mp3" => icebreak_discord_voice::soundboard::decode(bytes)
            .map_err(|_| "isn't a sound Icebreak can play".to_owned()),
        #[cfg(not(feature = "discord"))]
        "ogg" | "opus" | "mp3" => Err("this Icebreak plays only .wav sounds".to_owned()),
        _ => Err("isn't a sound: use .wav, .ogg, .opus or .mp3".to_owned()),
    });
    let mut samples = match decoded {
        Ok(result) => result?,
        Err(_) => return Err("isn't a sound Icebreak can play".into()),
    };
    if samples.len() > (LONGEST * RATE as f32) as usize * 2 {
        return Err(format!("lasts longer than {LONGEST} seconds"));
    }
    let peak = samples
        .iter()
        .map(|sample| sample.unsigned_abs())
        .max()
        .unwrap_or(0);
    if peak < 16 {
        return Err("is silent".into());
    }
    let most = (PEAK * f32::from(i16::MAX)) as u16;
    if peak > most {
        let gain = f32::from(most) / f32::from(peak);
        for sample in &mut samples {
            *sample = (f32::from(*sample) * gain) as i16;
        }
    }
    samples.shrink_to_fit();
    Ok(samples)
}

/// How long decoded samples last, in seconds.
pub fn seconds(samples: &[i16]) -> f32 {
    samples.len() as f32 / 2.0 / RATE as f32
}

pub(super) const RATE: u32 = icebreak_audio::audio_io::RATE;

/// The longest any theme sound lasts, a ring's.
pub(super) const LONGEST: f32 = 6.0;

/// A RIFF WAVE file of PCM (8, 16, 24 or 32 bits) or 32-bit float samples,
/// mono or stereo, at 8 to 96 kHz, as 48 kHz stereo. Read by hand, bounded
/// by the file's own length: no chunk is trusted past the bytes there are.
pub(super) fn wav(bytes: &[u8]) -> Result<Vec<i16>, String> {
    let refused = || "isn't a WAV file Icebreak reads".to_owned();
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(refused());
    }
    let u16_at = |at: usize| -> Option<u16> {
        Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
    };
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    let mut at = 12;
    let mut format = None;
    let mut data = None;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32_at(at + 4).ok_or_else(refused)? as usize;
        let start = at + 8;
        let end = start
            .checked_add(size)
            .ok_or_else(refused)?
            .min(bytes.len());
        match id {
            b"fmt " => {
                let tag = u16_at(start).ok_or_else(refused)?;
                let channels = u16_at(start + 2).ok_or_else(refused)?;
                let rate = u32_at(start + 4).ok_or_else(refused)?;
                let bits = u16_at(start + 14).ok_or_else(refused)?;
                // WAVE_FORMAT_EXTENSIBLE names its real format in its GUID.
                let tag = if tag == 0xfffe {
                    u16_at(start + 24).ok_or_else(refused)?
                } else {
                    tag
                };
                format = Some((tag, channels, rate, bits));
            }
            b"data" => data = Some(&bytes[start..end]),
            _ => {}
        }
        at = start.saturating_add(size + (size & 1));
    }
    let (tag, channels, rate, bits) = format.ok_or_else(refused)?;
    let data = data.ok_or_else(refused)?;
    if !(1..=2).contains(&channels) || !(8_000..=96_000).contains(&rate) {
        return Err("a WAV sound is mono or stereo, at 8 to 96 kHz".into());
    }
    let width = match (tag, bits) {
        (1, 8) => 1,
        (1, 16) => 2,
        (1, 24) => 3,
        (1, 32) | (3, 32) => 4,
        _ => return Err("a WAV sound is 8, 16, 24 or 32-bit PCM, or 32-bit float".into()),
    };
    let frame = width * usize::from(channels);
    let frames = data.len() / frame;
    if frames > (LONGEST * rate as f32) as usize + rate as usize {
        return Err(format!("lasts longer than {LONGEST} seconds"));
    }
    let sample = |bytes: &[u8]| -> f32 {
        match (tag, width) {
            (_, 1) => (f32::from(bytes[0]) - 128.0) / 128.0,
            (_, 2) => f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32768.0,
            (_, 3) => {
                (i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) >> 8) as f32 / 8_388_608.0
            }
            (3, _) => {
                let value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                if value.is_finite() { value } else { 0.0 }
            }
            _ => {
                i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32
                    / 2_147_483_648.0
            }
        }
    };
    let stereo: Vec<[f32; 2]> = data
        .chunks_exact(frame)
        .map(|frame| {
            let left = sample(&frame[..width]);
            let right = if channels == 2 {
                sample(&frame[width..])
            } else {
                left
            };
            [left, right]
        })
        .collect();
    // To 48 kHz between neighbouring frames: enough for short blips.
    let step = f64::from(rate) / f64::from(RATE);
    let out_frames = (stereo.len() as f64 / step) as usize;
    let mut out = Vec::with_capacity(out_frames * 2);
    for index in 0..out_frames {
        let position = index as f64 * step;
        let first = position as usize;
        let between = (position - first as f64) as f32;
        let a = stereo[first.min(stereo.len() - 1)];
        let b = stereo[(first + 1).min(stereo.len() - 1)];
        for (from, to) in a.iter().zip(b) {
            let value = from * (1.0 - between) + to * between;
            out.push((value.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16);
        }
    }
    if out.is_empty() {
        return Err("the sound is empty".into());
    }
    Ok(out)
}
