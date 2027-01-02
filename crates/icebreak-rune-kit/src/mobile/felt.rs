//! What a phone or tablet vibrates for (docs/client/rune.md, "Holding and
//! feeling"). The system's own touch feedback setting stands over all of it.

use icebreak_app_state::Action;
use icebreak_model::voice::Command;
use rune::{Haptic, ImpactStrength, Tx};

use crate::window::Window;

/// Settings → Accessibility → Vibration, as `vibration` keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Vibration {
    Off,
    /// What a finger can't see happen under it: a held menu, a reaction, a
    /// pulled message.
    #[default]
    Basic,
    /// Sending, switching pages and a call's buttons too.
    More,
}

impl Vibration {
    pub const KEY: &str = "vibration";
    pub const ALL: [(Self, &str); 3] = [
        (Self::Off, "off"),
        (Self::Basic, "basic"),
        (Self::More, "more"),
    ];
}

impl Window {
    /// How much this screen vibrates; a desktop's never does.
    pub fn vibration(&self) -> Vibration {
        if !self.touch() {
            return Vibration::Off;
        }
        let kept = self.prefs.get::<String>(Vibration::KEY);
        Vibration::ALL
            .iter()
            .find(|(_, name)| kept.as_deref() == Some(name))
            .map_or(Vibration::default(), |(vibration, _)| *vibration)
    }

    /// A long press that opens a menu, and a reaction, are felt, as in
    /// Discord's phone app.
    pub fn felt(&self, tx: &mut Tx) {
        self.felt_as(Haptic::Impact(ImpactStrength::Light), tx);
    }

    pub fn felt_as(&self, haptic: Haptic, tx: &mut Tx) {
        if self.vibration() >= Vibration::Basic {
            tx.haptic(haptic);
        }
    }

    /// Another page glided in under a finger.
    pub(super) fn felt_page(&self, tx: &mut Tx) {
        if self.vibration() == Vibration::More {
            tx.haptic(Haptic::Selection);
        }
    }

    /// An action that's felt, wherever it was pressed: kept for the next
    /// frame, as not every button has one at hand.
    pub(crate) fn feel_action(&mut self, action: &Action) {
        let haptic = match action {
            Action::Send => Haptic::Impact(ImpactStrength::Light),
            Action::Voice(Command::Join(_) | Command::Leave) => {
                Haptic::Impact(ImpactStrength::Medium)
            }
            Action::Voice(Command::Mute(_) | Command::Deafen(_)) => Haptic::Selection,
            _ => return,
        };
        if self.vibration() == Vibration::More {
            self.mobile.feels = Some(haptic);
        }
    }

    /// Each frame: what an action left to be felt.
    pub fn felt_sync(&mut self, tx: &mut Tx) {
        if let Some(haptic) = self.mobile.feels.take() {
            tx.haptic(haptic);
        }
    }
}
