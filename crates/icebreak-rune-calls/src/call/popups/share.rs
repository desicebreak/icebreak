//! Go Live's menu: what to share and how, listed on a thread of its own and
//! pictured by a worker that stops with the menu. Its settings are one row
//! each (Audio, Resolution, Frame rate, Bitrate), their choices beside the
//! menu.
//! The menu itself is `share_view.rs`; once something is shared, the same
//! button opens `stream.rs`'s.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    time::Duration,
};

use icebreak_app_state::Action;
use icebreak_media::stream_worker::{Shareable, Source};
use icebreak_model::voice::{Ceiling, Command, PlaybackApp, Resolution, StreamAudio};
use icebreak_text::i18n::tr;
use rune::{Pixels, Tx, WakeKey};

use icebreak_rune_kit::{ui::frame_rate, window::Window};

pub use super::share_view::{menu, side_list, width};
pub use icebreak_rune_kit::ui::call::Listing;
pub use icebreak_rune_kit::ui::call::RESOLUTIONS;
pub use icebreak_rune_kit::ui::call::Setting;
pub use icebreak_rune_kit::ui::call::Share;
pub use icebreak_rune_kit::ui::call::SourcePreview;

/// A preview in the share menu, in pixels.
const GLANCE: (u32, u32) = (240, 135);

const POLL: WakeKey = WakeKey::new(0x7368_6172_6570);

/// Each frame: the listing once it's in, and the pictures as they come.
/// True when the menu shows something new.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let Some(share) = &mut w.areas.calls.share else {
        return false;
    };
    let mut changed = false;
    if let Some(receiver) = &share.listing
        && let Ok(listing) = receiver.try_recv()
    {
        share.listing = None;
        fill(w, listing);
        changed = true;
    }
    let Some(share) = &mut w.areas.calls.share else {
        return changed;
    };
    if let Some(receiver) = &share.pictures {
        while let Ok((source, preview)) = receiver.try_recv() {
            if let Some(at) = share.sources.iter().position(|listed| *listed == source) {
                let row = match source {
                    Source::Display(_) => share.screens.get_mut(at),
                    Source::Window(_) => share.windows.get_mut(at - share.screens.len()),
                    _ => None,
                };
                if let Some((_, picture)) = row {
                    *picture = Some(preview);
                    changed = true;
                }
            }
        }
    }
    changed |= share.pending.settle(&mut share.side, tx);
    // A rate being typed is the stream's as it's typed.
    if share.side == Some(Setting::FrameRate)
        && let Some(fps) = frame_rate::typed(w)
        && let Some(share) = &mut w.areas.calls.share
        && share.quality.fps != fps
    {
        share.quality.fps = fps;
        changed = true;
    }
    let Some(share) = &mut w.areas.calls.share else {
        return changed;
    };
    if share.listing.is_some() || share.pictures.is_some() {
        tx.wake_after_key(POLL, Duration::from_millis(50));
    }
    changed
}

/// The menu with what was listed. Audio can be one application's, picked
/// by its window, on Windows.
fn fill(w: &mut Window, listing: Listing) {
    let applications = cfg!(windows);
    let (mut screens, mut windows, mut cameras) = (vec![], vec![], vec![]);
    for listed in &listing.sources {
        match listed.source {
            Source::Display(_) => screens.push(listed),
            Source::Camera(_) => cameras.push(listed),
            Source::Window(_) => windows.push(listed),
            _ => {}
        }
    }
    let ids = |listed: &[&Shareable]| -> Vec<u64> {
        listed
            .iter()
            .filter_map(|listed| match listed.source {
                Source::Display(id) | Source::Window(id) => Some(id),
                _ => None,
            })
            .collect()
    };
    let (screen_ids, window_ids) = (ids(&screens), ids(&windows));
    // Where the system's dialog picks a screen or window, the menu's first
    // choice asks it, before the cameras.
    let dialog = icebreak_media::stream_worker::portal_picks();
    let sources = screens
        .iter()
        .chain(&windows)
        .map(|listed| listed.source.clone())
        .chain(dialog.then_some(Source::Screen))
        .chain(cameras.iter().map(|listed| listed.source.clone()))
        .collect();
    let voice = &w.client.state().voice;
    let switching = voice.sharing.is_some();
    // Keep audio choices reachable when the portal is the only video source.
    let dialog_alone = switching
        && dialog
        && screens.is_empty()
        && windows.is_empty()
        && cameras.is_empty()
        && listing.playback.is_empty()
        && !matches!(voice.stream_audio, StreamAudio::Playback(_));
    let mut audio = voice.stream_audio.clone();
    let mut audio_options = vec![
        (StreamAudio::Off, tr("No audio").to_owned()),
        (StreamAudio::All, tr("All applications").to_owned()),
    ];
    for (index, app) in listing.playback.iter().enumerate() {
        // The sound server can give two different programs the same name.
        let same = |other: &Arc<PlaybackApp>| other.name == app.name;
        let duplicate = index > 0 && same(&listing.playback[index - 1])
            || listing.playback.get(index + 1).is_some_and(same);
        let title = match &app.program {
            Some(program) if duplicate => format!("{} ({program})", app.name),
            _ => app.name.clone(),
        };
        audio_options.push((StreamAudio::Playback(app.clone()), title));
    }
    if applications {
        audio_options.extend(windows.iter().filter_map(|listed| match listed.source {
            Source::Window(id) => Some((StreamAudio::Window(id), listed.title.clone())),
            _ => None,
        }));
    }
    // The application chosen earlier is found again by a window it has
    // now, unless one of its windows is the choice already. Not while
    // live: a stream's audio changes only when asked.
    let chosen = matches!(audio, StreamAudio::Window(_))
        && audio_options.iter().any(|(option, _)| *option == audio);
    let found = voice
        .stream_app
        .as_ref()
        .filter(|_| applications && !switching && !chosen)
        .and_then(|program| {
            windows.iter().find_map(|listed| match listed.source {
                Source::Window(id) if listed.program.as_ref() == Some(program) => {
                    Some(StreamAudio::Window(id))
                }
                _ => None,
            })
        });
    if let Some(found) = &found {
        audio = found.clone();
    }
    if !audio_options.iter().any(|(option, _)| *option == audio) {
        audio_options.push((audio.clone(), tr("Unavailable application").to_owned()));
    }
    let Some(share) = &mut w.areas.calls.share else {
        return;
    };
    share.screens = screens
        .iter()
        .map(|listed| (listed.title.clone(), None))
        .collect();
    share.windows = windows
        .iter()
        .map(|listed| (listed.title.clone(), None))
        .collect();
    share.cameras = cameras.iter().map(|listed| listed.title.clone()).collect();
    share.sources = sources;
    share.dialog = dialog;
    share.pick = (!switching || dialog_alone).then_some(0);
    share.audio = audio;
    share.audio_options = audio_options;
    share.pictures = glance(screen_ids, window_ids, share.preview_stop.clone());
    if dialog_alone {
        event(w, Event::Go);
        return;
    }
    if let Some(found) = found {
        w.dispatch(Action::Voice(Command::StreamAudio(found)));
    }
}

