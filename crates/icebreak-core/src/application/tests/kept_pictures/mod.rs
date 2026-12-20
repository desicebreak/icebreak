//! Which pictures stay in memory and which are let go.

use super::*;
use crate::application::conversation::shelved;

fn icebreak_core_emoji(picture: &str) -> crate::chat::CustomEmoji {
    crate::chat::CustomEmoji {
        text: ":one:".into(),
        id: "1".into(),
        animated: false,
        usable: true,
        picture: picture.into(),
    }
}

mod kept;
mod released;
