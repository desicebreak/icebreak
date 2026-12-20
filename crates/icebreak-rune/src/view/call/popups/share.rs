//! Go Live's menu: what to share and how, listed on a thread of its own and
//! pictured by a worker that stops with the menu. Its settings are one row
//! each (Audio, Resolution, Frame rate), their choices beside the menu.
//! The menu itself is `share_view.rs`.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    time::Duration,
};

use icebreak_core::{
    application::Action,
    i18n::{self, tr},
    stream_worker::{Shareable, Source},
    voice::{Command, PlaybackApp, Resolution, StreamAudio, StreamQuality},
};
use rune::{Pixels, Tx, WakeKey};

use crate::window::Window;

pub use super::share_view::{menu, side_list};

pub const WIDTH: f32 = 496.0;
pub const NARROW: f32 = 240.0;

/// A preview in the share menu, in pixels.
const GLANCE: (u32, u32) = (240, 135);

const POLL: WakeKey = WakeKey::new(0x7368_6172_6570);

/// A setting of the stream whose row opens its choices beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Audio,
    Resolution,
    FrameRate,
}

pub const RESOLUTIONS: [(Resolution, &str); 5] = [
    (Resolution::P480, "480p"),
    (Resolution::P720, "720p"),
    (Resolution::P1080, "1080p"),
    (Resolution::P1440, "1440p"),
    (Resolution::Source, i18n::later("Source")),
];

/// A source's picture, once taken, and the size of the source.
pub struct SourcePreview {
    pub pixels: Pixels,
    pub width: u32,
    pub height: u32,
}

/// What's listed to share, as it comes from the thread that lists it.
#[derive(Default)]
struct Listing {
    sources: Vec<Shareable>,
    playback: Vec<Arc<PlaybackApp>>,
}

/// The share menu's sources and choices; while it lists them, only the
/// receiver of that listing.
pub struct Share {
    listing: Option<Receiver<Listing>>,
    pictures: Option<Receiver<(Source, SourcePreview)>>,
    pub screens: Vec<(String, Option<SourcePreview>)>,
    pub windows: Vec<(String, Option<SourcePreview>)>,
    pub cameras: Vec<String>,
    /// Every source in the menu's order (screens, windows, the system's
    /// dialog, cameras).
    pub sources: Vec<Source>,
    /// The system's dialog picks a screen or window.
    pub dialog: bool,
    pub pick: Option<usize>,
    pub quality: StreamQuality,
    /// It switches what's shared, at the stream's quality.
    pub switching: bool,
    preview_stop: Arc<AtomicBool>,
    pub audio: StreamAudio,
    pub audio_options: Vec<(StreamAudio, String)>,
    /// The setting whose choices show beside its row.
    pub side: Option<Setting>,
}

impl Drop for Share {
    fn drop(&mut self) {
        self.preview_stop.store(true, Ordering::Relaxed);
    }
}

impl Share {
    /// The menu, while it lists what can be shared on a thread of its own.
    pub fn open(w: &Window) -> Self {
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let sources = icebreak_core::stream_worker::shareable();
            let playback = icebreak_core::stream_audio::playback_apps()
                .into_iter()
                .map(Arc::new)
                .collect();
            sender.send(Listing { sources, playback }).ok();
        });
        let voice = &w.client.state().voice;
        Self {
            listing: Some(receiver),
            pictures: None,
            screens: vec![],
            windows: vec![],
            cameras: vec![],
            sources: vec![],
            dialog: false,
            pick: None,
            quality: voice.quality,
            switching: voice.sharing.is_some(),
            preview_stop: Arc::new(AtomicBool::new(false)),
            audio: voice.stream_audio.clone(),
            audio_options: vec![],
            side: None,
        }
    }

    pub fn listed(&self) -> bool {
        self.listing.is_none()
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        let preview = self.screens.get(self.pick?)?.1.as_ref()?;
        Some((preview.width, preview.height))
    }

    pub fn supports(&self, resolution: Resolution) -> bool {
        resolution == Resolution::Source
            || self
                .dimensions()
                .is_none_or(|(_, native)| resolution.bounds().1 <= native)
    }

    pub fn resolution(&self) -> Resolution {
        if self.supports(self.quality.resolution) {
            self.quality.resolution
        } else {
            Resolution::Source
        }
    }

    pub fn resolution_label(&self, resolution: Resolution) -> String {
        if resolution == Resolution::Source
            && let Some((width, height)) = self.dimensions()
        {
            let (max_width, max_height) = resolution.bounds();
            let cap = if width > max_width || height > max_height {
                tr(" (up to 4K)")
            } else {
                ""
            };
            return format!("{} · {width} × {height}{cap}", tr("Source"));
        }
        RESOLUTIONS
            .iter()
            .find(|(preset, _)| *preset == resolution)
            .map_or("", |(_, label)| tr(label))
            .to_owned()
    }

    fn go_live(&self) -> Command {
        Command::GoLive {
            quality: self.quality,
            effective_resolution: self.resolution(),
        }
    }

    /// The settings with a row, in the rows' order: a stream that's live
    /// keeps its quality, so only its audio changes.
    pub fn settings(&self) -> &'static [Setting] {
        if self.switching {
            &[Setting::Audio]
        } else {
            &[Setting::Audio, Setting::Resolution, Setting::FrameRate]
        }
    }

    /// What `setting` is set to, as its row names it.
    pub fn value(&self, setting: Setting) -> String {
        match setting {
            Setting::Audio => self
                .audio_options
                .iter()
                .find(|(audio, _)| *audio == self.audio)
                .map_or_else(String::new, |(_, title)| title.clone()),
            Setting::Resolution => self.resolution_label(self.resolution()),
            Setting::FrameRate => i18n::fill(tr("{} fps"), &[&self.quality.fps]),
        }
    }
}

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
    let dialog = icebreak_core::stream_worker::portal_picks();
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
        use icebreak_core::stream_worker::{Report, Worker};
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
    HighQuality,
    Go,
}

pub fn event(w: &mut Window, event: Event) {
    let gpu = w.prefs.voice.gpu_encoding.unwrap_or(true);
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
        }
        Event::HighQuality => {
            let quality = if gpu {
                &mut share.quality.gpu_high_quality
            } else {
                &mut share.quality.high_quality
            };
            *quality = !*quality;
            share.side = None;
        }
        Event::Go => {
            let Some(share) = w.areas.calls.share.take() else {
                return;
            };
            let picked = share.pick.and_then(|at| share.sources.get(at)).cloned();
            let command = if share.switching {
                picked.map(|source| {
                    icebreak_core::stream_worker::pick(source);
                    Command::SwitchLive
                })
            } else {
                icebreak_core::stream_worker::pick(picked.unwrap_or(Source::Screen));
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
