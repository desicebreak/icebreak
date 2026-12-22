//! What a phone gives the window in place of a desktop: nothing of the
//! desktop's, but the permission prompts, which Android's activity shows
//! (`android.rs`) and answers through the [`Tell`] the window hands over. iOS
//! shows its own when the microphone is first opened.

use std::sync::OnceLock;

use icebreak_protocol::desktop::{Desktop, Tell};

/// The window's ear, for the answer to a prompt.
static TELL: OnceLock<Tell> = OnceLock::new();

/// Tells the window the microphone's prompt was answered.
#[cfg(target_os = "android")]
pub fn microphone_answered(granted: bool) {
    if let Some(tell) = TELL.get() {
        tell(icebreak_protocol::desktop::Heard::Microphone(granted));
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
}
