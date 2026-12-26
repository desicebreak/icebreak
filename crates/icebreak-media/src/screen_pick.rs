//! Asking the screen cast portal what to share, for Discord's share and a
//! call's own, and what the voice panel says when it gives nothing.

use anyhow::{Result, anyhow};
use icebreak_media_hw::linux::screencast::{Picked, Portal, Unpicked};
use icebreak_model::voice::{NO_SCREEN_PICKER, NO_SCREEN_PORTAL, SCREEN_PICKER_FAILED};

/// What [`ask`] gives.
pub(crate) type Choice = Result<Option<(Portal, Picked)>>;

/// What the portal's dialog picks, the cursor drawn in or left out; none
/// when the person closes it, which is no error. An error is a sentence for
/// the voice panel.
pub(crate) fn ask(cursor: bool) -> Choice {
    match Portal::pick(cursor) {
        Ok(picked) => Ok(Some(picked)),
        Err(why) => match says(why) {
            Some(error) => Err(anyhow!(error)),
            None => Ok(None),
        },
    }
}

fn says(why: Unpicked) -> Option<&'static str> {
    match why {
        Unpicked::NoPortal => Some(NO_SCREEN_PORTAL),
        Unpicked::NoDialog => Some(NO_SCREEN_PICKER),
        Unpicked::Failed => Some(SCREEN_PICKER_FAILED),
        Unpicked::Cancelled => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use icebreak_model::voice::said;

    #[test]
    fn the_voice_panel_says_why_there_is_no_picker() {
        for why in [Unpicked::NoPortal, Unpicked::NoDialog, Unpicked::Failed] {
            let error = says(why).expect("an error to show");
            // As a share's worker and its call pass it on.
            let passed = format!("{:#}", anyhow!(error));
            assert_eq!(said(&passed, "Failed.", "Missing."), error);
        }
        assert_eq!(
            says(Unpicked::Cancelled),
            None,
            "a person changed their mind"
        );
    }
}
