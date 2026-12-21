//! Voice's camera and streams card, with the camera tried in Settings, and
//! the folded card of how Discord calls send the microphone.

use icebreak_audio::voice_modules::{DEFAULT_KBPS, LEAST_KBPS, MOST_BOOST_DB, MOST_KBPS};
use icebreak_media::camera::Camera;
use icebreak_model::{picture::Feed, voice::Command};
use icebreak_text::i18n::{self, tr};
use rune::{El, SurfaceFit, col, el, text};

use super::super::{
    catalog::{Card, Key},
    form,
};
use icebreak_rune_kit::{
    look::{rgb, type_},
    widgets::{Kind, small_button},
    window::Window,
};

/// The size the camera is filmed at while it's tried.
const PREVIEW: (u32, u32) = (400, 225);

/// Starts trying the camera chosen, or says why it can't.
pub(super) fn test_camera(w: &mut Window) {
    let camera = w.client.state().voice.camera.clone();
    let feed = Feed::new();
    feed.show_at(Some(PREVIEW));
    let ui = &mut w.areas.settings;
    ui.camera_frame = None;
    ui.camera_note.clear();
    match Camera::open(camera.as_deref(), Box::new(feed.sink())) {
        Ok(camera) => ui.camera = Some((camera, feed)),
        Err(error) => {
            ui.camera_note = icebreak_model::voice::said(
                &error.to_string(),
                tr("Could not start your camera."),
                tr("No camera found. Connect one and try again."),
            );
        }
    }
}

/// Takes the camera's newest picture; true when there was one.
pub(super) fn take_frame(w: &mut Window) -> bool {
    let ui = &mut w.areas.settings;
    let Some((_, feed)) = ui.camera.as_ref() else {
        return false;
    };
    match icebreak_rune_calls::call_video::take_feed_frame(feed) {
        Some(pixels) => {
            ui.camera_frame = Some(pixels);
            true
        }
        None => false,
    }
}

/// The camera with its preview, shown only while it's tried, and how
/// streams are captured, encoded and previewed.
pub(super) fn video_card(w: &Window) -> El {
    let look = &w.look;
    let state = &w.client.state().voice;
    let voice = &w.prefs.voice;
    let ui = &w.areas.settings;
    let testing = ui.camera.is_some();
    let mut try_it = small_button(
        look,
        "settings/camera-test",
        if testing {
            tr("Stop video")
        } else {
            tr("Test video")
        },
        Kind::Plain,
        |w| {
            if w.areas.settings.camera.take().is_some() {
                w.areas.settings.camera_frame = None;
            } else {
                test_camera(w);
            }
        },
    );
    if state.cameras.is_empty() {
        try_it = try_it.focusable(false);
    }
    let preview = (testing || !ui.camera_note.is_empty()).then(|| camera_preview(w));
    let camera_list = super::device_list(
        w,
        "camera",
        &state.cameras,
        state.camera.as_deref(),
        Command::Camera,
    )
    .or_else(|| {
        Some(form::note(
            w,
            tr("No camera found. Connect one, then refresh."),
        ))
    });
    let encode = voice.gpu_encoding.unwrap_or(true);
    let live = voice.enhanced_live_preview;
    let cursor = voice.hide_share_cursor;
    let rows = vec![
        form::setting_below(w, "settings/camera", Key::Camera, None, camera_list),
        form::setting_below(
            w,
            "settings/camera-preview",
            Key::CameraTest,
            Some(try_it),
            preview,
        ),
        form::switch(
            w,
            "settings/gpu-encoding",
            Key::GpuEncoding,
            encode,
            move |w| {
                w.prefs.set_gpu_encoding(!encode);
            },
        ),
        form::switch(
            w,
            "settings/live-preview",
            Key::LivePreview,
            live,
            move |w| {
                w.prefs.set_live_preview(!live);
            },
        ),
        form::switch(
            w,
            "settings/hide-share-cursor",
            Key::HideShareCursor,
            cursor,
            move |w| w.prefs.set_hide_share_cursor(!cursor),
        ),
    ];
    form::card(w, Card::Video, rows)
}

