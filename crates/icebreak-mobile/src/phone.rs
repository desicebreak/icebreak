//! What a phone gives the window in place of a desktop: nothing of the
//! desktop's, but the permission prompts, which Android's activity shows
//! (`android.rs`) and answers through the [`Tell`] the window hands over, the
//! share sheet, on Android the system's photo picker and camera app
//! (`share.rs`) and its side of a call (`android_call.rs`), and the notice of
//! a newer release (`updates.rs`). iOS shows its own
//! prompt when the microphone is first opened, Rune shows its share sheet,
//! and it has nothing for a call yet.

use std::sync::{Arc, Mutex, PoisonError};

use icebreak_protocol::{
    desktop::{Desktop, Heard, Tell, Updates, background::Background},
    share::{ShareSheet, Sharing},
};

use crate::updates::PhoneUpdates;

/// The window's ear, for the answer to a prompt. The newest window's: Android
/// makes another with each new activity of the same process.
static TELL: Mutex<Option<Tell>> = Mutex::new(None);

/// Tells the window what the phone heard.
pub fn tell(heard: Heard) {
    // Cloned out, so the lock isn't held while the window is told.
    let tell = TELL.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(tell) = tell {
        tell(heard);
    }
}

/// Hands the window the files the picker or the camera gave.
#[cfg(target_os = "android")]
pub fn pictures_taken(files: Option<Vec<std::path::PathBuf>>) {
    tell(Heard::Pictures(files));
}

/// Closes the page [`Phone::show_page`] showed, once nothing serves it.
pub fn close_page(url: &str) {
    #[cfg(target_os = "android")]
    crate::android::close_page(url);
    #[cfg(target_os = "ios")]
    crate::ios_page::close(url);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = url;
}

/// A phone whose system stops the app in the background: it hides what it
/// draws, and can keep nothing going.
#[cfg(not(target_os = "android"))]
struct Suspended;

#[cfg(not(target_os = "android"))]
impl Background for Suspended {
    fn hidden(&self, hidden: bool) {
        icebreak_discord_api::media_policy::set_hidden(hidden);
    }

    #[cfg(target_os = "ios")]
    fn badge(&self, unread: u32) {
        rune_notify::set_badge(unread);
    }
}

/// The phone: no tray or second instance, updates it only tells of, and a
/// microphone that needs the person's permission.
#[derive(Default)]
pub struct Phone {
    /// None where something else updates this copy.
    pub updates: Option<PhoneUpdates>,
}

impl Desktop for Phone {
    fn updates(&self) -> Option<&dyn Updates> {
        self.updates.as_ref().map(|updates| updates as &dyn Updates)
    }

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

    fn shows_pages(&self) -> bool {
        cfg!(any(target_os = "android", target_os = "ios"))
    }

    fn show_page(&self, url: &str) -> bool {
        // Any other address is the browser's, a loopback one in a message too.
        if !icebreak_discord_api::captcha::is_page(url) {
            return false;
        }
        #[cfg(target_os = "android")]
        return crate::android::show_page(url);
        #[cfg(target_os = "ios")]
        return crate::ios_page::show(url);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        false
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

    #[cfg(target_os = "android")]
    fn calls(&self) -> Option<std::sync::Arc<dyn icebreak_protocol::desktop::calls::Calls>> {
        Some(std::sync::Arc::new(crate::android_call::AndroidCalls))
    }

    fn background(&self) -> Option<Arc<dyn Background>> {
        #[cfg(target_os = "android")]
        return Some(Arc::new(crate::android_background::AndroidBackground));
        #[cfg(not(target_os = "android"))]
        Some(Arc::new(Suspended))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn the_newest_window_hears_the_phone() {
        let heard = [(); 2].map(|()| Arc::new(AtomicUsize::new(0)));
        for count in &heard {
            let count = count.clone();
            Phone::default().start(Arc::new(move |_| {
                count.fetch_add(1, Ordering::Relaxed);
            }));
        }
        tell(Heard::Microphone(true));
        assert_eq!(heard.map(|count| count.load(Ordering::Relaxed)), [0, 1]);
    }
}
