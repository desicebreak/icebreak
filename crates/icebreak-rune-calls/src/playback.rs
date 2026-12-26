//! Inline audio and video attachment playback cards in the timeline.
//! Decoded video frames arrive from `icebreak_model::frames::Frames` via
//! `Window::sync_video`; controls dispatch `Action::PlayVideo` and
//! `Action::Video(VideoCommand::*)`.

use icebreak_app_state::Action;
use icebreak_model::chat::{Attachment, Video, VideoCommand, file_size};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, IntersectionSpec, SurfaceFit, col, el, row, text};

use crate::call_video::WindowCallVideo;

mod controls;
mod fullscreen;
pub use fullscreen::fullscreen_overlay;

use icebreak_rune_kit::widgets::{Kind, media_box, play_mark};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    pictures,
    ui::call_video::StreamPicture,
    window::Window,
};

const MAX_VIDEO_W: f32 = 400.0;
const MAX_VIDEO_H: f32 = 300.0;
const AUDIO_W: f32 = 420.0;
/// What's beside a message's pictures on a phone: the avatar and the edges.
const PHONE_MARGINS: f32 = 88.0;
/// The words over a video, whatever the theme.
const ON_BLACK: u32 = 0xf2f3f5;

pub trait WindowPlayback {
    /// Exits video fullscreen on Escape if active.
    fn escape_video_fullscreen(&mut self) -> bool;
    /// Pulls any newly decoded frame from the active video into `self.playback`.
    /// Returns true when a new frame arrived so Rune redraws.
    fn sync_video(&mut self) -> bool;
}

impl WindowPlayback for Window {
    fn escape_video_fullscreen(&mut self) -> bool {
        if self.playback.fullscreen {
            self.playback.fullscreen = false;
            return true;
        }
        false
    }

    fn sync_video(&mut self) -> bool {
        let Some(video) = self.client.state().video.as_ref() else {
            self.playback.fullscreen = false;
            let had = self.playback.frame.take().is_some();
            return had;
        };
        let item = video.item.clone();
        let index = video.index;
        let same_clip = self
            .playback
            .frame
            .as_ref()
            .is_some_and(|(it, idx, _, _)| *it == item && *idx == index);
        if !same_clip {
            self.playback.frame = None;
            if video.audio {
                self.playback.fullscreen = false;
            }
        }
        let Some(frames) = video.frames.as_ref() else {
            return false;
        };
        let pixels = frames.take_timed(crate::call_video::copy_stream_frame);
        // Pictures a GPU left in its memory go on a surface kept for them: a
        // phone's, and on Linux, where the CPU decodes some of a video, those
        // of the two that shows later.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            #[cfg(target_os = "linux")]
            let picture = frames.take_gpu_timed();
            #[cfg(target_os = "android")]
            let picture = frames.take_gpu().map(|picture| (picture, None));
            if let Some((picture, time)) = picture
                && pixels
                    .as_ref()
                    .is_none_or(|(_, of_pixels)| time.is_none_or(|time| time >= *of_pixels))
            {
                if let Some((_, _, StreamPicture::Gpu(stream), at)) = &mut self.playback.frame {
                    *at = time;
                    return crate::gpu_pictures::show(picture, stream);
                }
                let mut stream = icebreak_rune_kit::ui::call_video::GpuStream::default();
                let shown = crate::gpu_pictures::show(picture, &mut stream);
                self.playback.frame = Some((item, index, StreamPicture::Gpu(stream), time));
                return shown;
            }
        }
        let Some((pixels, time_ms)) = pixels else {
            return false;
        };
        let picture = StreamPicture::Pixels(pixels);
        self.playback.frame = Some((item, index, picture, Some(time_ms)));
        true
    }
}

/// Says the active video's picture is in this view, and follows whether it's
/// scrolled out of sight, so a phone stops decoding it then.
fn watched(w: &Window, surface: El) -> El {
    w.playback.drawn.set(true);
    surface.on_intersection(IntersectionSpec::new(), |w: &mut Window, entry, _| {
        w.playback.visible.set(entry.is_intersecting);
        w.apply_video_visibility();
    })
}

