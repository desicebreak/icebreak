//! Go Live's menu as it's drawn: the sources, which scroll, over the
//! settings' rows and the Go Live or Switch button, which stay in view;
//! the open setting's choices beside the menu.

use icebreak_model::voice::{Ceiling, StreamAudio, StreamQuality};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, ScrollSpec, SurfaceFit, TextStyle, col, el, row, text};

use super::share::{Event, RESOLUTIONS, Setting, Share, SourcePreview, event};
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    ui::{
        call::{SHARE_WIDTH, ceiling},
        frame_rate,
    },
    widgets::line,
    window::Window,
};

/// The menu's width with nothing in it to picture.
const NARROW: f32 = 240.0;

/// How wide a setting's choices are, whichever it is, so all open on the
/// same side of the menu.
const SIDE: f32 = 255.0;

/// The words of what's chosen, in a list and under a picture.
const CHOSEN: TextStyle = TextStyle::new(14.0, 700.0);
const TAKEN: TextStyle = TextStyle::new(13.0, 700.0);

/// The tallest the sources get before they scroll: two rows of screens or
/// windows and the top of a third.
const SOURCES_TALLEST: f32 = 400.0;

/// The tallest a setting's choices get before they scroll.
const SIDE_TALLEST: f32 = 400.0;

/// The menu's width: two pictures of screens or windows to a row, narrower
/// where there are none, and across a phone's sheet.
pub fn width(w: &Window, share: &Share) -> f32 {
    let room = w.mobile.layout().width - 16.0;
    w.side(if share.screens.is_empty() && share.windows.is_empty() {
        NARROW
    } else {
        SHARE_WIDTH.min(room)
    })
}

fn heading(look: &Look, label: &str) -> El {
    text(label)
        .font(type_::HEADING)
        .color(look.muted)
        .px(8.0)
        .pt(6.0)
        .pb(4.0)
}

/// A row of the menu or of a setting's choices, before its words.
fn line_of(
    w: &Window,
    key: String,
    label: &str,
    press: Option<impl Fn(&mut Window) + 'static>,
) -> El {
    let line = row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(press.is_some())
        .w_full()
        .min_h(w.tap(32.0))
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(4.0);
    match press {
        Some(press) => line
            .hover(w.look.active)
            .on_press(move |w: &mut Window| press(w)),
        None => line,
    }
}

/// `label`, over what it means where it says.
fn words(look: &Look, label: &str, note: Option<&str>, bold: bool, enabled: bool) -> El {
    let ink = if enabled { look.text } else { look.faint };
    let words = col().grow(1.0).min_w(0.0).child(
        text(label)
            .font(if bold { CHOSEN } else { type_::MENU })
            .color(ink)
            .truncate(),
    );
    match note {
        Some(note) => words
            .py(5.0)
            .gap(2.0)
            .child(text(note).font(type_::SMALL).color(look.muted).truncate()),
        None => words,
    }
}

/// The tick before the choice chosen, and its room before the others.
fn tick(look: &Look, chosen: bool) -> El {
    let slot = el().size(16.0, 16.0);
    if chosen {
        slot.child(icons::draw(&icons::CHECK, 16.0, look.accent))
    } else {
        slot
    }
}

/// One of several choices: the one chosen has a tick before it, where the
/// others keep room for one.
fn choice(
    w: &Window,
    key: String,
    (label, note): (&str, Option<&str>),
    chosen: bool,
    press: Option<impl Fn(&mut Window) + 'static>,
) -> El {
    let look = &w.look;
    let enabled = press.is_some();
    line_of(w, key, label, press)
        .child(tick(look, chosen))
        .child(words(look, label, note, chosen, enabled))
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
            .size(inner, height)
            .fill(look.field),
        None => col()
            .size(inner, height)
            .center()
            .fill(look.field)
            .child(icons::draw(&icons::SCREEN_SHARE, 24.0, look.faint)),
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
            row().w_full().justify_center().child(
                text(title)
                    .font(if checked { TAKEN } else { type_::CONTEXT })
                    .color(if checked { look.text } else { look.secondary })
                    .shrink()
                    .truncate(),
            ),
        )
}

