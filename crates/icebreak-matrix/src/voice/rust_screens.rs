//! Watching others' screen shares on the pure-Rust engine, as Go Live's
//! streams are watched in Discord's calls: a share is offered as a stream
//! tile, and received only while it's watched. Every member's share and its
//! sound are turned off (`enabled: false`) as they join, which the
//! transport turns into unsubscribing; watching turns them on. A watched
//! share decodes on a thread of its own into a [`Frames`] like a stream
//! worker's: on Linux on the GPU the window draws on, as Discord's streams
//! do (`GpuWatch`), handing each picture to Rune as a DMA-BUF. VP8 can
//! fall back to software on Linux. Other platforms use the CPU decoder.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{collections::HashSet, thread::JoinHandle};

use anyhow::{Context, Result};
#[cfg(target_os = "linux")]
use icebreak_discord_voice_net::rtp::Codec;
use icebreak_livekit::EncodedFrame;
use icebreak_media::stream_worker::{WATCH_HEIGHT, WATCH_WIDTH};
use icebreak_model::{
    frames::{Frames, Writer},
    voice::{Participant, Watching},
};
use matrix_rtc_livekit::Call;
use matrix_rtc_media::{MediaConstraints, MediaStreamKind};
use tokio::sync::{Notify, broadcast::Receiver};

use crate::rust_webrtc::Remote;

pub(super) struct Screens {
    remote: Remote,
    /// The shares watched, by member id, in the order they were.
    watched: Vec<(String, Screen)>,
    /// The members whose shares are turned off.
    declined: HashSet<String>,
    /// Told when a watched share shows its first picture.
    pub(super) shown: Arc<Notify>,
}

struct Screen {
    identity: String,
    frames: Arc<Frames>,
    /// The track decoding into the frames, once received.
    sid: Option<String>,
    showing: Arc<AtomicBool>,
    /// No decoder here takes the share's video: on Linux video decodes only
    /// on the GPU, and the window says so.
    undecodable: Arc<AtomicBool>,
    /// Ends with the track's frames: when it's unsubscribed, or the call
    /// ends.
    _decoding: Option<JoinHandle<()>>,
}

impl Screens {
    pub(super) fn new(remote: Remote) -> Self {
        Self {
            remote,
            watched: Vec::new(),
            declined: HashSet::new(),
            shown: Arc::default(),
        }
    }

    /// Follows the roster: turns off the shares of members as they come,
    /// and stops watching a share that ended or a member who left.
    pub(super) fn follow(&mut self, call: &Call, people: &[matrix_rtc_media::Participant]) {
        let listed = |member: &str| people.iter().any(|person| person.member_id == member);
        self.declined.retain(|member| listed(member));
        let remote = &self.remote;
        let ended: Vec<String> = self
            .watched
            .iter()
            .filter(|(member, screen)| {
                !listed(member)
                    || !remote.is_published(&screen.identity, MediaStreamKind::ScreenShare)
            })
            .map(|(member, _)| member.clone())
            .collect();
        for member in ended {
            self.stop(call, &member);
        }
        for person in people.iter().filter(|person| !person.is_local) {
            let member = &person.member_id;
            if !self.is_watched(member) && self.declined.insert(member.clone()) {
                set_watched(call, member, false);
            }
        }
    }

    pub(super) fn is_watched(&self, member: &str) -> bool {
        self.watched.iter().any(|(watched, _)| watched == member)
    }

    /// Starts watching `member`'s share, which `identity` publishes.
    pub(super) fn watch(&mut self, call: &Call, member: &str, identity: &str) -> Result<()> {
        if self.is_watched(member) {
            return Ok(());
        }
        let frames = Arc::new(Frames::create(WATCH_WIDTH, WATCH_HEIGHT)?);
        self.watched.push((
            member.to_owned(),
            Screen {
                identity: identity.to_owned(),
                frames,
                sid: None,
                showing: Arc::default(),
                undecodable: Arc::default(),
                _decoding: None,
            },
        ));
        self.declined.remove(member);
        set_watched(call, member, true);
        self.refresh();
        Ok(())
    }

    /// Stops watching `member`'s share: it's unsubscribed, and its decoder
    /// ends with its frames.
    pub(super) fn stop(&mut self, call: &Call, member: &str) {
        let before = self.watched.len();
        self.watched.retain(|(watched, _)| watched != member);
        if self.watched.len() != before {
            self.declined.insert(member.to_owned());
            set_watched(call, member, false);
        }
    }

