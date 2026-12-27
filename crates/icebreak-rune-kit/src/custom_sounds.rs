//! Custom sound files for Icebreak's sounds, stored decoded in
//! `<root>/custom-sounds/<slot>.pcm` (48 kHz interleaved stereo i16), matching
//! `icebreak-iced`'s on-disk format and `layout.toml` keys.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use icebreak_audio::sounds::{RATE, Sound};
use icebreak_text::i18n::{fill, tr};
use icebreak_themes::themes::media::{self, SoundSlot};

pub type CustomSounds = BTreeMap<SoundSlot, Arc<[i16]>>;

/// What a sound plays while the custom sound set is enabled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    #[default]
    Default,
    File,
}

fn path(root: &Path, slot: SoundSlot) -> PathBuf {
    root.join("custom-sounds")
        .join(format!("{}.pcm", slot.name()))
}

pub fn decode(slot: SoundSlot, file: &Path) -> Result<Arc<[i16]>, String> {
    let bytes = read(file, media::MAX_SOUND_BYTES)
        .map_err(|error| fill(tr("Couldn't read the selected file. {}"), &[&error]))?;
    let samples = media::decode_sound(file, &bytes)
        .map_err(|error| fill(tr("The selected file {}."), &[&error]))?;
    let longest = slot.longest();
    if media::seconds(&samples) > longest {
        return Err(fill(
            tr("Use a sound no longer than {} seconds."),
            &[&longest],
        ));
    }
    Ok(samples.into())
}

pub fn load(root: &Path) -> CustomSounds {
    let mut sounds = CustomSounds::new();
    for slot in Sound::ALL.map(SoundSlot::of_sound) {
        let max_bytes = (slot.longest() * RATE as f32) as u64 * 4;
        match read(&path(root, slot), max_bytes) {
            Ok(bytes) if !bytes.is_empty() && bytes.len().is_multiple_of(4) => {
                let (pairs, _) = bytes.as_chunks::<2>();
                let samples = pairs.iter().copied().map(i16::from_le_bytes).collect();
                sounds.insert(slot, samples);
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                tracing::warn!(?slot, %error, "could not load a custom sound");
            }
            Ok(_) | Err(_) => {}
        }
    }
    sounds
}

pub fn save(root: &Path, slot: SoundSlot, samples: &[i16]) -> io::Result<()> {
    let target = path(root, slot);
    let folder = target.parent().expect("a custom sound has a folder");
    fs::create_dir_all(folder)?;
    let tmp = folder.join(format!(".{}.pcm.tmp", slot.name()));
    {
        let file = File::create(&tmp)?;
        let mut writer = BufWriter::new(file);
        for sample in samples {
            writer.write_all(&sample.to_le_bytes())?;
        }
        writer.flush()?;
    }
    fs::rename(&tmp, &target)?;
    Ok(())
}

pub fn remove(root: &Path, slot: SoundSlot) -> io::Result<()> {
    match fs::remove_file(path(root, slot)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn read(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The file is too large.",
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_sound_save_load_and_remove_round_trip() {
        let dir =
            std::env::temp_dir().join(format!("icebreak-custom-sound-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let samples = vec![100i16, -100, 200, -200];
        save(&dir, SoundSlot::Message, &samples).unwrap();
        let loaded = load(&dir);
        assert_eq!(
            loaded.get(&SoundSlot::Message).map(|s| s.as_ref()),
            Some(samples.as_slice())
        );
        remove(&dir, SoundSlot::Message).unwrap();
        assert!(load(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
