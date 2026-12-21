use std::time::{Duration, Instant};

use super::{Gate, Pace, Processing, Raw, boost};
use crate::noise::{BLOCK, Denoiser, PAIR};

/// The microphone chain as a call runs it, 20 ms at a time: two 10 ms
/// blocks read and boosted, their echo cancelled against what the speakers
/// played meanwhile, and processed as a pair ([`Processing`]); or taken raw
/// ([`Raw`]) while the voice settings turn processing off or the microphone
/// is stereo. Discord's calls and Matrix's on the pure-Rust engine each run
/// one on their microphone's thread.
pub struct Chain {
    /// The processing, which keeps its denoiser for the next microphone.
    pub processing: Processing,
    blocks: [[i16; BLOCK]; PAIR],
    pace: Pace,
    lightly: bool,
    raw: Raw,
    raw_pair: Vec<i16>,
    processed: bool,
}

impl Chain {
    /// A chain whose echo canceller hears speakers in `speaker_channels`,
    /// taking up `denoiser` if it's the suppressor chosen.
    pub fn new(speaker_channels: u16, denoiser: Option<Denoiser>) -> Self {
        Self {
            processing: Processing::new(speaker_channels, denoiser),
            blocks: [[0; BLOCK]; PAIR],
            pace: Pace::default(),
            lightly: false,
            raw: Raw::default(),
            raw_pair: Vec::new(),
            processed: true,
        }
    }

    /// Reads 20 ms of a microphone in `channels` through `read`, a block
    /// at a time, and returns what to send, interleaved in those channels in
    /// full scale: nothing while the gate is shut or the keys hold it back.
    /// What's sent when the gate opens starts with the blocks it kept from
    /// before ([`super::BEFORE_OPENING`]). Before each block is heard,
    /// `played` hands every frame the speakers played since to the closure
    /// it's given, interleaved in the speakers' channels; raw, nothing hears
    /// them.
    pub fn pair(
        &mut self,
        channels: u16,
        mut read: impl FnMut(&mut [i16]),
        mut played: impl FnMut(&mut dyn FnMut(&[i16])),
    ) -> Option<&[f32]> {
        let modules = crate::voice_modules::get();
        let gain = modules.boost();
        // Processing hears one channel; a stereo microphone goes raw.
        if !(modules.processed() && channels == 1) {
            self.processed = false;
            self.raw_pair
                .resize(PAIR * BLOCK * usize::from(channels), 0);
            for block in self.raw_pair.chunks_mut(BLOCK * usize::from(channels)) {
                read(block);
                boost(block, gain);
            }
            // What played isn't heard for echo, but mustn't pile up.
            played(&mut |_| {});
            return self.raw.take(&self.raw_pair, false);
        }
        if !self.processed {
            // Back from raw, the gate starts as when the microphone opens:
            // what it kept from before going raw, maybe minutes old, would
            // go out ahead of the next word.
            self.processing.gate = Gate::default();
            self.processed = true;
        }
        let mut times = [(Duration::ZERO, Instant::now()); PAIR];
        for (block, time) in self.blocks.iter_mut().zip(&mut times) {
            let reading = Instant::now();
            read(block);
            let done = Instant::now();
            boost(block, gain);
            let processing = &mut self.processing;
            played(&mut |frame| processing.played(frame));
            self.processing.hear(block);
            *time = (done - reading, done);
        }
        let sent = self.processing.pair(&mut self.blocks, self.lightly);
        let [(first_read, first), (second_read, second)] = times;
        self.pace.note(first_read, second - first - second_read);
        self.lightly = self.pace.note(second_read, second.elapsed());
        (!sent.is_empty()).then_some(sent.as_flattened())
    }
}
