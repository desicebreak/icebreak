//! The frames of a call's video: cameras, the screen share preview and
//! watched streams, which `view/call` draws. Frames arrive from `icebreak_model::picture::Feed` (cameras) and
//! `icebreak_model::frames::Frames` (screen shares).

use icebreak_model::voice::Command;
use std::{any::Any, cell::RefCell, collections::HashSet, sync::Arc};

use icebreak_app_state::Action;
use icebreak_model::frames::Frames;
use icebreak_model::picture::{self, Feed, FrameBuffer};
use rune::Pixels;

#[cfg(any(target_os = "linux", target_os = "android", windows))]
use icebreak_rune_kit::ui::call_video::GpuStream;
use icebreak_rune_kit::{
    ui::{call::Focus, call_video::StreamPicture},
    window::Window,
};

thread_local! {
    static STREAM_BUFFERS: RefCell<Vec<Arc<[u8]>>> = const { RefCell::new(Vec::new()) };
}

struct Frame {
    size: (u32, u32),
    pixels: Arc<[u8]>,
}

impl FrameBuffer for Frame {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        if Arc::strong_count(&self.pixels) > 1 || Arc::weak_count(&self.pixels) > 0 {
            let len = self.size.0 as usize * self.size.1 as usize * 4;
            self.pixels = vec![0; len].into();
        }
        Arc::get_mut(&mut self.pixels).expect("unique frame buffer")
    }
}

/// Installs the RGBA frame buffer factory so `Feed::take` can hand decoded
/// camera frames straight to Rune.
pub fn install_frames() {
    picture::set_frame_buffers(|width, height| {
        Box::new(Frame {
            size: (width, height),
            pixels: vec![0; width as usize * height as usize * 4].into(),
        })
    });
}

pub fn take_feed_frame(feed: &Feed) -> Option<Pixels> {
    feed.take(|buffer| {
        let frame = (buffer as &dyn Any).downcast_ref::<Frame>()?;
        Some(Pixels::from_shared(
            frame.size.0,
            frame.size.1,
            Arc::clone(&frame.pixels),
        ))
    })
    .flatten()
}

pub trait WindowCallVideo {
    /// Handles queued device-listing and camera-preview effects from the core
    /// and pulls any newly arrived camera/stream frames. Returns true when a
    /// new frame arrived.
    fn sync_call_video(&mut self) -> bool;

    /// Tells decoders which videos nothing shows: those the last view left
    /// out, or scrolled away, and on a phone all of them out of sight.
    fn apply_video_visibility(&self);
}

/// Whether a page covers the whole window, as Settings, a server's or a
/// channel's settings, or a video in full screen do: the call under it
/// stays drawn, but nobody sees it.
fn window_covered(w: &Window) -> bool {
    let state = w.client.state();
    w.settings.open
        || state.server_settings.is_some()
        || state.channel_settings.is_some()
        || w.playback.fullscreen
}

impl WindowCallVideo for Window {
    fn apply_video_visibility(&self) {
        let state = self.client.state();
        let covered = self.call_video.away || self.settings.open || state.viewer.is_some();
        let drawn = self.call_video.watched_drawn.borrow();
        for stream in &state.voice.watching {
            if let Some(frames) = &stream.frames {
                frames.set_hidden(covered || !drawn.contains(&stream.user));
            }
        }
        if let Some(frames) = state.video.as_ref().and_then(|video| video.frames.as_ref()) {
            let playback = &self.playback;
            // A desktop's window that lost focus is still in sight; one the
            // system stops drawing stops taking the pictures.
            let away = cfg!(target_os = "android") && self.call_video.away;
            let covered = away || self.settings.open || state.viewer.is_some();
            frames.set_hidden(covered || !(playback.fullscreen || playback.on_screen()));
        }
    }

