//! The frames of a call's video: cameras, the screen share preview and
//! watched streams, which `view/call` draws. Frames arrive from `icebreak_model::picture::Feed` (cameras) and
//! `icebreak_model::frames::Frames` (screen shares).

use icebreak_model::voice::Command;
use std::any::Any;

use icebreak_app_state::Action;
use icebreak_model::picture::{self, Feed, FrameBuffer};
use rune::Pixels;

#[cfg(target_os = "linux")]
use icebreak_rune_kit::ui::call_video::GpuStream;
use icebreak_rune_kit::{ui::call_video::StreamPicture, window::Window};

struct Frame {
    size: (u32, u32),
    pixels: Vec<u8>,
}

impl FrameBuffer for Frame {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }
}

/// Installs the RGBA frame buffer factory so `Feed::take` can hand decoded
/// camera frames straight to Rune.
pub fn install_frames() {
    picture::set_frame_buffers(|width, height| {
        Box::new(Frame {
            size: (width, height),
            pixels: vec![0; width as usize * height as usize * 4],
        })
    });
}

pub fn take_feed_frame(feed: &Feed) -> Option<Pixels> {
    feed.take(|buffer| {
        let frame = (buffer as &dyn Any).downcast_ref::<Frame>()?;
        Some(Pixels::from_rgba(
            frame.size.0,
            frame.size.1,
            frame.pixels.clone(),
        ))
    })
    .flatten()
}

pub trait WindowCallVideo {
    /// Handles queued device-listing and camera-preview effects from the core
    /// and pulls any newly arrived camera/stream frames. Returns true when a
    /// new frame arrived.
    fn sync_call_video(&mut self) -> bool;
}

impl WindowCallVideo for Window {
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
        let mut changed = false;
        if let Some(feed) = self.call_video.preview_feed.as_ref()
            && let Some(pixels) = take_feed_frame(feed)
        {
            self.call_video.preview_frame = Some(pixels);
            changed = true;
        }

        let voice = &self.client.state().voice;
        if !voice.active() {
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

        let active_video_ids: Vec<String> = voice
            .participants
            .iter()
            .filter(|p| p.video.is_some())
            .map(|p| p.id.clone())
            .collect();
        self.call_video
            .participant_frames
            .retain(|id, _| active_video_ids.contains(id));
        for person in &voice.participants {
            if let Some(feed) = &person.video {
                feed.show_at(Some((480, 270)));
                if let Some(pixels) = take_feed_frame(feed) {
                    self.call_video
                        .participant_frames
                        .insert(person.id.clone(), pixels);
                    changed = true;
                }
            }
        }

        if let Some(sharing) = &voice.sharing {
            sharing.frames.want(640, 360);
            if let Some(pixels) = sharing
                .frames
                .take(|w, h, rgba| Pixels::from_rgba(w, h, rgba.to_vec()))
            {
                self.call_video.share_frame = Some(pixels);
                changed = true;
            }
        } else if self.call_video.share_frame.take().is_some() {
            changed = true;
        }

        let watching_ids: Vec<String> = voice.watching.iter().map(|s| s.user.clone()).collect();
        self.call_video
            .watching_frames
            .retain(|id, _| watching_ids.contains(id));
        for stream in &voice.watching {
            if let Some(frames) = &stream.frames {
                frames.want(640, 360);
                #[cfg(target_os = "linux")]
                if let Some(frame) = frames.take_gpu() {
                    let picture = self
                        .call_video
                        .watching_frames
                        .entry(stream.user.clone())
                        .or_insert_with(|| StreamPicture::Gpu(GpuStream::default()));
                    if !matches!(picture, StreamPicture::Gpu(_)) {
                        *picture = StreamPicture::Gpu(GpuStream::default());
                    }
                    if let StreamPicture::Gpu(gpu) = picture {
                        changed |= crate::gpu_pictures::show(frame, gpu);
                    }
                }
                if let Some(pixels) =
                    frames.take(|w, h, rgba| Pixels::from_rgba(w, h, rgba.to_vec()))
                {
                    self.call_video
                        .watching_frames
                        .insert(stream.user.clone(), StreamPicture::Pixels(pixels));
                    changed = true;
                }
            }
        }
        changed
    }
}

/// Records what the window draws with, for the stream workers: with the
/// GPU, its render node once Rune has made its device, or the CPU, which
/// shows no video. See docs/client/video.md.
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
    #[cfg(target_os = "linux")]
    {
        *noted = crate::gpu_pictures::note_display();
    }
    #[cfg(not(target_os = "linux"))]
    {
        *noted = true;
    }
}
