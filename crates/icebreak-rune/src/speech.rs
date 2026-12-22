//! Speak Message's voice: opened at the first message read, and told what to
//! read off the window's thread; its ends come back through the pump.

use icebreak_audio::speech::Speaker;
use icebreak_rune_kit::{client::SpeechOrder, pump::Inbound};

use crate::window::Window;

pub(crate) fn read_aloud(window: &mut Window, order: SpeechOrder) {
    match order {
        SpeechOrder::Speak { id, text } => {
            // None before the window runs, when nothing could be told.
            if window.around.speaker.is_none()
                && let Some(tell) = window.pump.sender()
            {
                window.around.speaker = Some(Speaker::new(move |id, result| {
                    tell(Inbound::Spoken(id, result));
                }));
            }
            if let Some(speaker) = &window.around.speaker {
                speaker.speak(id, text);
            }
        }
        SpeechOrder::Stop => {
            if let Some(speaker) = &window.around.speaker {
                speaker.stop();
            }
        }
    }
}
