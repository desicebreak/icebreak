//! Which pictures stay in memory and which are let go.

use super::*;
use icebreak_app_conversation::shelved;

fn icebreak_core_emoji(picture: &str) -> icebreak_model::chat::CustomEmoji {
    icebreak_model::chat::CustomEmoji {
        text: ":one:".into(),
        id: "1".into(),
        animated: false,
        usable: true,
        picture: picture.into(),
    }
}

mod kept;
mod released;
