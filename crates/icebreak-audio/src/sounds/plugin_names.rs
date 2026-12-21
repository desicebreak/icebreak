//! Tests that every sound has the name a plugin's manifest writes.

use super::*;

#[test]
fn every_sound_has_the_name_a_manifest_writes() {
    for sound in Sound::ALL {
        assert!(
            icebreak_plugin_api::account::SOUND_EVENTS.contains(&event_name(sound)),
            "{sound:?}"
        );
    }
    assert_eq!(
        icebreak_plugin_api::account::SOUND_EVENTS.len(),
        Sound::ALL.len()
    );
}
