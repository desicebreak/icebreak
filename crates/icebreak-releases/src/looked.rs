//! What the last look at the releases found, and what About shows of it:
//! the same on the desktop and on a phone, whose updates differ only in what
//! they can do about a newer release.

use icebreak_protocol::desktop::{Offered, UpdateChoices, UpdateStatus, UpdatesShown};

use crate::{BuildInfo, Outcome, Release, Version, decide};

/// The last look: the releases GitHub listed, or why it couldn't, and
/// whether a look is under way.
#[derive(Default)]
pub struct Looked {
    pub found: Option<Result<Vec<Release>, String>>,
    pub checking: bool,
}

impl Looked {
    /// What the releases found mean for `build` under the person's choices.
    fn outcome(&self, build: &BuildInfo<'_>, choices: &UpdateChoices) -> Option<Outcome> {
        let Some(Ok(found)) = &self.found else {
            return None;
        };
        let current = Version::parse(build.version())?;
        Some(decide(
            found,
            &current,
            build.channel(),
            choices.nightlies,
            choices.skipped.as_deref(),
        ))
    }

    /// The status, the release's tag and its notes; and the release that can
    /// be updated to, for whatever the platform offers of it.
    pub fn shown(
        &self,
        build: &BuildInfo<'_>,
        choices: &UpdateChoices,
    ) -> (UpdatesShown, Option<Release>) {
        let mut shown = UpdatesShown::default();
        let mut available = None;
        shown.status = match &self.found {
            _ if self.checking => UpdateStatus::Checking,
            None => UpdateStatus::Idle,
            Some(Err(why)) => {
                shown.error.clone_from(why);
                UpdateStatus::Failed
            }
            Some(Ok(_)) => match self.outcome(build, choices) {
                None | Some(Outcome::UpToDate) => UpdateStatus::Current,
                Some(Outcome::FromSource) => UpdateStatus::Source,
                Some(Outcome::Available(release)) => {
                    shown.latest.clone_from(&release.tag);
                    shown.notes.clone_from(&release.notes);
                    available = Some(release);
                    UpdateStatus::Available
                }
                Some(Outcome::Skipped(release)) => {
                    shown.latest = release.tag;
                    shown.notes = release.notes;
                    UpdateStatus::Skipped
                }
            },
        };
        (shown, available)
    }

    /// The newest release the choices let through, skipped or not.
    pub fn offered(&self, build: &BuildInfo<'_>, choices: &UpdateChoices) -> Option<Offered> {
        let (release, skipped) = match self.outcome(build, choices)? {
            Outcome::Available(release) => (release, false),
            Outcome::Skipped(release) => (release, true),
            Outcome::UpToDate | Outcome::FromSource => return None,
        };
        Some(Offered {
            tag: release.tag,
            page: release.page,
            skipped,
        })
    }

    /// The release an update would install: the one offered and not skipped.
    pub fn available(&self, build: &BuildInfo<'_>, choices: &UpdateChoices) -> Option<Release> {
        match self.outcome(build, choices)? {
            Outcome::Available(release) => Some(release),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(tags: &[&str]) -> Looked {
        let json = tags
            .iter()
            .map(|tag| format!(r#"{{"tag_name": "{tag}", "body": "news of {tag}"}}"#))
            .collect::<Vec<_>>()
            .join(",");
        Looked {
            found: Some(Ok(
                crate::parse_releases(format!("[{json}]").as_bytes()).unwrap()
            )),
            checking: false,
        }
    }

    fn release_build(version: &str) -> BuildInfo<'_> {
        BuildInfo::new(version, true, None, None)
    }

    #[test]
    fn a_newer_release_is_shown_with_its_notes_and_page() {
        let looked = found(&["v0.6.0", "v0.7.0-nightly.20261223.1"]);
        let build = release_build("0.5.0");
        let choices = UpdateChoices::default();
        let (shown, available) = looked.shown(&build, &choices);
        assert_eq!(shown.status, UpdateStatus::Available);
        assert_eq!(shown.latest, "v0.6.0");
        assert_eq!(shown.notes, "news of v0.6.0");
        assert_eq!(available.unwrap().tag, "v0.6.0");
        let offered = looked.offered(&build, &choices).unwrap();
        assert!(offered.page.ends_with("/releases/tag/v0.6.0"));
        assert!(!offered.skipped);
    }

    #[test]
    fn a_skipped_release_is_linked_and_not_available() {
        let looked = found(&["v0.6.0"]);
        let build = release_build("0.5.0");
        let choices = UpdateChoices {
            nightlies: false,
            skipped: Some("v0.6.0".into()),
        };
        let (shown, available) = looked.shown(&build, &choices);
        assert_eq!(shown.status, UpdateStatus::Skipped);
        assert!(available.is_none());
        assert!(looked.offered(&build, &choices).unwrap().skipped);
        assert!(looked.available(&build, &choices).is_none());
    }

    #[test]
    fn a_build_from_source_and_a_failed_look_offer_nothing() {
        let looked = found(&["v9.0.0"]);
        let source = BuildInfo::new("0.5.0", false, None, None);
        let choices = UpdateChoices::default();
        assert_eq!(
            looked.shown(&source, &choices).0.status,
            UpdateStatus::Source
        );
        assert!(looked.offered(&source, &choices).is_none());
        let failed = Looked {
            found: Some(Err("no network".into())),
            checking: false,
        };
        let shown = failed.shown(&release_build("0.5.0"), &choices).0;
        assert_eq!(shown.status, UpdateStatus::Failed);
        assert_eq!(shown.error, "no network");
    }
}
