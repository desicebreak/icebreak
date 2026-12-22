//! What a phone gives the window in place of a desktop: nothing of the
//! desktop's, but the permission prompts, which Android's activity shows
//! (`android.rs`) and answers through the [`Tell`] the window hands over, the
//! share sheet, and on Android the system's photo picker and camera app
//! (`share.rs`). iOS shows its own prompt when the microphone is first
//! opened, and Rune shows its share sheet.

use std::sync::OnceLock;

use icebreak_protocol::{
    desktop::{Desktop, Tell},
    share::{ShareSheet, Sharing},
};

/// The window's ear, for the answer to a prompt.
static TELL: OnceLock<Tell> = OnceLock::new();

/// Tells the window the microphone's prompt was answered.
#[cfg(target_os = "android")]
pub fn microphone_answered(granted: bool) {
    if let Some(tell) = TELL.get() {
        tell(icebreak_protocol::desktop::Heard::Microphone(granted));
    }
}

/// Hands the window the files the picker or the camera gave.
#[cfg(target_os = "android")]
pub fn pictures_taken(files: Option<Vec<std::path::PathBuf>>) {
    if let Some(tell) = TELL.get() {
        tell(icebreak_protocol::desktop::Heard::Pictures(files));
    }
}

/// The phone: no tray, updates or second instance, and a microphone that
/// needs the person's permission.
pub struct Phone;

impl Desktop for Phone {
    fn start(&self, tell: Tell) {
        let _ = TELL.set(tell);
    }

    fn microphone_allowed(&self) -> bool {
        #[cfg(target_os = "android")]
        return crate::android::microphone_granted();
        #[cfg(not(target_os = "android"))]
        true
    }

    fn ask_microphone(&self) {
        #[cfg(target_os = "android")]
        crate::android::ask_microphone();
    }

    fn share_sheet(&self) -> ShareSheet {
        if cfg!(target_os = "android") {
            ShareSheet::Own
        } else if cfg!(target_os = "ios") {
            ShareSheet::Window
        } else {
            ShareSheet::Absent
        }
    }

    fn share(&self, sharing: Sharing) {
        #[cfg(target_os = "android")]
        crate::share::send(sharing);
        #[cfg(not(target_os = "android"))]
        let _ = sharing;
    }

    fn system_pictures(&self) -> bool {
        cfg!(target_os = "android")
    }

    fn pick_photos(&self) {
        #[cfg(target_os = "android")]
        crate::share::pick_photos();
    }

    fn take_photo(&self) {
        #[cfg(target_os = "android")]
        crate::share::take_photo();
    }
}
