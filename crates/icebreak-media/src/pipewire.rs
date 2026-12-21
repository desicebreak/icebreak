//! The standard Linux build links PipeWire directly. The optional legacy Matrix
//! backend links libwebrtc, whose weak pw_* stubs need a loader before use.

#[cfg(feature = "legacy-pipewire")]
unsafe extern "C" {
    /// libwebrtc's `webrtc::InitializePipeWire()`, which loads libpipewire
    /// for the `pw_*` stubs libwebrtc defines in its place, once.
    #[link_name = "_ZN6webrtc18InitializePipeWireEv"]
    fn webrtc_initialize_pipewire() -> bool;
}

/// Loads libpipewire for libwebrtc's stubs; see
/// [`icebreak_media_hw::linux::screencast::set_loader`].
#[cfg(feature = "legacy-pipewire")]
pub(crate) fn load() -> bool {
    // SAFETY: takes nothing, and loads the library once however often
    // it's called.
    unsafe { webrtc_initialize_pipewire() }
}

/// Only the legacy Matrix backend needs a loader for PipeWire's symbols.
/// The standard Linux build links PipeWire directly.
pub fn ready() {
    #[cfg(feature = "legacy-pipewire")]
    icebreak_media_hw::linux::screencast::set_loader(load);
}
