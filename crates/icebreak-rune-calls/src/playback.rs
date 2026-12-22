//! Inline audio and video attachment playback cards in the timeline.
//! Decoded video frames arrive from `icebreak_model::frames::Frames` via
//! `Window::sync_video`; controls dispatch `Action::PlayVideo` and
//! `Action::Video(VideoCommand::*)`.

use icebreak_app_state::Action;
use icebreak_model::chat::{Attachment, Video, VideoCommand, file_size};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, Pixels, SurfaceFit, col, el, row, text};

use icebreak_rune_kit::widgets::{Kind, small_button};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    pictures,
    window::Window,
};

const MAX_VIDEO_W: f32 = 400.0;
const MAX_VIDEO_H: f32 = 300.0;
const TRACK_SEGMENTS: usize = 24;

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
        let Some((pixels, time_ms)) =
            frames.take_timed(|w, h, rgba| Pixels::from_rgba(w, h, rgba.to_vec()))
        else {
            return false;
        };
        self.playback.frame = Some((item, index, pixels, time_ms));
        true
    }
}

/// Inline video attachment: poster + play trigger when idle, live frame +
/// controls bar when active.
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
        .map(|img| img.size(width, height).radius(8.0))
        .unwrap_or_else(|| {
            el().size(width, height)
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
    let play_btn = icons::icon_button(
        look,
        format!("video/play/{item}/{index}"),
        &icons::PLAY,
        tr("Play"),
        Kind::Primary,
        move |w| {
            w.dispatch(Action::PlayVideo {
                item: play_item.clone(),
                index,
                width: req_w,
                height: req_h,
            });
        },
    )
    .label(tr("Play"));

    el().key(format!("video/{item}/{index}"))
        .size(width, height)
        .max_w_full()
        .child(poster)
        .child(
            el().absolute(0.0, 0.0)
                .size(width, height)
                .center()
                .child(play_btn),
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
    let surface = if let Some((_, _, pixels, _)) = frame_pixels {
        el().pixels_fit(pixels, SurfaceFit::Fit)
            .size(width, height)
            .radius(8.0)
    } else if let Some(poster) = file
        .preview
        .as_ref()
        .and_then(|p| pictures::image_fit(p, SurfaceFit::Fit))
    {
        poster.size(width, height).radius(8.0)
    } else {
        el().size(width, height)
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
        .map(|(_, _, _, t)| *t)
        .or(video.played_ms)
        .unwrap_or(0);
    let mut card = col()
        .key(format!("video/active/{item}/{index}"))
        .max_w(MAX_VIDEO_W)
        .gap(4.0)
        .child(surface)
        .child(controls_bar(look, item, index, file, video, pos_ms));
    if let Some(err) = &video.error {
        card = card.child(text(err.clone()).font(type_::SMALL).color(look.danger));
    }
    card
}

/// Inline audio attachment card with play/pause, seek track, duration, mute,
/// stop (when active), and save buttons.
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
        .child(small_button(
            look,
            format!("attachment/save/{item}/{index}"),
            tr("Save"),
            Kind::Plain,
            move |w| w.save_attachment(save_item.clone(), index, save_name.clone()),
        ));

    let mut card = col()
        .key(format!("audio/{item}/{index}"))
        .max_w(420.0)
        .px(12.0)
        .py(10.0)
        .gap(6.0)
        .radius(8.0)
        .fill(look.raised)
        .child(top);

    if let Some(video) = active {
        let pos_ms = video.played_ms.unwrap_or(0);
        card = card.child(controls_bar(look, item, index, file, video, pos_ms));
        if let Some(err) = &video.error {
            card = card.child(text(err.clone()).font(type_::SMALL).color(look.danger));
        }
    }
    card
}

fn controls_bar(
    look: &Look,
    item: &str,
    index: usize,
    file: &Attachment,
    video: &Video,
    pos_ms: u64,
) -> El {
    let playing = video.playing;
    let muted = video.muted;
    let duration_ms = video.duration_ms.unwrap_or(0);
    let progress = if duration_ms > 0 {
        (pos_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut track = row().grow(1.0).gap(2.0).items_center().h(16.0);
    for seg in 0..TRACK_SEGMENTS {
        let frac = (seg as f32 + 0.5) / TRACK_SEGMENTS as f32;
        let seek_ms = ((seg as f32 / TRACK_SEGMENTS as f32) * duration_ms as f32) as u64;
        track = track.child(
            el().key(format!("media/seek/{item}/{index}/{seg}"))
                .role("button")
                .label(tr("Seek"))
                .focusable(duration_ms > 0)
                .grow(1.0)
                .h(6.0)
                .radius(3.0)
                .fill(if frac <= progress {
                    look.accent
                } else {
                    look.faint
                })
                .on_press(move |w: &mut Window| {
                    if duration_ms > 0 {
                        w.dispatch(Action::Video(VideoCommand::Seek(seek_ms)));
                    }
                }),
        );
    }

    let time = if duration_ms > 0 {
        format!("{} / {}", format_ms(pos_ms), format_ms(duration_ms))
    } else {
        format_ms(pos_ms)
    };
    let save_item = item.to_owned();
    let save_name = file.name.clone();

    let mut bar = row()
        .key(format!("media/controls/{item}/{index}"))
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .items_center()
        .radius(6.0)
        .fill(look.rail)
        .child(
            icons::icon_button(
                look,
                format!("media/toggle/{item}/{index}"),
                if video.loading {
                    &icons::ELLIPSIS
                } else if playing {
                    &icons::PAUSE
                } else {
                    &icons::PLAY
                },
                if playing { tr("Pause") } else { tr("Play") },
                Kind::Plain,
                move |w| {
                    w.dispatch(Action::Video(if playing {
                        VideoCommand::Pause
                    } else {
                        VideoCommand::Play
                    }));
                },
            )
            .label(if playing { tr("Pause") } else { tr("Play") }),
        )
        .child(track)
        .child(text(time).font(type_::SMALL).color(look.secondary))
        .child(
            icons::icon_button(
                look,
                format!("media/mute/{item}/{index}"),
                if muted {
                    &icons::VOLUME_OFF
                } else {
                    &icons::VOICE
                },
                if muted { tr("Unmute") } else { tr("Mute") },
                Kind::Plain,
                move |w| w.dispatch(Action::Video(VideoCommand::Mute(!muted))),
            )
            .label(if muted { tr("Unmute") } else { tr("Mute") }),
        );
    let vol_pct = if muted {
        0
    } else {
        (video.volume * 100.0).round() as u8
    };
    let vol_down = (video.volume - 0.1).clamp(0.0, 1.0);
    let vol_up = (video.volume + 0.1).clamp(0.0, 1.0);
    // A phone has volume keys of its own, and no room here for these.
    if !cfg!(any(target_os = "android", target_os = "ios")) {
        bar = bar
            .child(
                icons::icon_button(
                    look,
                    format!("media/vol-down/{item}/{index}"),
                    &icons::VOLUME_OFF,
                    tr("Volume down"),
                    Kind::Plain,
                    move |w| w.dispatch(Action::Video(VideoCommand::Volume(vol_down))),
                )
                .label(tr("Volume down")),
            )
            .child(
                text(format!("{vol_pct}%"))
                    .font(type_::SMALL)
                    .color(look.muted),
            )
            .child(
                small_button(
                    look,
                    format!("media/vol-up/{item}/{index}"),
                    "+",
                    Kind::Plain,
                    move |w| w.dispatch(Action::Video(VideoCommand::Volume(vol_up))),
                )
                .label(tr("Volume up")),
            );
    }
    if !file.audio {
        bar = bar
            .child(
                icons::icon_button(
                    look,
                    format!("media/fullscreen/{item}/{index}"),
                    &icons::MAXIMIZE,
                    tr("Full screen"),
                    Kind::Plain,
                    |w| w.playback.fullscreen = !w.playback.fullscreen,
                )
                .label(tr("Full screen")),
            )
            .child(small_button(
                look,
                format!("media/save/{item}/{index}"),
                tr("Save"),
                Kind::Plain,
                move |w| w.save_attachment(save_item.clone(), index, save_name.clone()),
            ));
    }
    bar.child(
        icons::icon_button(
            look,
            format!("media/stop/{item}/{index}"),
            &icons::X,
            tr("Close"),
            Kind::Plain,
            |w| w.dispatch(Action::Video(VideoCommand::Stop)),
        )
        .label(tr("Close")),
    )
}

/// Full-window overlay when the user expands an active video attachment.
pub fn fullscreen_overlay(w: &Window) -> Option<El> {
    if !w.playback.fullscreen {
        return None;
    }
    let state = w.client.state();
    let video = state.video.as_ref().filter(|v| !v.audio)?;
    let file = state
        .messages
        .iter()
        .find(|m| m.item == video.item)
        .and_then(|m| m.attachments.get(video.index))?;
    let look = &w.look;
    let frame_pixels = w
        .playback
        .frame
        .as_ref()
        .filter(|(it, idx, _, _)| *it == video.item && *idx == video.index);
    let surface = if let Some((_, _, pixels, _)) = frame_pixels {
        el().pixels_fit(pixels, SurfaceFit::Fit)
            .grow(1.0)
            .w_full()
            .min_h(0.0)
    } else if let Some(poster) = file
        .preview
        .as_ref()
        .and_then(|p| pictures::image_fit(p, SurfaceFit::Fit))
    {
        poster.grow(1.0).w_full().min_h(0.0)
    } else {
        el().grow(1.0)
            .w_full()
            .min_h(0.0)
            .center()
            .child(text(file.name.clone()).font(type_::TITLE).color(look.text))
    };
    let pos_ms = frame_pixels
        .map(|(_, _, _, t)| *t)
        .or(video.played_ms)
        .unwrap_or(0);
    let bar = controls_bar(look, &video.item, video.index, file, video, pos_ms);
    let mut header = row().w_full().items_center().gap(8.0).child(
        text(file.name.clone())
            .font(type_::BODY)
            .color(look.text)
            .truncate()
            .grow(1.0),
    );
    if !w.client.state().preview {
        let (item, index, name) = (video.item.clone(), video.index, file.name.clone());
        let words = icebreak_text::i18n::fill(tr("Save {}"), &[&file.name]);
        header = header.child(
            small_button(
                look,
                "media/fullscreen-save",
                words.clone(),
                Kind::Plain,
                move |w| {
                    w.save_attachment(item.clone(), index, name.clone());
                },
            )
            .label(words),
        );
    }
    header = header.child(
        small_button(
            look,
            "media/fullscreen-close",
            tr("Exit full screen"),
            Kind::Plain,
            |w| w.playback.fullscreen = false,
        )
        .label(tr("Exit full screen")),
    );
    let mut sheet = col()
        .w_full()
        .h_full()
        .px(20.0)
        .py(20.0)
        .gap(12.0)
        .child(header)
        .child(surface)
        .child(bar);
    if let Some(err) = &video.error {
        sheet = sheet.child(text(err.clone()).font(type_::SMALL).color(look.danger));
    }
    Some(
        el().key("media/fullscreen-overlay")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(rgb(0x0b0c0e))
            .child(sheet),
    )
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

fn format_ms(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{}:{:02}", secs / 60, secs % 60)
}
