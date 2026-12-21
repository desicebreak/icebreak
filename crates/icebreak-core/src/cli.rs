use anyhow::Result;

/// List native audio devices without creating or publishing a microphone track.
pub fn audio_devices() -> Result<()> {
    let devices = icebreak_audio::audio_io::listing::list_devices()?;
    println!("Microphones:");
    for device in devices.microphones {
        println!("{}", device.name);
    }
    println!("Speakers:");
    for device in devices.speakers {
        println!("{}", device.name);
    }
    println!("Cameras:");
    for device in icebreak_media::camera::list() {
        println!("{}", device.name);
    }
    println!("No microphone track was created or published, and no camera filmed.");
    Ok(())
}

#[cfg(feature = "plugins")]
pub use icebreak_app_state::plugins::{
    NO_PLUGINS, NO_PLUGINS_HELP, parse_no_plugins, plugins_allowed,
};