/// Inline video attachment: its poster under a play mark when idle, else its
/// picture with the controls over it.
pub fn video_card(w: &Window, item: &str, index: usize, file: &Attachment) -> El {
    let look = &w.look;
    let active = w
        .client
        .state()
        .video
        .as_ref()
        .filter(|v| v.item == item && v.index == index);

    if let Some(video) = active {
        return active_video(w, look, item, index, file, video);
    }

    let (width, height) = fit_dimensions(
        file.dimensions.or_else(|| {
            file.preview
                .as_ref()
                .map(|p| (p.width.max(1), p.height.max(1)))
        }),
        MAX_VIDEO_W,
        MAX_VIDEO_H,
    );
    let poster = file
        .preview
        .as_ref()
        .and_then(|p| pictures::image_fit(p, SurfaceFit::Fit))
        .map(|img| media_box(w, img, width, height).radius(8.0))
        .unwrap_or_else(|| {
            media_box(w, el(), width, height)
                .radius(8.0)
                .fill(rgb(0x111214))
                .center()
                .child(
                    text(file.name.clone())
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .truncate(),
                )
        });

    let play_item = item.to_owned();
    let req_w = width.round().max(1.0) as u32;
    let req_h = height.round().max(1.0) as u32;
    media_box(w, el(), width, height)
        .key(format!("video/{item}/{index}"))
        .child(poster)
        .child(
            row()
                .key(format!("video/play/{item}/{index}"))
                .role("button")
                .label(tr("Play"))
                .focusable(true)
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .center()
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::PlayVideo {
                        item: play_item.clone(),
                        index,
                        width: req_w,
                        height: req_h,
                    });
                })
                .child(play_mark()),
        )
}

fn active_video(
    w: &Window,
    look: &Look,
    item: &str,
    index: usize,
    file: &Attachment,
    video: &Video,
) -> El {
    let (width, height) = fit_dimensions(
        video
            .size
            .or(file.dimensions)
            .or_else(|| file.preview.as_ref().map(|p| (p.width, p.height))),
        MAX_VIDEO_W,
        MAX_VIDEO_H,
    );
    let frame_pixels = w
        .playback
        .frame
        .as_ref()
        .filter(|(it, idx, _, _)| it == item && *idx == index);
    let surface = if let Some((_, _, picture, _)) = frame_pixels {
        media_box(w, picture.fill(el(), SurfaceFit::Fit), width, height).radius(8.0)
    } else if let Some(poster) = file
        .preview
        .as_ref()
        .and_then(|p| pictures::image_fit(p, SurfaceFit::Fit))
    {
        media_box(w, poster, width, height).radius(8.0)
    } else {
        media_box(w, el(), width, height)
            .radius(8.0)
            .fill(rgb(0x111214))
            .center()
            .child(
                text(if video.loading {
                    tr("Loading...")
                } else {
                    &file.name
                })
                .font(type_::SMALL)
                .color(look.secondary),
            )
    };
    let pos_ms = frame_pixels
        .and_then(|(_, _, _, time)| *time)
        .or(video.played_ms)
        .unwrap_or(0);
    // Over the picture's foot, while the pointer is on it or it's paused.
    let shade = rgb(0x000000).alpha(0.65);
    let resting = if w.fingers() || !video.playing {
        1.0
    } else {
        0.0
    };
    let ink = rgb(ON_BLACK);
    let (save_item, save_name) = (item.to_owned(), file.name.clone());
    let corner = row()
        .padding(3.0)
        .radius(8.0)
        .fill(shade)
        .child(icons::ghost_button(
            look,
            format!("media/save/{item}/{index}"),
            &icons::DOWNLOAD,
            tr("Save"),
            (28.0, 16.0),
            ink,
            Some(move |w: &mut Window| {
                w.save_attachment(save_item.clone(), index, save_name.clone());
            }),
        ))
        .child(icons::ghost_button(
            look,
            format!("media/stop/{item}/{index}"),
            &icons::X,
            tr("Close"),
            (28.0, 16.0),
            ink,
            Some(|w: &mut Window| w.dispatch(Action::Video(VideoCommand::Stop))),
        ))
        .group_opacity(resting, 1.0);
    // A phone's column is narrower than the picture may be.
    let room = if w.compact() {
        width.min(w.mobile.layout().width - PHONE_MARGINS)
    } else {
        width
    };
    let bar = controls::bar(w, video, pos_ms, room, ink, true)
        .fill(shade)
        .group_opacity(resting, 1.0);
    let picture = media_box(w, el(), width, height)
        .key(format!("video/active/{item}/{index}"))
        .clip_rounded(8.0)
        .hover_group()
        .child(
            watched(w, surface.key(format!("video/picture/{item}/{index}")))
                .on_press(controls::toggle),
        )
        .child(corner.pin(None, Some(8.0), Some(8.0), None))
        .child(bar.pin(Some(0.0), None, Some(0.0), Some(0.0)));
    let mut card = col().max_w(MAX_VIDEO_W).gap(4.0).child(picture);
    if w.fingers() {
        card = card.w_full();
    }
    if let Some(err) = &video.error {
        card = card.child(icebreak_rune_kit::form::error(look, err));
    }
    card
}

