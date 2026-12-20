//! State the window keeps between frames for `shortcuts`.

use rune::Key;
use rune::Mods;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Shortcut {
    Help,
    Mute,
    Deafen,
    Pins,
    Inbox,
    MarkTopInbox,
    Members,
    Emoji,
    Stickers,
    Upload,
    CopyLink,
    JoinServer,
    CurrentCall,
    Answer,
    StartCall,
    PreviousServer,
    NextServer,
}

#[derive(Deserialize)]
pub struct Binding {
    pub modifiers: Chord,
    pub key: Bound,
    pub action: Shortcut,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Chord {
    Ctrl,
    CtrlShift,
    CtrlAlt,
    CtrlAltShift,
}

impl Chord {
    pub fn held(self, mods: Mods) -> bool {
        let (shift, alt) = match self {
            Self::Ctrl => (false, false),
            Self::CtrlShift => (true, false),
            Self::CtrlAlt => (false, true),
            Self::CtrlAltShift => (true, true),
        };
        mods.primary() && !mods.logo && mods.shift == shift && mods.alt == alt
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Bound {
    Character(char),
    Named(Named),
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Named {
    Enter,
    ArrowUp,
    ArrowDown,
}

impl Bound {
    pub fn matches(&self, key: &Key) -> bool {
        match (self, key) {
            (Self::Character(want), Key::Command(got)) => got.eq_ignore_ascii_case(want),
            (Self::Character(want), Key::Text(got)) => {
                got.chars().eq(std::iter::once(*want))
                    || (want.is_ascii_alphabetic() && got.eq_ignore_ascii_case(&want.to_string()))
            }
            (Self::Named(Named::Enter), Key::Enter) => true,
            (Self::Named(Named::ArrowUp), Key::Up) => true,
            (Self::Named(Named::ArrowDown), Key::Down) => true,
            _ => false,
        }
    }
}
