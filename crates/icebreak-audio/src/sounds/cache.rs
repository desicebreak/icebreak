//! Cached room impulse response and synthesized built-in sound waveforms.

use std::sync::{Arc, LazyLock, OnceLock};

use realfft::{RealFftPlanner, num_complex::Complex};

use super::{RATE, Sound, SoundSet, TAU, low_pass, render};

type StereoSpectrum = [Vec<Complex<f32>>; 2];

static ROOM: LazyLock<[Vec<f32>; 2]> = LazyLock::new(build_room);
static ROOM_SPECTRA: OnceLock<(usize, Arc<StereoSpectrum>)> = OnceLock::new();
static RENDERED: [[OnceLock<Arc<[f32]>>; Sound::ALL.len()]; SoundSet::ALL.len()] =
    [const { [const { OnceLock::new() }; Sound::ALL.len()] }; SoundSet::ALL.len()];

fn set_index(set: SoundSet) -> usize {
    match set {
        SoundSet::NewKalimba => 0,
        SoundSet::Felt => 1,
        SoundSet::Marimba => 2,
        SoundSet::Rhodes => 3,
        SoundSet::Glow => 4,
        SoundSet::Flute => 5,
    }
}

fn sound_index(sound: Sound) -> usize {
    match sound {
        Sound::Join => 0,
        Sound::Leave => 1,
        Sound::Mute => 2,
        Sound::Unmute => 3,
        Sound::Deafen => 4,
        Sound::Undeafen => 5,
        Sound::Message => 6,
        Sound::Mention => 7,
        Sound::ViewerJoin => 8,
        Sound::ViewerLeave => 9,
        Sound::StreamStart => 10,
        Sound::StreamStop => 11,
        Sound::PttActivate => 12,
        Sound::PttDeactivate => 13,
    }
}

/// A small, dark room for each ear: 10 ms of quiet, then low-passed noise
/// fading by 60 dB in 0.3 s, at unit energy. The same every time.
fn build_room() -> [Vec<f32>; 2] {
    let mut seed: u32 = 7;
    let mut uniform = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed as f32 / 4_294_967_296.0
    };
    let silent = (0.010 * RATE as f32) as usize;
    let length = (0.4 * RATE as f32) as usize;
    std::array::from_fn(|_| {
        let mut response = vec![0.0f32; silent + length];
        for (index, sample) in response[silent..].iter_mut().enumerate() {
            let time = index as f32 / RATE as f32;
            let noise = (-2.0 * (1.0 - uniform()).ln()).sqrt() * (TAU * uniform()).cos();
            *sample = noise * (-6.9 * time / 0.3).exp();
        }
        low_pass(&mut response[silent..], 2000.0);
        let energy = response.iter().map(|sample| sample * sample).sum::<f32>();
        let norm = energy.sqrt();
        response.iter_mut().for_each(|sample| *sample /= norm);
        response
    })
}

pub(super) fn room() -> &'static [Vec<f32>; 2] {
    &ROOM
}

pub(super) fn room_spectra(length: usize) -> Arc<[Vec<Complex<f32>>; 2]> {
    if let Some((cached, spectra)) = ROOM_SPECTRA.get()
        && *cached == length
    {
        return Arc::clone(spectra);
    }
    let mut planner = RealFftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(length);
    let room = room();
    let computed = Arc::new(std::array::from_fn(|ear| {
        let mut input = room[ear].clone();
        input.resize(length, 0.0);
        let mut output = forward.make_output_vec();
        forward
            .process(&mut input, &mut output)
            .expect("buffers sized by the plan");
        output
    }));
    let _ = ROOM_SPECTRA.set((length, Arc::clone(&computed)));
    computed
}

pub(super) fn rendered(set: SoundSet, sound: Sound) -> Arc<[f32]> {
    RENDERED[set_index(set)][sound_index(sound)]
        .get_or_init(|| Arc::from(render(set, sound)))
        .clone()
}