    fn sync_call_video(&mut self) -> bool {
        if self.client.take_list_devices() {
            let runtime = self.client.runtime().clone();
            self.pump.list_devices(&runtime);
            // Also ask the active voice backend to refresh devices.
            self.client.dispatch(Action::Voice(Command::Devices));
        }
        if let Some(next) = self.client.take_preview_camera() {
            self.call_video.preview_feed = next.map(|(_, feed)| {
                feed.show_at(Some((480, 270)));
                feed
            });
            self.call_video.preview_frame = None;
        }

        note_display(&mut self.call_video.display_noted);
        let covered = window_covered(self);
        let mut changed = false;
        if let Some(feed) = self.call_video.preview_feed.as_ref()
            && let Some(pixels) = take_feed_frame(feed)
        {
            self.call_video.preview_frame = Some(pixels);
            changed = true;
        }

        let state = self.client.state();
        let voice = &state.voice;
        let video_active = state.video.is_some();
        if !voice.active() {
            if !video_active {
                STREAM_BUFFERS.with(|pool| pool.borrow_mut().clear());
            }
            if !self.call_video.participant_frames.is_empty()
                || self.call_video.share_frame.is_some()
                || !self.call_video.watching_frames.is_empty()
            {
                self.call_video.participant_frames.clear();
                self.call_video.share_frame = None;
                self.call_video.watching_frames.clear();
                changed = true;
            }
            return changed;
        }

        // Others' cameras are asked for, and decoded, only while someone
        // sees them: drawn and on screen with no page over them, or popped
        // out. A camera no longer drawn doesn't report leaving.
        let drawn = self.call_video.cameras_drawn.borrow();
        self.call_video
            .cameras_visible
            .retain(|id| drawn.contains(id));
        drop(drawn);
        let in_sight = self.around.shown && !covered;
        let popped = &self.areas.calls.popped;
        let focus = self.areas.calls.focus.as_ref();
        let visible = &self.call_video.cameras_visible;
        let filmed = &mut self.call_video.participant_frames;
        let before = filmed.len();
        if before > 0 {
            if voice.participants.len() <= 16 {
                filmed.retain(|id, _| {
                    voice
                        .participants
                        .iter()
                        .any(|person| person.video.is_some() && person.id == *id)
                });
            } else {
                let filmed_ids: HashSet<&str> = voice
                    .participants
                    .iter()
                    .filter(|person| person.video.is_some())
                    .map(|person| person.id.as_str())
                    .collect();
                filmed.retain(|id, _| filmed_ids.contains(id.as_str()));
            }
            changed |= filmed.len() != before;
        }
        for person in &voice.participants {
            if let Some(feed) = &person.video {
                let shown = person.local
                    || (in_sight && visible.contains(&person.id))
                    || popped
                        .iter()
                        .any(|tile| matches!(tile, Focus::Person(id) if *id == person.id));
                feed.show_at(shown.then_some((480, 270)));
                if let Some(frames) = feed.gpu_frames() {
                    changed |= take_remote(filmed, &person.id, &frames);
                }
                if let Some(pixels) = take_feed_frame(feed) {
                    let picture = StreamPicture::Pixels(pixels);
                    if let Some(current) = filmed.get_mut(&person.id) {
                        *current = picture;
                    } else {
                        filmed.insert(person.id.clone(), picture);
                    }
                    changed = true;
                }
            }
        }

        if let Some(sharing) = &voice.sharing {
            // The worker makes the preview only while it shows: drawn and on
            // screen in a window with the focus and no page over it, or
            // popped out, which shows whichever window has it.
            let popped = self.areas.calls.popped.contains(&Focus::OwnScreen);
            let seen = self.call_video.own_drawn.get() && self.call_video.own_visible;
            let shown = popped || (seen && self.around.focused && !covered);
            sharing.frames.set_preview_paused(!shown);
            let (width, height) = made_at(focus == Some(&Focus::OwnScreen));
            sharing.frames.want(width, height);
            let preview = &mut self.call_video.share_frame;
            if let Some(first) = take_stream(&sharing.frames, preview.as_mut(), &mut changed) {
                *preview = Some(first);
            }
        } else if self.call_video.share_frame.take().is_some() {
            changed = true;
        }

        let watching = &mut self.call_video.watching_frames;
        let before = watching.len();
        if before > 0 {
            if voice.watching.len() <= 16 {
                watching.retain(|id, _| voice.watching.iter().any(|stream| stream.user == *id));
            } else {
                let watching_ids: HashSet<&str> = voice
                    .watching
                    .iter()
                    .map(|stream| stream.user.as_str())
                    .collect();
                watching.retain(|id, _| watching_ids.contains(id.as_str()));
            }
            changed |= watching.len() != before;
        }
        for stream in &voice.watching {
            if let Some(frames) = &stream.frames {
                let large = matches!(focus, Some(Focus::Stream(id)) if *id == stream.user);
                let (width, height) = made_at(large);
                frames.want(width, height);
                changed |= take_remote(watching, &stream.user, frames);
            }
        }
        changed
    }
}

