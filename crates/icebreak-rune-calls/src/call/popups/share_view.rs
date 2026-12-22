//! Go Live's menu as it's drawn: the sources, which scroll, over the
//! settings' rows and the Go Live or Switch button, which stay in view;
//! the open setting's choices beside the menu.

use icebreak_model::voice::{Ceiling, StreamAudio, StreamQuality};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, ScrollSpec, SurfaceFit, col, el, row, text};

use super::{
    popup_row,
    share::{Event, RESOLUTIONS, Setting, Share, SourcePreview, event},
};
use icebreak_rune_kit::{
    look::{Look, type_},
    ui::call::ceiling,
    widgets::{Kind, button, line},
    window::Window,
};

/// The tallest the sources get before they scroll: two rows of screens or
/// windows and the top of a third.
const SOURCES_TALLEST: f32 = 400.0;

/// The tallest a setting's choices get before they scroll.
const SIDE_TALLEST: f32 = 400.0;

fn heading(look: &Look, label: &str) -> El {
    text(label)
        .font(type_::HEADING)
        .color(look.muted)
        .px(10.0)
        .pt(8.0)
        .pb(2.0)
}

fn key_of(setting: Setting) -> &'static str {
    match setting {
        Setting::Audio => "call/share-audio",
        Setting::Resolution => "call/share-resolution",
        Setting::FrameRate => "call/share-fps",
        Setting::Bitrate => "call/share-bitrate",
    }
}

/// A screen or window in the share menu: its picture, once taken, over its
/// name.
fn screen_card(
    look: &Look,
    key: String,
    title: &str,
    preview: Option<&SourcePreview>,
    width: f32,
    checked: bool,
    at: usize,
) -> El {
    let inner = width - 8.0;
    let height = inner * 9.0 / 16.0;
    let frame = match preview {
        Some(preview) => el()
            .pixels_fit(&preview.pixels, SurfaceFit::Fit)
            .size(inner, height),
        None => el().size(inner, height).fill(look.field),
    }
    .radius(4.0)
    .border(
        if checked { 2.0 } else { 1.0 },
        if checked { look.accent } else { look.line },
    );
    col()
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
        .w(width)
        .padding(4.0)
        .gap(4.0)
        .radius(6.0)
        .hover(look.active)
        .on_press(move |w: &mut Window| event(w, Event::Pick(at)))
        .child(frame)
        .child(
            text(title)
                .font(if checked { type_::NAME } else { type_::ROW })
                .color(if checked { look.text } else { look.secondary })
                .w_full()
                .truncate(),
        )
}

/// The share menu: the sources, which scroll, over the settings' rows and
/// the Go Live or Switch button, which stay in view.
pub fn menu(w: &Window, share: &Share) -> El {
    let look = &w.look;
    if !share.listed() {
        return col()
            .w_full()
            .padding(16.0)
            .child(text(tr("Loading...")).font(type_::SMALL).color(look.muted));
    }
    // Across the window in a phone's sheet.
    let width = w.side(if share.screens.is_empty() && share.windows.is_empty() {
        super::share::NARROW
    } else {
        super::share::WIDTH
    });
    let mut choices = col().w_full().gap(2.0);
    let card_width = (width - 16.0) / 2.0;
    for (label, sources, first, prefix) in [
        (tr("SCREENS"), &share.screens, 0, "screen"),
        (tr("WINDOWS"), &share.windows, share.screens.len(), "window"),
    ] {
        if sources.is_empty() {
            continue;
        }
        choices = choices.child(heading(look, label));
        let mut rows = col().w_full().gap(4.0);
        for (row_index, pair) in sources.chunks(2).enumerate() {
            let mut cards = row().gap(4.0);
            for (index, (title, picture)) in pair.iter().enumerate() {
                let at = first + row_index * 2 + index;
                cards = cards.child(screen_card(
                    look,
                    format!("call/share-{prefix}/{at}"),
                    title,
                    picture.as_ref(),
                    card_width,
                    share.pick == Some(at),
                    at,
                ));
            }
            rows = rows.child(cards);
        }
        choices = choices.child(rows);
    }
    let dialog_index = share.screens.len() + share.windows.len();
    if share.dialog {
        choices = choices.child(heading(look, tr("SCREEN"))).child(popup_row(
            w,
            "call/share-dialog",
            tr("Screen or window"),
            Some(tr("Picked in the system's dialog").to_owned()),
            Some(share.pick == Some(dialog_index)),
            Some(move |w: &mut Window| event(w, Event::Pick(dialog_index))),
        ));
    }
    if !share.cameras.is_empty() {
        choices = choices.child(heading(look, tr("CAMERAS")));
        let first = dialog_index + usize::from(share.dialog);
        for (index, title) in share.cameras.iter().enumerate() {
            let at = first + index;
            choices = choices.child(popup_row(
                w,
                format!("call/share-camera/{index}"),
                title,
                None,
                Some(share.pick == Some(at)),
                Some(move |w: &mut Window| event(w, Event::Pick(at))),
            ));
        }
    }
    // Each setting in a row that names what's chosen; its choices open
    // beside it, so nothing here moves.
    let mut settings = col().w_full().gap(2.0);
    for &setting in share.settings() {
        let label = match setting {
            Setting::Audio => tr("Audio"),
            Setting::Resolution => tr("Resolution"),
            Setting::FrameRate => tr("Frame rate"),
            Setting::Bitrate => tr("Bitrate"),
        };
        let next = (setting != Setting::Audio || share.side != Some(setting)).then_some(setting);
        settings = settings.child(
            popup_row(
                w,
                key_of(setting),
                label,
                Some(share.value(setting)),
                None,
                Some(move |w: &mut Window| event(w, Event::Side(next))),
            )
            .fill(if share.side == Some(setting) {
                look.active
            } else {
                look.raised
            })
            .on_hover(move |w: &mut Window| {
                if setting != Setting::Audio {
                    event(w, Event::Side(Some(setting)));
                }
            }),
        );
    }
    // A GPU's encoder has one setting. Linux builds always encode on it.
    let on_cpu = !cfg!(target_os = "linux") && !w.prefs.voice.gpu_encoding.unwrap_or(true);
    if on_cpu && !share.switching {
        settings = settings.child(popup_row(
            w,
            "call/share-quality",
            tr("Higher quality"),
            Some(tr("Sharper, at twice the CPU").to_owned()),
            Some(share.quality.high_quality),
            Some(|w: &mut Window| event(w, Event::HighQuality)),
        ));
    }
    let label = if share.switching {
        tr("Switch")
    } else {
        tr("Go Live")
    };
    let go: Option<fn(&mut Window)> =
        (!share.switching || share.pick.is_some()).then_some(|w| event(w, Event::Go));
    col()
        .w_full()
        .padding(6.0)
        .child(choices.max_h(SOURCES_TALLEST).scroll(ScrollSpec {
            stick_bottom: false,
        }))
        .child(line(look))
        .child(settings)
        .child(col().w_full().px(4.0).pt(10.0).pb(4.0).child(button(
            look,
            "call/share-go",
            label,
            Kind::Primary,
            go,
        )))
}