/// Pictures of the screens and windows to share, from a worker, so
/// capturing them takes memory only until they're in.
fn glance(
    screens: Vec<u64>,
    windows: Vec<u64>,
    stop: Arc<AtomicBool>,
) -> Option<Receiver<(Source, SourcePreview)>> {
    if screens.is_empty() && windows.is_empty() {
        return None;
    }
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        use icebreak_media::stream_worker::{Report, Worker};
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let (_worker, mut reports) = match Worker::glance(screens, windows, GLANCE.0, GLANCE.1) {
            Ok(started) => started,
            Err(error) => {
                tracing::warn!("no pictures of the sources to share: {error:#}");
                return;
            }
        };
        while !stop.load(Ordering::Relaxed) {
            let report = match reports.try_recv() {
                Ok(report) => report,
                Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => break,
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                }
            };
            match report {
                Report::Screen {
                    id,
                    window,
                    source_width,
                    source_height,
                    width,
                    height,
                    rgba,
                } => {
                    let preview = SourcePreview {
                        pixels: Pixels::from_rgba(width, height, rgba),
                        width: source_width,
                        height: source_height,
                    };
                    let source = if window {
                        Source::Window(id)
                    } else {
                        Source::Display(id)
                    };
                    if sender.send((source, preview)).is_err() {
                        break;
                    }
                }
                Report::Ended { error } => {
                    if let Some(error) = error {
                        tracing::warn!("no pictures of the sources to share: {error}");
                    }
                    break;
                }
                _ => {}
            }
        }
    });
    Some(receiver)
}

/// What's done in the share menu.
pub enum Event {
    Pick(usize),
    /// A setting's choices open beside its row, or close.
    Side(Option<Setting>),
    Audio(StreamAudio),
    Resolution(Resolution),
    Fps(u32),
    Bitrate(Ceiling),
    HighQuality,
    Go,
}

pub fn event(w: &mut Window, event: Event) {
    let Some(share) = &mut w.areas.calls.share else {
        return;
    };
    match event {
        Event::Pick(pick) => {
            share.pick = Some(pick);
            share.side = None;
        }
        Event::Side(side) => {
            share.side = side.filter(|setting| share.settings().contains(setting));
        }
        // A choice made beside a row closes its list. The audio's is the
        // call's at once, live or not, and remembered.
        Event::Audio(audio) => {
            share.audio.clone_from(&audio);
            share.side = None;
            w.dispatch(Action::Voice(Command::StreamAudio(audio)));
        }
        Event::Resolution(resolution) => {
            if share.supports(resolution) {
                share.quality.resolution = resolution;
                share.side = None;
            }
        }
        Event::Fps(fps) => {
            share.quality.fps = fps;
            share.side = None;
            frame_rate::start(w, fps);
        }
        Event::Bitrate(ceiling) => {
            share.quality.ceiling = ceiling;
            share.side = None;
        }
        Event::HighQuality => {
            share.quality.high_quality = !share.quality.high_quality;
            share.side = None;
        }
        Event::Go => {
            let Some(share) = w.areas.calls.share.take() else {
                return;
            };
            let picked = share.pick.and_then(|at| share.sources.get(at)).cloned();
            let command = if share.switching {
                picked.map(|source| {
                    icebreak_media::stream_worker::pick(source);
                    Command::SwitchLive
                })
            } else {
                icebreak_media::stream_worker::pick(picked.unwrap_or(Source::Screen));
                Some(share.go_live())
            };
            super::close(w);
            if let Some(command) = command {
                w.dispatch(Action::Voice(command));
            }
        }
    }
}

/// Closes the open setting's choices, as Escape does before it closes the
/// menu. Whether any were open.
pub fn close_side(w: &mut Window) -> bool {
    w.areas
        .calls
        .share
        .as_mut()
        .is_some_and(|share| share.side.take().is_some())
}
