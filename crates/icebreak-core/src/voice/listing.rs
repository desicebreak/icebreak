//! The microphones, speakers and cameras the system has, and the ids they
//! go by.

use anyhow::Result;
use livekit::PlatformAudio;

use super::{Device, State};

/// The system's microphones, speakers and cameras.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub microphones: Vec<Device>,
    pub speakers: Vec<Device>,
    pub cameras: Vec<Device>,
}

/// The system's devices, listed without opening any of them.
pub fn list_devices() -> Result<Devices> {
    let mut state = State::default();
    devices(&mut state)?;
    Ok(Devices {
        microphones: state.microphones,
        speakers: state.speakers,
        cameras: state.cameras,
    })
}

pub(crate) fn devices(state: &mut State) -> Result<()> {
    state.cameras = crate::camera::list();
    // LiveKit lists them, as the calls through it choose them. Where it can't,
    // as without a sound server it can reach, cpal lists what the system has.
    match audio() {
        Ok(audio) => collect_devices(&audio, state),
        Err(error) => {
            let (microphones, speakers) = crate::audio_io::list_devices().ok_or(error)?;
            (state.microphones, state.speakers) = (microphones, speakers);
        }
    }
    Ok(())
}

pub(crate) fn audio() -> Result<PlatformAudio> {
    crate::leveling::install();
    PlatformAudio::new().map_err(|_| {
        anyhow::anyhow!(
            "Audio devices are unavailable. Check your system's audio service and permissions."
        )
    })
}

pub(crate) fn collect_devices(audio: &PlatformAudio, state: &mut State) {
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
pub(crate) fn device_id(guid: &str, name: &str) -> String {
    if guid.is_empty() {
        format!("{NAMED}{name}")
    } else {
        guid.into()
    }
}

/// Marks a device id made from the device's name.
pub const NAMED: &str = "name:";
