//! Sharing what the link carries among the published video's layers.
//!
//! The publisher's estimate (str0m's congestion control, which also paces
//! what goes out to it) is shared as libwebrtc's simulcast allocator, and so
//! LiveKit's clients, share it: after room for sound, each track's layers
//! wanted by anyone, smallest first, take their least while the estimate
//! lasts, and what's left tops them up to their ceilings, smallest first.
//! A layer the estimate can't start is paused, with every larger one; the
//! smallest wanted layer of a track always sends. A paused layer starts
//! again only with a fifth more than its least to spare, so it doesn't come
//! and go with each change of the estimate. Screen shares go before
//! cameras.
//!
//! The estimate only grows with what's sent, so while a layer is paused the
//! publisher pads its media up to what would start it again, as str0m
//! advises an SFU to: the padding stays within the estimate, and the layer
//! starts once the estimate has grown enough.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};

use tracing::debug;

use super::{VideoInner, VideoLayer, VideoRequest};
use crate::peer::Command;
use crate::room::{Shared, lock};
use crate::track::TrackSource;

/// Room kept for sound, in bits per second: a stereo microphone, or one
/// with a screen share's sound.
const SOUND: u64 = 64_000;

/// A layer's least, in bits per second: a quarter of its ceiling, about
/// what libwebrtc starts each simulcast layer of a camera at.
fn least(layer: &VideoLayer) -> u64 {
    u64::from(layer.max_bitrate) / 4
}

/// What one track asks of the estimate.
struct Want<'a> {
    /// Largest first.
    layers: &'a [VideoLayer],
    wanted: &'a [bool],
    /// What each layer sends now, `None` while paused.
    sending: &'a [Option<u32>],
}