/// Inline audio attachment card with play/pause, seek track, duration, mute,
/// volume and save buttons.
pub fn audio_card(w: &Window, item: &str, index: usize, file: &Attachment) -> El {
    let look = &w.look;
    let active = w
        .client
        .state()
        .video
        .as_ref()
        .filter(|v| v.item == item && v.index == index);

    let mut meta = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(file.name.clone())
            .font(type_::ROW)
            .color(look.text)
            .truncate(),
    );
    if let Some(size) = file.size {
        meta = meta.child(
            text(file_size(size))
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }

    let play_item = item.to_owned();
    let playing = active.is_some_and(|v| v.playing);
    let is_active = active.is_some();
    let save_item = item.to_owned();
    let save_name = file.name.clone();

    let top = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(
            icons::icon_button(
                look,
                format!("audio/toggle/{item}/{index}"),
                if playing { &icons::PAUSE } else { &icons::PLAY },
                if playing { tr("Pause") } else { tr("Play") },
                Kind::Primary,
                move |w| {
                    if is_active {
                        let cmd = if playing {
                            VideoCommand::Pause
                        } else {
                            VideoCommand::Play
                        };
                        w.dispatch(Action::Video(cmd));
                    } else {
                        w.dispatch(Action::PlayVideo {
                            item: play_item.clone(),
                            index,
                            width: 1,
                            height: 1,
                        });
                    }
                },
            )
            .label(if playing { tr("Pause") } else { tr("Play") }),
        )
        .child(meta)
        .child(icons::ghost_button(
            look,
            format!("attachment/save/{item}/{index}"),
            &icons::DOWNLOAD,
            tr("Save"),
            (30.0, 18.0),
            look.secondary,
            Some(move |w: &mut Window| {
                w.save_attachment(save_item.clone(), index, save_name.clone());
            }),
        ));

    let mut card = col()
        .key(format!("audio/{item}/{index}"))
        .w_full()
        .max_w(AUDIO_W)
        .px(12.0)
        .py(10.0)
        .gap(6.0)
        .radius(8.0)
        .fill(look.raised)
        .child(top);

    if let Some(video) = active {
        let pos_ms = video.played_ms.unwrap_or(0);
        let room = AUDIO_W.min(w.mobile.layout().width);
        card = card.child(controls::bar(w, video, pos_ms, room, look.secondary, false).px(0.0));
        if let Some(err) = &video.error {
            card = card.child(icebreak_rune_kit::form::error(look, err));
        }
    }
    card
}

fn fit_dimensions(dims: Option<(u32, u32)>, max_w: f32, max_h: f32) -> (f32, f32) {
    let Some((w, h)) = dims else {
        return (320.0, 180.0);
    };
    let w = w.max(1) as f32;
    let h = h.max(1) as f32;
    let scale = (max_w / w).min(max_h / h).min(1.0);
    ((w * scale).max(160.0), (h * scale).max(90.0))
}
