use super::*;

/// A mono 16-bit WAV of `seconds` of a sine at `rate`.
pub(crate) fn sine_wav(rate: u32, seconds: f32, amplitude: f32) -> Vec<u8> {
    let frames = (rate as f32 * seconds) as usize;
    let mut data = Vec::with_capacity(frames * 2);
    for index in 0..frames {
        let value = (std::f32::consts::TAU * 660.0 * index as f32 / rate as f32).sin();
        data.extend_from_slice(&((value * amplitude * 32767.0) as i16).to_le_bytes());
    }
    let mut file = Vec::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&(rate * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file.extend_from_slice(&data);
    file
}

#[test]
fn decodes_a_wav_to_48_khz_stereo_no_louder_than_icebreaks_own() {
    let samples = decode_sound(Path::new("a.wav"), &sine_wav(44_100, 0.25, 1.0)).unwrap();
    assert!((seconds(&samples) - 0.25).abs() < 0.01);
    let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
    assert!(peak <= (PEAK * 32767.0) as u16 + 1, "peaks at {peak}");
    // A quieter sound stays as quiet.
    let quiet = decode_sound(Path::new("a.wav"), &sine_wav(48_000, 0.1, 0.1)).unwrap();
    let peak = quiet.iter().map(|s| s.unsigned_abs()).max().unwrap();
    assert!((3000..3400).contains(&peak), "peaks at {peak}");
}

#[test]
fn refuses_what_isnt_a_short_sound() {
    for (bytes, why) in [
        (b"RIFF\0\0\0\0WAVEjunk".to_vec(), "WAV file"),
        (sine_wav(48_000, 7.0, 0.5), "longer than"),
        (sine_wav(48_000, 0.2, 0.0), "silent"),
        (vec![0; 2 << 20], "at most 1 MiB"),
    ] {
        let error = decode_sound(Path::new("a.wav"), &bytes).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
    // A chunk that says it's larger than the file reads only what's there.
    let mut lying = sine_wav(48_000, 0.1, 0.5);
    let at = lying.len() - 9600 - 4;
    lying[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(decode_sound(Path::new("a.wav"), &lying).is_ok());
    assert!(decode_sound(Path::new("a.flac"), &lying).is_err());
}

#[test]
fn reads_sounds_and_icons_by_their_closed_names() {
    let mut sounds = BTreeMap::new();
    let mut icons = BTreeMap::new();
    let mut notes = Vec::new();
    read_sounds(
        &serde_json::json!({
            "message": "sounds/drop.ogg",
            "send": ["sounds/a.wav", "sounds/b.wav"],
            "hover": { "file": "sounds/tick.wav", "volume": 0.4 },
            "sneeze": "sounds/x.wav"
        }),
        "sounds",
        &mut sounds,
        &mut notes,
    )
    .unwrap();
    assert_eq!(sounds.len(), 3);
    assert_eq!(sounds[&SoundSlot::Send].files.len(), 2);
    assert_eq!(sounds[&SoundSlot::Hover].volume, 0.4);
    read_icons(
        &serde_json::json!({
            "hash": "icons/hash.svg",
            "logo": { "file": "icons/logo.svg", "colour": "keep" },
            "pin": { "file": "icons/pin.svg", "colour": "accent-text" },
            "x": { "file": "icons/x.svg", "colour": "#ff71ce" },
            "teapot": "icons/teapot.svg"
        }),
        "icons",
        &mut icons,
        &mut notes,
    )
    .unwrap();
    assert_eq!(icons["logo"].colour, IconColour::Keep);
    assert_eq!(icons["pin"].colour, IconColour::Token("accent-text"));
    assert_eq!(icons["x"].colour, IconColour::Colour(0xffff71ce));
    assert_eq!(notes.len(), 2, "{notes:?}");
    for (bad, why) in [
        (
            serde_json::json!({ "hash": "https://x/y.svg" }),
            "never links",
        ),
        (
            serde_json::json!({ "hash": "icons/hash.png" }),
            ".svg files",
        ),
        (
            serde_json::json!({ "hash": { "file": "a.svg", "colour": "plaid" } }),
            "tint, keep",
        ),
    ] {
        let error = read_icons(&bad, "icons", &mut icons, &mut notes).unwrap_err();
        assert!(error.0.contains(why), "{error}");
    }
    for (bad, why) in [
        (
            serde_json::json!({ "send": "../a.wav" }),
            "inside the theme",
        ),
        (serde_json::json!({ "send": "a.flac" }), ".wav, .ogg"),
        (
            serde_json::json!({ "send": { "file": "a.wav", "volume": 2 } }),
            "outside 0 to 1",
        ),
        (serde_json::json!({ "send": [] }), "1 to 8"),
    ] {
        let error = read_sounds(&bad, "sounds", &mut sounds, &mut notes).unwrap_err();
        assert!(error.0.contains(why), "{error}");
    }
}

#[test]
fn every_icebreak_sound_has_a_slot() {
    for sound in icebreak_audio::sounds::Sound::ALL {
        assert_eq!(SoundSlot::of_sound(sound).app_sound(), Some(sound));
    }
    assert!(SoundSlot::Hover.interface() && !SoundSlot::Ringback.interface());
}