/// Shares `budget` bits per second among the tracks, in order: each
/// layer's bitrate, `None` to pause it.
fn share(budget: u64, tracks: &[Want<'_>]) -> Vec<Vec<Option<u32>>> {
    let mut left = budget;
    let mut on: Vec<Vec<bool>> = Vec::with_capacity(tracks.len());
    for track in tracks {
        let mut layers = vec![false; track.layers.len()];
        let mut first = true;
        for layer in (0..track.layers.len()).rev() {
            if !track.wanted[layer] {
                continue;
            }
            let least = least(&track.layers[layer]);
            let need = if track.sending[layer].is_some() {
                least
            } else {
                least + least / 5
            };
            if !first && left < need {
                break;
            }
            first = false;
            layers[layer] = true;
            left = left.saturating_sub(least);
        }
        on.push(layers);
    }
    tracks
        .iter()
        .zip(on)
        .map(|(track, on)| {
            let mut rates = vec![None; track.layers.len()];
            for layer in (0..track.layers.len()).rev().filter(|&layer| on[layer]) {
                let ceiling = u64::from(track.layers[layer].max_bitrate);
                let least = least(&track.layers[layer]);
                let more = left.min(ceiling - least);
                left -= more;
                rates[layer] = Some(u32::try_from(least + more).unwrap_or(u32::MAX));
            }
            rates
        })
        .collect()
}

/// What the publisher sends at least, padding its media up to it, and what
/// it would send: what starts the next paused layer wanted, and every
/// wanted layer at its ceiling, each with room for sound.
fn targets(tracks: &[Want<'_>], rates: &[Vec<Option<u32>>]) -> (u64, u64) {
    let wanted = || {
        tracks.iter().zip(rates).flat_map(|(track, rates)| {
            (0..track.layers.len())
                .rev()
                .filter(|&layer| track.wanted[layer])
                .map(move |layer| (&track.layers[layer], rates[layer]))
        })
    };
    let desired = SOUND
        + wanted()
            .map(|(layer, _)| u64::from(layer.max_bitrate))
            .sum::<u64>();
    let minimum = wanted()
        .find(|(_, rate)| rate.is_none())
        .map_or(0, |(next, _)| {
            let sending: u64 = wanted()
                .filter(|(_, rate)| rate.is_some())
                .map(|(layer, _)| least(layer))
                .sum();
            SOUND + sending + least(next) + least(next) / 5
        });
    (minimum, desired)
}

/// Shares the session's estimate among its published, unmuted video
/// tracks again, and has the estimate look for what they'd all send.
pub(crate) fn reallocate(shared: &Shared) {
    let mut tracks: Vec<Arc<VideoInner>> = lock(&shared.videos.tracks)
        .values()
        .filter_map(Weak::upgrade)
        .filter(|track| !track.muted.load(Ordering::Acquire))
        .collect();
    tracks.sort_by_key(|track| track.options.source != TrackSource::ScreenShare);
    let wanted: Vec<Vec<bool>> = tracks
        .iter()
        .map(|track| lock(&track.wanted).clone())
        .collect();
    let sending: Vec<Vec<Option<u32>>> = tracks
        .iter()
        .map(|track| lock(&track.sending).clone())
        .collect();
    let wants: Vec<Want<'_>> = tracks
        .iter()
        .zip(&wanted)
        .zip(&sending)
        .map(|((track, wanted), sending)| Want {
            layers: &track.options.layers,
            wanted,
            sending,
        })
        .collect();
    let estimate = shared.videos.estimate.load(Ordering::Acquire);
    let rates = share(estimate.saturating_sub(SOUND), &wants);
    let (minimum, desired) = targets(&wants, &rates);
    for (track, rates) in tracks.iter().zip(rates) {
        track.send_at(rates, estimate);
    }
    let before = std::mem::replace(&mut *lock(&shared.videos.targets), (minimum, desired));
    if before != (minimum, desired) {
        debug!(minimum, desired, "send targets");
        let _ = shared
            .publisher
            .commands()
            .try_send(Command::SetBitrate { minimum, desired });
    }
}

/// The publisher's estimate changed.
pub(crate) fn estimated(shared: &Shared, bitrate: u64) {
    let before = shared.videos.estimate.swap(bitrate, Ordering::AcqRel);
    if before != bitrate {
        debug!(bitrate, "send estimate");
        reallocate(shared);
    }
}

impl VideoInner {
    /// Has the encoder send each layer at `rates`, when that changes which
    /// layers send or a rate by an eighth or more: smaller changes aren't
    /// worth an encoder's while. A layer that starts again starts with a
    /// keyframe.
    fn send_at(&self, rates: Vec<Option<u32>>, estimate: u64) {
        let mut sending = lock(&self.sending);
        let changed = sending.iter().zip(&rates).any(|(was, is)| match (was, is) {
            (Some(was), Some(is)) => was.abs_diff(*is) >= was / 8,
            (was, is) => was.is_some() != is.is_some(),
        });
        if !changed {
            return;
        }
        for (layer, (was, is)) in sending.iter().zip(&rates).enumerate() {
            if was.is_none() && is.is_some() {
                let _ = self.requests.send(VideoRequest::Keyframe { layer });
            }
        }
        debug!(estimate, ?rates, "layer bitrates");
        sending.clone_from(&rates);
        let _ = self.requests.send(VideoRequest::Bitrates(rates));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 720p camera's layers, as the program makes them.
    const CAMERA: [VideoLayer; 3] = [
        layer(1280, 720, 1_700_000),
        layer(640, 360, 450_000),
        layer(320, 180, 160_000),
    ];

    const fn layer(width: u32, height: u32, max_bitrate: u32) -> VideoLayer {
        VideoLayer {
            width,
            height,
            max_bitrate,
        }
    }

    fn camera(budget: u64, wanted: [bool; 3], sending: [Option<u32>; 3]) -> Vec<Option<u32>> {
        let want = Want {
            layers: &CAMERA,
            wanted: &wanted,
            sending: &sending,
        };
        share(budget, &[want]).remove(0)
    }

    const ALL: [bool; 3] = [true; 3];
    const SENDING: [Option<u32>; 3] = [Some(1); 3];

    #[test]
    fn enough_sends_every_layer_at_its_ceiling() {
        let rates = camera(5_000_000, ALL, SENDING);
        assert_eq!(rates, [Some(1_700_000), Some(450_000), Some(160_000)]);
    }

    #[test]
    fn smaller_layers_are_filled_first() {
        // Each takes its least, 40k, 112.5k and 425k; the rest tops up the
        // smallest, then the middle one.
        let rates = camera(936_000, ALL, SENDING);
        assert_eq!(rates, [Some(425_000), Some(351_000), Some(160_000)]);
    }

    #[test]
    fn too_little_pauses_the_largest_layers() {
        let rates = camera(436_000, ALL, SENDING);
        assert_eq!(rates, [None, Some(276_000), Some(160_000)]);
        // The smallest wanted layer sends whatever is left.
        assert_eq!(camera(0, ALL, SENDING), [None, None, Some(40_000)]);
        assert_eq!(
            camera(0, [true, true, false], SENDING),
            [None, Some(112_500), None]
        );
    }

    #[test]
    fn a_paused_layer_waits_for_a_fifth_more() {
        // 40k + 112.5k + 450k: the largest's least fits, but not a fifth more.
        let budget = 602_500;
        assert!(camera(budget, ALL, SENDING)[0].is_some());
        assert_eq!(camera(budget, ALL, [None, Some(1), Some(1)])[0], None);
        assert!(camera(700_000, ALL, [None, Some(1), Some(1)])[0].is_some());
    }

    #[test]
    fn layers_nobody_wants_take_nothing() {
        let rates = camera(5_000_000, [false, true, false], SENDING);
        assert_eq!(rates, [None, Some(450_000), None]);
    }

    #[test]
    fn a_paused_layer_pads_for_what_would_start_it() {
        let want = |wanted| Want {
            layers: &CAMERA,
            wanted,
            sending: &SENDING,
        };
        let all = [want(&ALL)];
        let desired = 64_000 + 1_700_000 + 450_000 + 160_000;
        let sending = [vec![Some(1), Some(1), Some(1)]];
        assert_eq!(targets(&all, &sending), (0, desired));
        // Sound, the two smaller layers' least, and a fifth more than the
        // largest's.
        let paused = [vec![None, Some(1), Some(1)]];
        assert_eq!(
            targets(&all, &paused),
            (64_000 + 152_500 + 510_000, desired)
        );
        let small = [want(&[false, false, true])];
        assert_eq!(targets(&small, &paused), (0, 64_000 + 160_000));
    }

    #[test]
    fn earlier_tracks_go_first() {
        let share_layers = [layer(1920, 1080, 3_000_000)];
        let tracks = [
            Want {
                layers: &share_layers,
                wanted: &[true],
                sending: &[Some(1)],
            },
            Want {
                layers: &CAMERA,
                wanted: &ALL,
                sending: &SENDING,
            },
        ];
        let rates = share(1_200_000, &tracks);
        // The share takes its least (750k), the camera its two smaller
        // layers' (152.5k) but not its largest's, and the rest goes to the
        // share first.
        assert_eq!(rates[0], [Some(1_047_500)]);
        assert_eq!(rates[1], [None, Some(112_500), Some(40_000)]);
    }
}
