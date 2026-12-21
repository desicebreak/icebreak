//! The microphones and speakers the system has, and the ids they go by.
//! Cameras are listed by `camera`; `voice` puts the two together.
//!
//! cpal lists them (`portable::list`), named as libwebrtc names
//! PulseAudio's, unless LiveKit's calls are built in (the `livekit` feature,
//! which only Matrix's `matrix-libwebrtc` engine turns on): then LiveKit lists
//! them, as its calls choose them, and cpal only where LiveKit can't.

use anyhow::Result;
#[cfg(feature = "livekit")]
use livekit::PlatformAudio;

#[cfg(feature = "livekit")]
use icebreak_model::voice::Device;
use icebreak_model::voice::{Devices, NAMED, State};

const UNAVAILABLE: &str =
    "Audio devices are unavailable. Check your system's audio service and permissions.";

/// The system's microphones and speakers, listed without opening any of
/// them. `cameras` is left empty: `voice::list_devices` fills it.
pub fn list_devices() -> Result<Devices> {
    let mut state = State::default();
    audio_devices(&mut state)?;
    Ok(Devices {
        microphones: state.microphones,
        speakers: state.speakers,
        cameras: Vec::new(),
    })
}

pub fn audio_devices(state: &mut State) -> Result<()> {
    // LiveKit lists them, as the calls through it choose them. Where it can't,
    // as without a sound server it can reach, cpal lists what the system has.
    #[cfg(feature = "livekit")]
    let unavailable = match audio() {
        Ok(audio) => {
            collect_devices(&audio, state);
            return Ok(());
        }
        Err(error) => error,
    };
    #[cfg(not(feature = "livekit"))]
    let unavailable = anyhow::anyhow!(UNAVAILABLE);
    let (microphones, speakers) = super::list_devices().ok_or(unavailable)?;
    (state.microphones, state.speakers) = (microphones, speakers);
    Ok(())
}

/// LiveKit's audio devices, with Icebreak's leveling installed in what it
/// captures.
#[cfg(feature = "livekit")]
pub fn audio() -> Result<PlatformAudio> {
    crate::leveling::install();
    PlatformAudio::new().map_err(|_| anyhow::anyhow!(UNAVAILABLE))
}

#[cfg(feature = "livekit")]
pub fn collect_devices(audio: &PlatformAudio, state: &mut State) {
    state.microphones = audio
        .recording_devices()
        .map(|device| Device {
            id: device_id(device.id.as_str(), &device.name),
            name: device.name,
        })
        .collect();
    state.speakers = audio
        .playout_devices()
        .map(|device| Device {
            id: device_id(device.id.as_str(), &device.name),
            name: device.name,
        })
        .collect();
}

/// WebRTC's PulseAudio devices have no GUID, and LiveKit selects only by GUID,
/// which would always pick the first device. Those devices go by name instead,
/// as `name:` and the name WebRTC reports.
pub fn device_id(guid: &str, name: &str) -> String {
    if guid.is_empty() {
        format!("{NAMED}{name}")
    } else {
        guid.into()
    }
}
