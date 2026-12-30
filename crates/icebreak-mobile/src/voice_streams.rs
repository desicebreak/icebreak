//! Marks the sound a call opens as a call's. Android 12 and later drops the
//! communication mode, and with it the route chosen for the call, a few
//! seconds after an app asks for it unless that app plays or records voice
//! communication, and cpal can't say what its AAudio streams are for.
//!
//! The linker sends this library's `AAudioStreamBuilder_openStream` here
//! (`build.rs`, `--wrap`), and a stream opened during a call gets the voice
//! usage first. That came with Android 9, so it's looked up as it's needed;
//! on Android 8 streams open as they are.
//!
//! The usage is for what plays, and the speakers' stream, open for the whole
//! call, is enough to keep the mode. The microphone keeps AAudio's own
//! preset, voice recognition, unless the voice settings have the phone cancel
//! echo and noise in place of Icebreak: that's what the voice communication
//! one does, and in a quiet room a Galaxy S25+ then gives pure silence broken
//! up by moments of sound.

use std::{
    ffi::{CStr, c_void},
    sync::atomic::{AtomicBool, Ordering},
};

static IN_CALL: AtomicBool = AtomicBool::new(false);

/// `AAUDIO_USAGE_VOICE_COMMUNICATION`.
const USAGE: i32 = 2;
/// `AAUDIO_CONTENT_TYPE_SPEECH`.
const CONTENT: i32 = 1;
/// `AAUDIO_INPUT_PRESET_VOICE_COMMUNICATION`, the phone's own processing.
const PRESET: i32 = 7;

type Set = unsafe extern "C" fn(*mut c_void, i32);

/// Whether streams opened from now on are a call's. Told as a call starts,
/// before it connects and opens any, and as it ends.
pub fn in_call(now: bool) {
    IN_CALL.store(now, Ordering::Release);
}

/// The system's `name` setter, where this Android has it.
fn setter(name: &CStr) -> Option<Set> {
    // SAFETY: the system's library, which this one already links.
    let library = unsafe { libc::dlopen(c"libaaudio.so".as_ptr(), libc::RTLD_NOW) };
    if library.is_null() {
        return None;
    }
    // SAFETY: a handle just opened, and a C string.
    let found = unsafe { libc::dlsym(library, name.as_ptr()) };
    // SAFETY: each name asked for here takes a builder and an `int32_t`.
    (!found.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, Set>(found) })
}

unsafe extern "C" {
    fn __real_AAudioStreamBuilder_openStream(builder: *mut c_void, stream: *mut *mut c_void)
    -> i32;
}

/// # Safety
/// As `AAudioStreamBuilder_openStream`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_AAudioStreamBuilder_openStream(
    builder: *mut c_void,
    stream: *mut *mut c_void,
) -> i32 {
    let call = IN_CALL.load(Ordering::Acquire);
    // Out of a call too, so the mic test sounds as a call does.
    let phone_cleans = icebreak_audio::audio_io::phone_cleans();
    for (wanted, name, value) in [
        (call, c"AAudioStreamBuilder_setUsage", USAGE),
        (call, c"AAudioStreamBuilder_setContentType", CONTENT),
        (phone_cleans, c"AAudioStreamBuilder_setInputPreset", PRESET),
    ] {
        if wanted && let Some(set) = setter(name) {
            // SAFETY: the caller's builder, not yet opened.
            unsafe { set(builder, value) };
        }
    }
    // SAFETY: the caller's own arguments.
    unsafe { __real_AAudioStreamBuilder_openStream(builder, stream) }
}
