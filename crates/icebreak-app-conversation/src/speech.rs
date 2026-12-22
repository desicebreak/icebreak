//! Reading a message aloud: what is read, one message at a time, and when it
//! stops.

use icebreak_app_state::Speaking;
use icebreak_app_state::prelude::*;
use icebreak_audio::speech::SpeechError;
use icebreak_model::chat::ChatMessage;
use icebreak_text::i18n::tr;

/// The words of `message` to read aloud: its text without markup, mentions
/// and emoji by name, spoilers left unsaid. None when it has none.
pub fn spoken_text(message: &ChatMessage) -> Option<String> {
    if message.deleted {
        return None;
    }
    let mut text = icebreak_model::chat::plain_text(&icebreak_text::spoiler::hide(&message.body));
    for emoji in &message.emoji {
        text = text.replace(&emoji.text, emoji.text.trim_matches(':'));
    }
    (!text.trim().is_empty()).then_some(text)
}

pub trait SpeechActions {
    fn speech_action(&mut self, action: SpeechAction) -> Vec<Effect>;
    /// Stops what's being read if it's `network`'s, whose account is going.
    fn stop_speaking_of(&mut self, network: Network) -> Vec<Effect>;
    /// The reading numbered `id` ended, or couldn't start, and why.
    fn speech_ended(&mut self, id: u64, result: Result<(), SpeechError>);
}

impl SpeechActions for Application {
    fn speech_action(&mut self, action: SpeechAction) -> Vec<Effect> {
        match action {
            SpeechAction::Speak(item) => {
                let Some(text) = self.state.message(&item).and_then(spoken_text) else {
                    return vec![];
                };
                let Some(network) = self.state.room_of(&item).map(|room| Network::of(room)) else {
                    return vec![];
                };
                self.state.last_ask += 1;
                let id = self.state.last_ask;
                self.state.speaking = Some(Speaking { id, item, network });
                vec![Effect::Speak { id, text }]
            }
            SpeechAction::Stop => match self.state.speaking.take() {
                Some(_) => vec![Effect::StopSpeaking],
                None => vec![],
            },
        }
    }

    fn stop_speaking_of(&mut self, network: Network) -> Vec<Effect> {
        if self
            .state
            .speaking
            .as_ref()
            .is_some_and(|speaking| speaking.network == network)
        {
            self.speech_action(SpeechAction::Stop)
        } else {
            vec![]
        }
    }

    fn speech_ended(&mut self, id: u64, result: Result<(), SpeechError>) {
        if self
            .state
            .speaking
            .as_ref()
            .is_some_and(|speaking| speaking.id == id)
        {
            self.state.speaking = None;
            if let Err(reason) = result {
                self.state.notice = Some(why(reason).into());
            }
        }
    }
}

/// What the person is told when a message couldn't be read.
fn why(error: SpeechError) -> &'static str {
    match error {
        SpeechError::Unavailable if cfg!(target_os = "linux") => {
            tr("Speak Message needs Speech Dispatcher, which isn't installed or couldn't start.")
        }
        SpeechError::Unavailable => tr("Speak Message isn't available on this computer."),
        SpeechError::Failed => tr("The system's speech service couldn't read the message."),
    }
}
