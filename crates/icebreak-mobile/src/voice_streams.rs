//! Marks the sound a call opens as a call's. Android 12 and later drops the
//! communication mode, and with it the route chosen for the call, a few
//! seconds after an app asks for it unless that app plays or records voice
//! communication, and cpal can't say what its AAudio streams are for.
//!
//! The linker sends this library's `AAudioStreamBuilder_openStream` here
//! (`build.rs`, `--wrap`), and a stream opened during a call gets the voice
//! usage and microphone preset first. Those came with Android 9, so they're
//! looked up as they're needed; on Android 8 streams open as they are.

use std::{
    ffi::{CStr, c_void},
    sync::atomic::{AtomicBool, Ordering},
};

static IN_CALL: AtomicBool = AtomicBool::new(false);

/// `AAUDIO_USAGE_VOICE_COMMUNICATION`.
const USAGE: i32 = 2;
/// `AAUDIO_CONTENT_TYPE_SPEECH`.
const CONTENT: i32 = 1;
/// `AAUDIO_INPUT_PRESET_VOICE_COMMUNICATION`, the platform's echo cancelling.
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
    if IN_CALL.load(Ordering::Acquire) {
        for (name, value) in [
            (c"AAudioStreamBuilder_setUsage", USAGE),
            (c"AAudioStreamBuilder_setContentType", CONTENT),
            (c"AAudioStreamBuilder_setInputPreset", PRESET),
        ] {
            if let Some(set) = setter(name) {
                // SAFETY: the caller's builder, not yet opened.
                unsafe { set(builder, value) };
            }
        }
    }
    // SAFETY: the caller's own arguments.
    unsafe { __real_AAudioStreamBuilder_openStream(builder, stream) }
}