/// The share menu: the sources, which scroll, over the settings' rows and
/// the Go Live or Switch button, which stay in view.
pub fn menu(w: &Window, share: &Share) -> El {
    let look = &w.look;
    let card_width = (width(w, share) - 16.0) / 2.0;
    let mut choices = col().w_full().gap(2.0);
    for (label, sources, first, prefix) in [
        (tr("Screens"), &share.screens, 0, "screen"),
        (tr("Windows"), &share.windows, share.screens.len(), "window"),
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
        choices = choices.child(heading(look, tr("Screen"))).child(choice(
            w,
            "call/share-dialog".into(),
            (
                if cfg!(target_os = "android") {
                    tr("Screen or app")
                } else {
                    tr("Screen or window")
                },
                Some(tr("Picked in the system's dialog")),
            ),
            share.pick == Some(dialog_index),
            Some(move |w: &mut Window| event(w, Event::Pick(dialog_index))),
        ));
    }
    if !share.cameras.is_empty() {
        choices = choices.child(heading(look, tr("Cameras")));
        let first = dialog_index + usize::from(share.dialog);
        for (index, title) in share.cameras.iter().enumerate() {
            let at = first + index;
            choices = choices.child(choice(
                w,
                format!("call/share-camera/{index}"),
                (title, None),
                share.pick == Some(at),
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
        let open = share.side == Some(setting);
        // The audio's can be long: a press opens it, and closes it again.
        let next = (setting != Setting::Audio || !open).then_some(setting);
        let row = (setting != Setting::Audio || open).then_some(setting);
        let mut item = line_of(
            w,
            key_of(setting).into(),
            label,
            Some(move |w: &mut Window| event(w, Event::Side(next))),
        )
        .on_hover_change(pointed(row))
        .child(text(label).font(type_::MENU).color(look.text))
        .child(
            row_end().child(
                text(share.value(setting))
                    .font(type_::MENU)
                    .color(look.muted)
                    .shrink()
                    .truncate(),
            ),
        )
        .child(icons::draw(&icons::CHEVRON_RIGHT, 16.0, look.secondary));
        // Lit while its choices show, as a menu's row with its submenu.
        if open {
            item = item.fill(look.active);
        }
        settings = settings.child(item);
    }
    // A GPU's encoder has one setting. Linux builds always encode on it.
    let on_cpu = !cfg!(target_os = "linux") && !w.prefs.voice.gpu_encoding.unwrap_or(true);
    if on_cpu && !share.switching {
        let label = tr("Higher quality");
        settings = settings.child(
            line_of(
                w,
                "call/share-quality".into(),
                label,
                Some(|w: &mut Window| event(w, Event::HighQuality)),
            )
            .on_hover_change(pointed(None))
            .child(words(
                look,
                label,
                Some(tr("Sharper, at twice the CPU")),
                false,
                true,
            ))
            .child(icons::checkbox(look, share.quality.high_quality)),
        );
    }
    let label = if share.switching {
        tr("Switch")
    } else {
        tr("Go Live")
    };
    let ready = !share.switching || share.pick.is_some();
    let ink = look.on_accent;
    let mut go = row()
        .key("call/share-go")
        .role("button")
        .label(label)
        .focusable(ready)
        .w_full()
        .h(w.tap(38.0))
        .gap(8.0)
        .center()
        .radius(8.0)
        .fill(look.accent.alpha(if ready { 1.0 } else { 0.5 }))
        .child(icons::draw(&icons::SCREEN_SHARE, 18.0, ink))
        .child(text(label).font(type_::NAME).color(ink));
    if ready {
        go = go
            .hover(look.lift(look.accent))
            .on_press(|w: &mut Window| event(w, Event::Go));
    }
    // Only the sources give way where the window is short. There are none to
    // choose here where the system asks as the stream starts.
    let sources = (!choices.children.is_empty()).then(|| {
        choices
            .shrink()
            .min_h(0.0)
            .max_h(SOURCES_TALLEST)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
    });
    let between = sources.is_some().then(|| line(look).my(8.0));
    col()
        .w_full()
        .shrink()
        .min_h(0.0)
        .padding(6.0)
        .children(sources)
        .children(between)
        .child(settings)
        .child(col().w_full().px(4.0).pt(10.0).pb(4.0).child(go))
}

/// The end of a row, for what's kept to its right.
fn row_end() -> El {
    row().grow(1.0).min_w(0.0).justify_end()
}

/// The pointer came to a row: it opens the choices of `setting`, or closes
/// those open.
fn pointed(setting: Option<Setting>) -> impl Fn(&mut Window, bool, &mut rune::Tx) {
    move |w, inside, tx| {
        // A sheet's rows open on a press alone.
        if inside
            && !w.compact()
            && let Some(share) = &mut w.areas.calls.share
        {
            share.pending.point(&mut share.side, setting, tx);
        }
    }
}

/// [`side_choices`] on a card beside its setting's row.
pub fn side_list(w: &Window, share: &Share) -> Option<El> {
    let setting = share.side?;
    let rows = side_choices(w, share)?;
    Some(
        icebreak_rune_kit::motion::menu(super::panel(
            &w.look,
            "call/share-side",
            SIDE,
            rows.shrink()
                .min_h(0.0)
                .max_h(SIDE_TALLEST)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                }),
        ))
        .on_hover_change(|w: &mut Window, inside: bool, _: &mut rune::Tx| {
            if inside && let Some(share) = &mut w.areas.calls.share {
                share.pending.keep();
            }
        })
        .anchored_fit(key_of(setting), rune::Side::Right, Align::Start, 10.0),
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
                let note =
                    (*audio == StreamAudio::All).then_some(tr("Excludes Icebreak's own audio"));
                let audio = audio.clone();
                let chosen = audio == share.audio;
                rows = rows.child(choice(
                    w,
                    format!("call/share-audio/{index}"),
                    (title, note),
                    chosen,
                    Some(move |w: &mut Window| event(w, Event::Audio(audio.clone()))),
                ));
            }
        }
        Setting::Resolution => {
            for (resolution, _) in RESOLUTIONS {
                let label = share.resolution_label(resolution);
                let supported = share.supports(resolution);
                rows = rows.child(choice(
                    w,
                    format!("call/share-resolution/{label}"),
                    (&label, None),
                    resolution == share.resolution(),
                    supported.then_some(move |w: &mut Window| {
                        event(w, Event::Resolution(resolution));
                    }),
                ));
            }
        }
        Setting::FrameRate => {
            for fps in StreamQuality::FRAME_RATES {
                rows = rows.child(choice(
                    w,
                    format!("call/share-fps/{fps}"),
                    (&i18n::fill(tr("{} fps"), &[&fps]), None),
                    fps == share.quality.fps,
                    Some(move |w: &mut Window| event(w, Event::Fps(fps))),
                ));
            }
            let typed = !StreamQuality::FRAME_RATES.contains(&share.quality.fps);
            rows = rows.child(
                row()
                    .w_full()
                    .min_h(w.tap(32.0))
                    .px(8.0)
                    .gap(8.0)
                    .items_center()
                    .child(tick(look, typed))
                    .child(frame_rate::field(w, "call/share-fps/typed", |w, _| {
                        if let Some(fps) = frame_rate::typed(w) {
                            event(w, Event::Fps(fps));
                        }
                    })),
            );
        }
        Setting::Bitrate => {
            for (at, ceiling_of) in Ceiling::ALL.into_iter().enumerate() {
                let (name, hint) = ceiling(ceiling_of);
                rows = rows.child(choice(
                    w,
                    format!("call/share-bitrate/{at}"),
                    (tr(name), Some(tr(hint))),
                    ceiling_of == share.quality.ceiling,
                    Some(move |w: &mut Window| event(w, Event::Bitrate(ceiling_of))),
                ));
            }
        }
    }
    Some(rows)
}