/// The size a stream's pictures are made at where the CPU makes them: more
/// for the one shown large. The GPU's are shown at their own.
fn made_at(large: bool) -> (u32, u32) {
    if large { (1920, 1080) } else { (640, 360) }
}

/// Copies a stream frame into a pooled `Arc<[u8]>` when one is exclusively owned,
/// avoiding per-frame large allocations (`malloc`/`mmap`) for RGBA streams.
pub(crate) fn copy_stream_frame(w: u32, h: u32, rgba: &[u8]) -> Pixels {
    let bytes = STREAM_BUFFERS.with(|pool| {
        let mut pool = pool.borrow_mut();
        if let Some(buf) = pool
            .iter_mut()
            .find(|b| b.len() == rgba.len() && Arc::strong_count(b) == 1 && Arc::weak_count(b) == 0)
        {
            Arc::get_mut(buf)
                .expect("unique stream buffer")
                .copy_from_slice(rgba);
            return Arc::clone(buf);
        }
        let buf: Arc<[u8]> = Arc::from(rgba);
        if pool.len() < 8 {
            pool.push(Arc::clone(&buf));
        } else if let Some(slot) = pool
            .iter_mut()
            .find(|b| Arc::strong_count(b) == 1 && Arc::weak_count(b) == 0)
        {
            *slot = Arc::clone(&buf);
        }
        buf
    });
    Pixels::from_shared(w, h, bytes)
}

/// Keep the key and imported GPU buffers across frames.
fn take_remote(
    pictures: &mut std::collections::HashMap<String, StreamPicture>,
    id: &str,
    frames: &Frames,
) -> bool {
    let mut changed = false;
    if let Some(first) = take_stream(frames, pictures.get_mut(id), &mut changed) {
        pictures.insert(id.to_owned(), first);
    }
    changed
}

/// Update the existing picture in place. Only the first frame needs a new slot.
pub(crate) fn take_stream(
    frames: &Frames,
    current: Option<&mut StreamPicture>,
    changed: &mut bool,
) -> Option<StreamPicture> {
    #[cfg(any(target_os = "linux", target_os = "android", windows))]
    let gpu = crate::gpu_pictures::take(frames);
    let next = if let Some(pixels) = frames.take(copy_stream_frame) {
        *changed = true;
        StreamPicture::Pixels(pixels)
    } else {
        #[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
        return None;
        #[cfg(any(target_os = "linux", target_os = "android", windows))]
        {
            let frame = gpu?;
            if let Some(StreamPicture::Gpu(stream)) = current {
                *changed |= crate::gpu_pictures::show(frame, stream);
                return None;
            }
            let mut stream = GpuStream::default();
            *changed |= crate::gpu_pictures::show(frame, &mut stream);
            StreamPicture::Gpu(stream)
        }
    };
    if let Some(slot) = current {
        *slot = next;
        None
    } else {
        Some(next)
    }
}

/// Records what the window draws with, for the stream workers: with the
/// GPU, its render node (Linux) or adapter (Windows) once Rune has made its
/// device, or the CPU, which shows no video but what the CPU decodes off
/// Linux. See docs/client/video.md.
pub fn note_renderer(gpu: bool) {
    if !gpu {
        icebreak_media_hw::display::set(icebreak_media_hw::display::Display::default());
    }
}

/// Tells the stream workers the GPU the window draws on, once there is one.
fn note_display(noted: &mut bool) {
    if *noted {
        return;
    }
    #[cfg(any(target_os = "linux", target_os = "android", windows))]
    {
        *noted = crate::gpu_pictures::note_display();
    }
    #[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
    {
        *noted = true;
    }
}