/// [`side_choices`] on a card beside its setting's row.
pub fn side_list(w: &Window, share: &Share) -> Option<El> {
    let setting = share.side?;
    let rows = side_choices(w, share)?;
    Some(
        super::panel(
            &w.look,
            "call/share-side",
            250.0,
            rows.max_h(SIDE_TALLEST).scroll(ScrollSpec {
                stick_bottom: false,
            }),
        )
        .anchored(key_of(setting), rune::Side::Right, Align::Start, 4.0),
    )
}

/// The open setting's choices, the one chosen ticked.
pub fn side_choices(w: &Window, share: &Share) -> Option<El> {
    let setting = share.side?;
    let look = &w.look;
    let mut rows = col().w_full().padding(6.0).gap(2.0);
    match setting {
        Setting::Audio => {
            if share.switching {
                rows = rows.child(
                    text(tr("Changes apply immediately"))
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .px(8.0)
                        .pb(6.0),
                );
            }
            for (index, (audio, title)) in share.audio_options.iter().enumerate() {
                let subtitle = (*audio == StreamAudio::All)
                    .then(|| "Excludes Icebreak's own audio".to_owned());
                let audio = audio.clone();
                let chosen = audio == share.audio;
                rows = rows.child(popup_row(
                    w,
                    format!("call/share-audio/{index}"),
                    title,
                    subtitle,
                    Some(chosen),
                    Some(move |w: &mut Window| event(w, Event::Audio(audio.clone()))),
                ));
            }
        }
        Setting::Resolution => {
            for (resolution, _) in RESOLUTIONS {
                let label = share.resolution_label(resolution);
                let supported = share.supports(resolution);
                rows = rows.child(popup_row(
                    w,
                    format!("call/share-resolution/{label}"),
                    &label,
                    None,
                    Some(resolution == share.resolution()),
                    supported.then_some(move |w: &mut Window| {
                        event(w, Event::Resolution(resolution));
                    }),
                ));
            }
        }
        Setting::FrameRate => {
            for fps in StreamQuality::FRAME_RATES {
                rows = rows.child(popup_row(
                    w,
                    format!("call/share-fps/{fps}"),
                    &i18n::fill(tr("{} fps"), &[&fps]),
                    None,
                    Some(fps == share.quality.fps),
                    Some(move |w: &mut Window| event(w, Event::Fps(fps))),
                ));
            }
        }
        Setting::Bitrate => {
            for (at, choice) in Ceiling::ALL.into_iter().enumerate() {
                let (name, hint) = ceiling(choice);
                rows = rows.child(popup_row(
                    w,
                    format!("call/share-bitrate/{at}"),
                    tr(name),
                    Some(tr(hint).to_owned()),
                    Some(choice == share.quality.ceiling),
                    Some(move |w: &mut Window| event(w, Event::Bitrate(choice))),
                ));
            }
        }
    }
    Some(rows)
}