    /// Follows the transport: decodes each watched share it receives.
    pub(super) fn refresh(&mut self) {
        for (_, screen) in &mut self.watched {
            let Some(track) = self
                .remote
                .get(&screen.identity, MediaStreamKind::ScreenShare)
            else {
                screen.sid = None;
                continue;
            };
            if screen.sid.as_deref() == Some(track.sid()) {
                continue;
            }
            screen.sid = Some(track.sid().to_owned());
            let writer = match screen
                .frames
                .path()
                .context("the video frames file has no name")
                .and_then(|path| Writer::open(&path))
            {
                Ok(writer) => writer,
                Err(error) => {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "could not show a screen share"
                    );
                    continue;
                }
            };
            screen.frames.unlink();
            screen.undecodable.store(false, Ordering::Relaxed);
            let (showing, shown) = (Arc::clone(&screen.showing), Arc::clone(&self.shown));
            #[cfg(target_os = "linux")]
            let (frames, undecodable) =
                (Arc::clone(&screen.frames), Arc::clone(&screen.undecodable));
            screen._decoding = std::thread::Builder::new()
                .name("matrix-screen".into())
                .spawn(move || {
                    #[cfg(target_os = "linux")]
                    super::rust_gpu_video::show(
                        &track,
                        &frames,
                        (&showing, &undecodable),
                        &shown,
                        (
                            |codec| codec == Codec::Vp8,
                            |track, frames, first| {
                                show(track, Some((frames, first)), writer, &showing, &shown);
                            },
                        ),
                    );
                    #[cfg(not(target_os = "linux"))]
                    show(&track, None, writer, &showing, &shown);
                })
                .ok();
        }
    }

    /// The shares watched, for the voice state.
    pub(super) fn watching(&self, participants: &[Participant]) -> Vec<Watching> {
        self.watched
            .iter()
            .map(|(member, screen)| Watching {
                user: member.clone(),
                name: participants
                    .iter()
                    .find(|person| &person.id == member)
                    .map_or_else(|| member.clone(), |person| person.user.clone()),
                opening: !screen.showing.load(Ordering::Relaxed)
                    && !screen.undecodable.load(Ordering::Relaxed),
                undecodable: screen.undecodable.load(Ordering::Relaxed),
                frames: Some(Arc::clone(&screen.frames)),
                viewers: Vec::new(),
            })
            .collect()
    }
}

/// Turns `member`'s share and its sound on or off.
fn set_watched(call: &Call, member: &str, watched: bool) {
    for kind in [
        MediaStreamKind::ScreenShare,
        MediaStreamKind::ScreenShareAudio,
    ] {
        call.set_constraints(
            member,
            kind,
            MediaConstraints {
                enabled: watched,
                ..MediaConstraints::default()
            },
        );
    }
}

/// Decodes a share on the CPU, off Linux, or on it for VP8 where no GPU
/// decodes that, into `writer` until its frames end (`from`: the frames
/// the track gave, after a first, if one was taken already), each
/// picture scaled to fit the size the window draws it at. Once the window
/// stops taking them, pictures are decoded but not made.
fn show(
    track: &icebreak_livekit::RemoteVideoTrack,
    from: Option<(Receiver<EncodedFrame>, EncodedFrame)>,
    mut writer: Writer,
    showing: &AtomicBool,
    shown: &Notify,
) {
    let threads = std::thread::available_parallelism().map_or(1, |cores| cores.get().min(4));
    let mut scratch = Vec::new();
    let (frames, first) = match from {
        Some((frames, first)) => (frames, Some(first)),
        None => (track.frames(), None),
    };
    super::rust_video::decode_from(track, frames, first, threads as u32, |picture| {
        let first = !showing.load(Ordering::Relaxed);
        if !first && writer.unseen() {
            return;
        }
        let picture = picture.i420();
        let most = writer
            .wanted()
            .map_or((WATCH_WIDTH, WATCH_HEIGHT), |(width, height)| {
                (width.min(WATCH_WIDTH), height.min(WATCH_HEIGHT))
            });
        let (width, height) = icebreak_model::picture::fit(picture.width, picture.height, most);
        writer.write(width, height, |pixels| {
            picture.to_rgba(&mut scratch, pixels, width, height);
        });
        icebreak_model::picture::frame_made();
        if first {
            tracing::info!(width, height, "showing a screen share");
            showing.store(true, Ordering::Relaxed);
            shown.notify_one();
        }
    });
}
