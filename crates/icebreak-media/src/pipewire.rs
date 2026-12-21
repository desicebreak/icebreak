//! PipeWire in a binary that links libwebrtc: libwebrtc defines weak stubs
//! of the `pw_*` functions, which the linker takes over libpipewire's own,
//! and which call nothing until libwebrtc has loaded libpipewire. Cameras
//! and screen shares ready them here before they call PipeWire.

unsafe extern "C" {
    /// libwebrtc's `webrtc::InitializePipeWire()`, which loads libpipewire
    /// for the `pw_*` stubs libwebrtc defines in its place, once.
    #[link_name = "_ZN6webrtc18InitializePipeWireEv"]
    fn webrtc_initialize_pipewire() -> bool;
}

/// Loads libpipewire for libwebrtc's stubs; see
/// [`icebreak_media_hw::linux::screencast::set_loader`].
pub(crate) fn load() -> bool {
    // SAFETY: takes nothing, and loads the library once however often
    // it's called.
    unsafe { webrtc_initialize_pipewire() }
}

/// Names [`load`] as what readies PipeWire, before anything calls it.
pub(crate) fn ready() {
    icebreak_media_hw::linux::screencast::set_loader(load);
}
