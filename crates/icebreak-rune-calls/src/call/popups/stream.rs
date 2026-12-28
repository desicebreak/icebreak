//! This account's stream while it's shared: Stream Settings from the share
//! buttons (stop it, share something else, its quality, its sound), and its
//! quality alone from its picture in the corner. They are menus as a right
//! click's are, `menu/choose.rs` of `icebreak-rune-people` carrying them out.

use icebreak_model::voice::{Resolution, SharePhase, State, StreamAudio, StreamQuality};
use icebreak_rune_kit::{
    icons,
    ui::{
        call::{Popup, RESOLUTIONS},
        frame_rate,
        menu::{Act, Check, Menu, Row},
    },
    window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::PointerPress;

/// The share button `control`: what to share, or while something is, that
/// stream's settings.
pub fn share(w: &mut Window, control: &'static str) {
    if w.client.state().voice.sharing.is_some() {
        let rows = settings(&w.client.state().voice);
        return show(w, control, rows);
    }
    let open = w.areas.calls.popup == Some(Popup::Share);
    super::close(w);
    if !open {
        icebreak_rune_kit::ui::call::open_share(w, control);
    }
}

/// The stream's quality alone, above `control`.
pub fn quality(w: &mut Window, control: &'static str) {
    let rows = quality_rows(&w.client.state().voice);
    show(w, control, rows);
}

/// The menu of this account's own stream, from a right click on it.
pub fn tile_menu(w: &mut Window, at: PointerPress) {
    let voice = &w.client.state().voice;
    let rows = vec![
        Row {
            icon: Some(&icons::SCREEN_SHARE_OFF),
            ..Row::plain(Act::StopSharing, tr("Stop sharing"))
        },
        quality_row(voice),
    ];
    super::close(w);
    frame_rate::start(w, w.client.state().voice.quality.fps);
    w.areas.menus.menu = Some(Menu::new((at.x, at.y), "", rows));
}

fn show(w: &mut Window, control: &'static str, rows: Vec<Row>) {
    super::close(w);
    if !rows.is_empty() {
        frame_rate::start(w, w.client.state().voice.quality.fps);
        w.areas.menus.menu = Some(Menu {
            above: Some(control),
            ..Menu::new((0.0, 0.0), "", rows)
        });
    }
}

/// Stream Settings' rows. Only a stream that's live changes; one starting
/// can be stopped.
fn settings(voice: &State) -> Vec<Row> {
    let live = quality_row(voice);
    vec![
        Row {
            icon: Some(&icons::SCREEN_SHARE_OFF),
            danger: true,
            ..Row::plain(Act::StopSharing, tr("Stop Streaming"))
        },
        Row {
            icon: Some(&icons::SCREEN_SHARE),
            disabled: live.disabled,
            ..Row::plain(Act::ChangeStream, tr("Change Stream"))
        },
        live,
        Row {
            check: Check::Box(voice.stream_audio != StreamAudio::Off),
            ..Row::plain(Act::StreamAudio, tr("Share Stream Audio"))
        },
    ]
}

fn quality_row(voice: &State) -> Row {
    let submenu = quality_rows(voice);
    Row {
        disabled: submenu.is_empty(),
        submenu,
        ..Row::plain(Act::Event, tr("Stream Quality"))
    }
}

/// A live stream's frame rates, the last typed, and resolutions, the ones in
/// force marked; none before it's live.
fn quality_rows(voice: &State) -> Vec<Row> {
    let Some(sharing) = voice
        .sharing
        .as_ref()
        .filter(|share| share.phase == SharePhase::Live)
    else {
        return Vec::new();
    };
    let heading = |label: &'static str, separated| Row {
        disabled: true,
        separated,
        ..Row::plain(Act::Event, label)
    };
    let choice = |act, label: String, on| Row {
        check: Check::Radio(on),
        ..Row::plain(act, label)
    };
    let fps_label = |fps: u32| i18n::fill(tr("{} fps"), &[&fps]);
    let current = voice.quality.fps;
    let mut rows = vec![heading(tr("Frame rate"), false)];
    rows.extend(
        StreamQuality::FRAME_RATES
            .map(|fps| choice(Act::StreamFps(fps), fps_label(fps), fps == current)),
    );
    rows.push(Row {
        check: Check::Radio(!StreamQuality::FRAME_RATES.contains(&current)),
        ..Row::plain(Act::TypeFps, tr("Frame rate"))
    });
    rows.push(heading(tr("Resolution"), true));
    for (resolution, label) in RESOLUTIONS {
        let supported = resolution == Resolution::Source
            || sharing
                .source_size
                .is_none_or(|(_, height)| resolution.bounds().1 <= height);
        let on = resolution == sharing.resolution;
        // A window can shrink below the limit chosen, and grow back.
        if supported || on {
            rows.push(Row {
                disabled: !supported,
                ..choice(Act::StreamResolution(resolution), tr(label).to_owned(), on)
            });
        }
    }
    rows
}
