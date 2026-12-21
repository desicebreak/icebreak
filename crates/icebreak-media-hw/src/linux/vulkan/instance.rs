//! The process's Vulkan instance, made once and shared by the probes and
//! every device while any of them holds it, and let go after: loading the
//! drivers costs tens of milliseconds and some of them megabytes.

use std::sync::{Arc, Mutex, Weak};

use anyhow::{Context as _, Result, anyhow};
use vulkanalia::{
    Entry, Instance,
    loader::{LIBRARY, LibloadingLoader},
    prelude::v1_3::*,
    vk,
};

/// The system's Vulkan loader and an instance of it.
pub(super) struct Vulkan {
    // Kept loaded while the instance lives.
    _entry: Entry,
    pub instance: Instance,
}

/// The instance while something holds it.
static SHARED: Mutex<Weak<Vulkan>> = Mutex::new(Weak::new());

/// The shared instance, made when nothing holds one.
pub(super) fn vulkan() -> Result<Arc<Vulkan>> {
    let mut shared = SHARED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(vulkan) = shared.upgrade() {
        return Ok(vulkan);
    }
    // SAFETY: libvulkan is the system's Vulkan loader; its functions are
    // called as the spec gives them, and the instance is destroyed before
    // the loader goes, in Drop.
    let vulkan = Arc::new(unsafe {
        let loader =
            LibloadingLoader::new(LIBRARY).map_err(|error| anyhow!("no Vulkan loader: {error}"))?;
        let entry = Entry::new(loader).map_err(|error| anyhow!("no Vulkan loader: {error}"))?;
        let application = vk::ApplicationInfo::builder()
            .application_name(b"Icebreak\0")
            .api_version(vk::make_version(1, 3, 0));
        let instance = entry
            .create_instance(
                &vk::InstanceCreateInfo::builder().application_info(&application),
                None,
            )
            .context("Vulkan made no instance")?;
        Vulkan {
            _entry: entry,
            instance,
        }
    });
    *shared = Arc::downgrade(&vulkan);
    Ok(vulkan)
}

impl Drop for Vulkan {
    fn drop(&mut self) {
        // SAFETY: every device made on the instance holds it, so they have
        // all been destroyed by now.
        unsafe { self.instance.destroy_instance(None) }
    }
}

/// Keeps the shared instance while it's held, so probes one after another
/// make it once.
pub struct Keep {
    _held: Arc<Vulkan>,
}

/// Holds the shared instance, where there's a Vulkan loader.
pub fn keep() -> Option<Keep> {
    vulkan().ok().map(|held| Keep { _held: held })
}