/// The camera's picture, 16:9, black in every theme, or what it's doing.
fn camera_preview(w: &Window) -> El {
    let look = &w.look;
    let ui = &w.areas.settings;
    let (width, height) = (PREVIEW.0 as f32, PREVIEW.1 as f32);
    match ui.camera_frame.as_ref() {
        Some(pixels) => el()
            .key("settings/camera-test/frame")
            .pixels_fit(pixels, SurfaceFit::Fit)
            .size(width, height)
            .radius(8.0),
        None => {
            let note = if ui.camera_note.is_empty() {
                tr("Starting your camera...")
            } else {
                ui.camera_note.as_str()
            };
            el().key("settings/camera-test/note")
                .size(width, height)
                .radius(8.0)
                .fill(rgb(0x000000))
                .center()
                .child(
                    text(note)
                        .font(type_::ROW)
                        .color(look.secondary)
                        .wrap()
                        .padding(12.0),
                )
        }
    }
}

/// How Discord calls send the microphone, past Discord's own settings:
/// raw, stereo, the bitrate and the boost; the packets' priority and, on
/// Windows, Windows' own effects. Folded until opened.
pub(super) fn advanced_card(w: &Window) -> El {
    if !super::linked(w) {
        return col();
    }
    let modules = w.prefs.voice.voice_modules;
    let kbps = modules.bitrate_kbps.clamp(LEAST_KBPS, MOST_KBPS);
    let boost = modules.boost_db.clamp(0.0, MOST_BOOST_DB).round() as u32;
    let gain = 10f32.powf(boost as f32 / 20.0);
    let bitrate_note = (kbps > DEFAULT_KBPS).then(|| {
        form::note(
            w,
            i18n::fill(
                tr("Uses about {} KB of upload a second, and a weak connection may drop more of it."),
                &[&(kbps / 8)],
            ),
        )
    });
    let boost_note = (boost > 0).then(|| {
        form::note(
            w,
            tr("Past what your microphone can reach, so loud sounds clip."),
        )
    });
    let mut rows = vec![
        form::switch(
            w,
            "settings/raw-microphone",
            Key::RawMicrophone,
            modules.raw,
            |w| w.prefs.change_modules(|m| m.raw = !m.raw),
        ),
        form::switch(
            w,
            "settings/stereo-microphone",
            Key::StereoMicrophone,
            modules.stereo,
            |w| w.prefs.change_modules(|m| m.stereo = !m.stereo),
        ),
        form::setting_below(
            w,
            "settings/bitrate",
            Key::Bitrate,
            Some(
                form::stepper(
                    w,
                    "settings/bitrate",
                    format!("{kbps} kbps"),
                    move |w| {
                        let to = kbps.saturating_sub(8).max(LEAST_KBPS);
                        w.prefs.change_modules(|m| m.bitrate_kbps = to);
                    },
                    move |w| {
                        let to = (kbps + 8).min(MOST_KBPS);
                        w.prefs.change_modules(|m| m.bitrate_kbps = to);
                    },
                )
                .label(tr("Bitrate")),
            ),
            bitrate_note,
        ),
        form::switch(
            w,
            "settings/constant-bitrate",
            Key::ConstantBitrate,
            modules.constant_bitrate,
            |w| {
                w.prefs
                    .change_modules(|m| m.constant_bitrate = !m.constant_bitrate);
            },
        ),
        form::setting_below(
            w,
            "settings/boost",
            Key::MicrophoneBoost,
            Some(
                form::stepper(
                    w,
                    "settings/boost",
                    if boost == 0 {
                        tr("Off").to_owned()
                    } else {
                        format!("+{boost} dB (x{gain:.1})")
                    },
                    move |w| {
                        let to = boost.saturating_sub(1) as f32;
                        w.prefs.change_modules(|m| m.boost_db = to);
                    },
                    move |w| {
                        let to = (boost + 1).min(MOST_BOOST_DB as u32) as f32;
                        w.prefs.change_modules(|m| m.boost_db = to);
                    },
                )
                .label(tr("Microphone boost")),
            ),
            boost_note,
        ),
    ];
    if cfg!(any(windows, target_os = "linux")) {
        let qos = w.prefs.voice.discord_voice_qos;
        rows.push(form::switch(
            w,
            "settings/packet-priority",
            Key::PacketPriority,
            qos,
            move |w| w.prefs.set_voice_qos(!qos),
        ));
    }
    if cfg!(windows) {
        let effects = w.prefs.voice.windows_microphone_effects;
        rows.push(form::switch(
            w,
            "settings/windows-effects",
            Key::WindowsEffects,
            effects,
            move |w| w.prefs.set_windows_effects(!effects),
        ));
    }
    form::card(w, Card::VoiceAdvanced, rows)
}
