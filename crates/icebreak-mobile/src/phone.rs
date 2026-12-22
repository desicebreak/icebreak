//! What a phone gives the window in place of a desktop: nothing of the
//! desktop's, but the permission prompts, which Android's activity shows
//! (`android.rs`) and answers through the [`Tell`] the window hands over. iOS
//! shows its own when the microphone is first opened.

use std::sync::{Mutex, PoisonError};

use icebreak_protocol::desktop::{Desktop, Tell};

/// The window's ear, for the answer to a prompt. The newest window's: Android
/// makes another with each new activity of the same process.
static TELL: Mutex<Option<Tell>> = Mutex::new(None);

/// Tells the window the microphone's prompt was answered.
#[cfg(any(target_os = "android", test))]
pub fn microphone_answered(granted: bool) {
    // Cloned out, so the lock isn't held while the window is told.
    let tell = TELL.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(tell) = tell {
        tell(icebreak_protocol::desktop::Heard::Microphone(granted));
    }
}

/// The phone: no tray, updates or second instance, and a microphone that
/// needs the person's permission.
pub struct Phone;

impl Desktop for Phone {
    fn start(&self, tell: Tell) {
        *TELL.lock().unwrap_or_else(PoisonError::into_inner) = Some(tell);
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

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use super::*;

    #[test]
    fn the_newest_window_hears_the_phone() {
        let heard = [(); 2].map(|()| Arc::new(AtomicUsize::new(0)));
        for count in &heard {
            let count = count.clone();
            Phone.start(Arc::new(move |_| {
                count.fetch_add(1, Ordering::Relaxed);
            }));
        }
        microphone_answered(true);
        assert_eq!(heard.map(|count| count.load(Ordering::Relaxed)), [0, 1]);
    }
}
