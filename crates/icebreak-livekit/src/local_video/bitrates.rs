//! Sharing what the link carries among the published video's layers.
//!
//! The publisher's estimate (str0m's congestion control, which also paces
//! what goes out to it) is shared as libwebrtc's simulcast allocator, and so
//! LiveKit's clients, share it: after room for sound and the least of each
//! track's smallest layer wanted by anyone, each track's wanted layers,
//! smallest first, are filled to their target, three quarters of their
//! ceiling, and a larger layer sends only once those below it have theirs
//! and its own least fits, the largest sending taking what's left up to its
//! target; anything more then tops them up to their ceilings, smallest
//! first. One that doesn't fit is paused, with every larger one, as soon as the estimate drops:
//! a layer the link no longer carries would only fill the queues ahead of
//! it, which keeps the server forwarding it to viewers after it's gone. A
//! paused layer starts again only with a fifth more than its least to
//! spare, so it doesn't come and go with each change of the estimate.
//! Screen shares go before cameras.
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

/// The wanted layers, in the order they're filled: each track's, smallest
/// first, the tracks in order.
fn order<'a>(tracks: &'a [Want<'a>]) -> impl Iterator<Item = (usize, usize)> + 'a {
    tracks.iter().enumerate().flat_map(|(at, track)| {
        (0..track.layers.len())
            .rev()
            .filter(|&layer| track.wanted[layer])
            .map(move |layer| (at, layer))
    })
}

/// What a layer has before a larger one starts: three quarters of its
/// ceiling, about libwebrtc's target for each simulcast layer of a camera.
fn target(layer: &VideoLayer) -> u64 {
    u64::from(layer.max_bitrate) / 4 * 3
}

/// What starting a paused layer takes: a fifth more than its least.
fn start(layer: &VideoLayer) -> u64 {
    least(layer) + least(layer) / 5
}

/// The least of each track's smallest wanted layer, which always sends,
/// from the track `from` on.
fn floors(tracks: &[Want<'_>], from: usize) -> u64 {
    order(tracks)
        .filter(|&(at, _)| at >= from)
        .fold((None, 0), |(seen, sum), (at, layer)| {
            if seen == Some(at) {
                (seen, sum)
            } else {
                (Some(at), sum + least(&tracks[at].layers[layer]))
            }
        })
        .1
}

/// Shares `budget` bits per second among the tracks, in order: each
/// layer's bitrate, `None` to pause it.
fn share(budget: u64, tracks: &[Want<'_>]) -> Vec<Vec<Option<u32>>> {
    let mut rates: Vec<Vec<Option<u32>>> = tracks
        .iter()
        .map(|track| vec![None; track.layers.len()])
        .collect();
    // Every track's smallest wanted layer is held its least.
    let mut left = budget.saturating_sub(floors(tracks, 0));
    // The track whose smallest layer came last, and one whose larger
    // layers are paused.
    let (mut started, mut stopped) = (None, None);
    for (at, layer) in order(tracks) {
        let track = &tracks[at];
        let this = &track.layers[layer];
        let (least, target) = (least(this), target(this));
        let rate = if started != Some(at) {
            started = Some(at);
            let more = left.min(target - least);
            left -= more;
            least + more
        } else {
            let need = if track.sending[layer].is_some() {
                least
            } else {
                start(this)
            };
            if stopped == Some(at) || left < need {
                stopped = Some(at);
                continue;
            }
            let rate = left.min(target);
            left -= rate;
            rate
        };
        rates[at][layer] = Some(u32::try_from(rate).unwrap_or(u32::MAX));
    }
    // What's left tops the sending layers up to their ceilings.
    for (at, layer) in order(tracks) {
        if let Some(rate) = &mut rates[at][layer] {
            let more = left.min(u64::from(tracks[at].layers[layer].max_bitrate - *rate));
            left -= more;
            *rate += u32::try_from(more).unwrap_or(0);
        }
    }
    rates
}

/// What the publisher sends at least, padding its media up to it, and what
/// it would send: what starts the first paused layer wanted, with every
/// layer before it at its target, and every wanted layer at its ceiling,
/// each with room for sound.
fn targets(tracks: &[Want<'_>], rates: &[Vec<Option<u32>>]) -> (u64, u64) {
    let ceiling = |(at, layer): (usize, usize)| u64::from(tracks[at].layers[layer].max_bitrate);
    let desired = SOUND + order(tracks).map(ceiling).sum::<u64>();
    let target = |(at, layer): (usize, usize)| target(&tracks[at].layers[layer]);
    let minimum = order(tracks)
        .position(|(at, layer)| rates[at][layer].is_none())
        .map_or(0, |next| {
            let (at, layer) = order(tracks).nth(next).expect("a paused layer");
            let before: u64 = order(tracks).take(next).map(target).sum();
            SOUND + before + start(&tracks[at].layers[layer]) + floors(tracks, at + 1)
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
        for layer in track.send_at(rates, estimate) {
            let mid = lock(&track.binding).mid;
            let rid = super::rid(track.options.layers.len(), layer);
            let _ = shared
                .publisher
                .commands()
                .try_send(Command::DropResends { mid, rid });
        }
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
    /// layers send, lowers a rate, or raises one by an eighth or more:
    /// smaller rises aren't worth an encoder's while, but what the link no
    /// longer carries only fills the queues ahead of it. A layer that starts again starts with a
    /// keyframe; when one pauses, so does the largest still sending, which
    /// the server moves its viewers to. Returns the layers it paused.
    fn send_at(&self, rates: Vec<Option<u32>>, estimate: u64) -> Vec<usize> {
        let mut sending = lock(&self.sending);
        let changed = sending.iter().zip(&rates).any(|(was, is)| match (was, is) {
            (Some(was), Some(is)) => is < was || is - was >= was / 8,
            (was, is) => was.is_some() != is.is_some(),
        });
        if !changed {
            return Vec::new();
        }
        let started = |layer: usize| sending[layer].is_none() && rates[layer].is_some();
        let paused: Vec<usize> = (0..rates.len())
            .filter(|&layer| sending[layer].is_some() && rates[layer].is_none())
            .collect();
        let largest = rates.iter().position(Option::is_some);
        for layer in 0..rates.len() {
            if started(layer) || (!paused.is_empty() && Some(layer) == largest) {
                let _ = self.requests.send(VideoRequest::Keyframe { layer });
            }
        }
        debug!(estimate, ?rates, "layer bitrates");
        sending.clone_from(&rates);
        let _ = self.requests.send(VideoRequest::Bitrates(rates));
        paused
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
    fn smaller_layers_take_their_target_before_a_larger_one_sends() {
        // 120k and 337.5k leave 478.5k, enough for the largest's least,
        // 425k: what a new call's first estimate, 1 Mbit/s, leaves video.
        let rates = camera(936_000, ALL, SENDING);
        assert_eq!(rates, [Some(478_500), Some(337_500), Some(120_000)]);
        // More goes to the largest, up to its target, before the smaller
        // ones are topped up to their ceilings.
        let rates = camera(1_500_000, ALL, SENDING);
        assert_eq!(rates, [Some(1_042_500), Some(337_500), Some(120_000)]);
        let rates = camera(2_000_000, ALL, SENDING);
        assert_eq!(rates, [Some(1_390_000), Some(450_000), Some(160_000)]);
    }

    #[test]
    fn a_falling_estimate_pauses_the_largest_layer_at_once() {
        // What a 700 kbit/s link leaves for video: the largest layer, still
        // sending, stops, rather than keep its least and starve the others.
        let rates = camera(600_000, ALL, SENDING);
        assert_eq!(rates, [None, Some(440_000), Some(160_000)]);
    }

    #[test]
    fn too_little_pauses_the_largest_layers() {
        let rates = camera(436_000, ALL, SENDING);
        assert_eq!(rates, [None, Some(316_000), Some(120_000)]);
        // The smallest wanted layer sends whatever is left.
        assert_eq!(camera(0, ALL, SENDING), [None, None, Some(40_000)]);
        assert_eq!(
            camera(0, [true, true, false], SENDING),
            [None, Some(112_500), None]
        );
    }

    #[test]
    fn a_paused_layer_waits_for_a_fifth_more() {
        // 120k + 337.5k + 425k: the largest's least fits, but not a fifth
        // more.
        let budget = 882_500;
        assert!(camera(budget, ALL, SENDING)[0].is_some());
        assert_eq!(camera(budget, ALL, [None, Some(1), Some(1)])[0], None);
        assert!(camera(967_500, ALL, [None, Some(1), Some(1)])[0].is_some());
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
        // Sound, the two smaller layers' targets, and a fifth more than the
        // largest's least.
        let paused = [vec![None, Some(1), Some(1)]];
        assert_eq!(
            targets(&all, &paused),
            (64_000 + 457_500 + 510_000, desired)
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
        // The camera's smallest layer keeps its least (40k), and the share
        // takes the rest before the camera's larger layers get any.
        assert_eq!(rates[0], [Some(1_160_000)]);
        assert_eq!(rates[1], [None, None, Some(40_000)]);
        // What starts the camera's middle layer: the share's target and the
        // smallest's, and a fifth more than the middle layer's least.
        assert_eq!(
            targets(&tracks, &rates).0,
            64_000 + 2_250_000 + 120_000 + 135_000
        );
    }
}
