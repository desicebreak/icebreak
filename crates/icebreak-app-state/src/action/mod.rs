//! `Action`: what the window asks of the application, and `Effect`, what it asks of the world.
//! Six groups of actions are enums of their own, each the group core's dispatch
//! sends to one place: [`OverlayAction`], [`PickerAction`], [`PlaceAction`],
//! [`ReportAction`], [`SettingsAction`] and [`SpeechAction`].

mod effect;
mod overlay;
mod picker;
mod place;
mod report;
mod saved;
mod settings;
mod speech;
mod staged;
mod variants;

pub use effect::*;
pub use overlay::OverlayAction;
pub use picker::PickerAction;
pub use place::PlaceAction;
pub use report::ReportAction;
pub use saved::SavedAction;
pub use settings::SettingsAction;
pub use speech::SpeechAction;
pub use staged::{StagedEdit, StagedIn};
pub use variants::{Action, Ahead};

macro_rules! from_group {
    ($($group:ident($action:ty)),* $(,)?) => {
        $(impl From<$action> for Action {
            fn from(action: $action) -> Self {
                Self::$group(action)
            }
        })*
    };
}

from_group!(
    Overlay(OverlayAction),
    Picker(PickerAction),
    Place(PlaceAction),
    Report(ReportAction),
    Settings(SettingsAction),
    Speech(SpeechAction),
);
