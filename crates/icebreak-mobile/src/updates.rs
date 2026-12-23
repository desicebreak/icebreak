//! The update notice on a phone. Icebreak can't replace itself there and
//! asks for no permission to install: About says whether a newer release is
//! out and opens its page. Obtainium updates what it installed by itself, so
//! such a copy offers no updates at all.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use icebreak_protocol::{
    desktop::{Heard, Offered, UpdateChoices, Updates, UpdatesShown},
    runtime::{BackgroundRuntime, BackgroundTask},
};
use icebreak_releases::{BuildInfo, Looked};

use crate::phone::tell;

/// Whether `installer`, the package that installed this copy, updates it by
/// itself: Obtainium, from GitHub or F-Droid.
#[cfg(any(target_os = "android", test))]
pub fn updated_by(installer: &str) -> bool {
    matches!(
        installer,
        "dev.imranr.obtainium" | "dev.imranr.obtainium.fdroid"
    )
}

/// The last look at the releases, for this run of the app.
pub struct PhoneUpdates {
    runtime: Arc<BackgroundRuntime>,
    build: BuildInfo<'static>,
    looked: Arc<Mutex<Looked>>,
    /// The look under way; dropping it stops it.
    look: Mutex<Option<BackgroundTask<()>>>,
}

impl PhoneUpdates {
    pub fn new(runtime: Arc<BackgroundRuntime>, build: BuildInfo<'static>) -> Self {
        Self {
            runtime,
            build,
            looked: Arc::default(),
            look: Mutex::default(),
        }
    }

    fn looked(&self) -> MutexGuard<'_, Looked> {
        self.looked.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Updates for PhoneUpdates {
    fn look(&self) {
        {
            let mut looked = self.looked();
            if looked.checking {
                return;
            }
            looked.checking = true;
        }
        let shared = self.looked.clone();
        let version = self.build.version();
        let task = self.runtime.spawn(async move {
            let found = icebreak_releases::check(version).await;
            if let Err(error) = &found {
                tracing::warn!(%error, "could not look for a newer release");
            }
            let mut looked = shared.lock().unwrap_or_else(PoisonError::into_inner);
            looked.checking = false;
            looked.found = Some(found);
            drop(looked);
            tell(Heard::Updates);
        });
        *self.look.lock().unwrap_or_else(PoisonError::into_inner) = Some(task);
        tell(Heard::Updates);
    }

    fn shown(&self, choices: &UpdateChoices) -> UpdatesShown {
        let (mut shown, _) = self.looked().shown(&self.build, choices);
        shown.by_hand = true;
        shown
    }

    fn installing(&self) -> bool {
        false
    }

    fn offered(&self, choices: &UpdateChoices) -> Option<Offered> {
        self.looked().offered(&self.build, choices)
    }

    fn install(&self, _: &UpdateChoices) {}

    fn cancel(&self) {}

    fn ready(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use icebreak_protocol::desktop::UpdateStatus;

    use super::*;

    #[test]
    fn only_obtainium_updates_a_copy_by_itself() {
        assert!(updated_by("dev.imranr.obtainium"));
        assert!(updated_by("dev.imranr.obtainium.fdroid"));
        for other in ["", "com.android.packageinstaller", "com.android.vending"] {
            assert!(!updated_by(other), "{other}");
        }
    }

    #[test]
    fn a_phone_shows_a_newer_release_to_open_and_nothing_to_install() {
        let runtime = Arc::new(BackgroundRuntime::new().unwrap());
        let updates = PhoneUpdates::new(runtime, BuildInfo::new("0.5.0", true, None, None));
        let choices = UpdateChoices::default();
        assert_eq!(updates.shown(&choices).status, UpdateStatus::Idle);
        updates.looked().found = Some(Ok(icebreak_releases::parse_releases(
            br#"[{"tag_name": "v0.6.0", "body": "Faster."}]"#,
        )
        .unwrap()));
        let shown = updates.shown(&choices);
        assert_eq!(shown.status, UpdateStatus::Available);
        assert_eq!(shown.latest, "v0.6.0");
        assert!(!shown.can_install && shown.by_hand);
        assert!(updates.offered(&choices).unwrap().page.ends_with("/v0.6.0"));
    }
}
