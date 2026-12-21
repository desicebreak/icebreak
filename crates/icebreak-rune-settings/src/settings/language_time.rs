//! Language & Time: the app's language, and the formats used to show dates
//! and times, kept in `layout.toml` and handed
//! to the core's clock.

use icebreak_text::{
    clock::{self, DateFormat},
    i18n::{Language, later, tr},
};
use rune::{El, col, row, text};

use super::{
    catalog::{Card, Key},
    desktop::flag_switch,
    form,
};
use icebreak_rune_kit::{look::type_, prefs::Prefs, window::Window};

const DATE_FORMATS: [&str; 3] = [
    later("Day/Month/Year"),
    later("Month/Day/Year"),
    later("Year-Month-Day"),
];

/// Auto, 12-hour and 24-hour, as `twelve_hour_clock` keeps them.
const TIME_FORMATS: [Option<bool>; 3] = [None, Some(true), Some(false)];

/// Hands the date's order and the clock to what formats times, as the
/// window opens and as either changes.
pub(super) fn apply_clock(prefs: &Prefs) {
    let date = prefs
        .get::<usize>("date_format")
        .and_then(|at| DateFormat::ALL.get(at).copied());
    clock::set_date_format(date);
    // After the date's order, which Discord's timestamps follow.
    icebreak_rune_people::timestamps::set_twelve_hour_clock(
        prefs
            .get::<bool>("twelve_hour_clock")
            .unwrap_or_else(icebreak_rune_kit::system_clock::twelve_hour),
    );
}

pub(super) fn page(w: &Window) -> El {
    let look = &w.look;
    let current = w.prefs.interface_language.as_deref();
    let mut languages = row().w_full().gap(6.0).flex_wrap().child(
        row()
            .key("settings/lang/default")
            .role("button")
            .label(tr("System language"))
            .focusable(true)
            .px(10.0)
            .py(5.0)
            .radius(6.0)
            .fill(if current.is_none() {
                look.active
            } else {
                look.chat
            })
            .hover(look.hover)
            .on_press(|w: &mut Window| w.prefs.set_language(None))
            .child(
                text(tr("System language"))
                    .font(type_::ROW)
                    .color(look.text),
            ),
    );
    for lang in Language::offered() {
        let selected = current == Some(lang.code());
        languages = languages.child(
            row()
                .key(format!("settings/lang/{}", lang.code()))
                .role("button")
                .label(lang.name())
                .focusable(true)
                .px(10.0)
                .py(5.0)
                .radius(6.0)
                .fill(if selected { look.active } else { look.chat })
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.prefs.set_language(Some(lang));
                    apply_clock(&w.prefs);
                })
                .child(text(lang.name()).font(type_::ROW).color(look.text)),
        );
    }
    let language = vec![form::setting_below(
        w,
        "settings/language",
        Key::Language,
        None,
        Some(languages),
    )];

    let twelve = w.prefs.get::<bool>("twelve_hour_clock");
    let time = TIME_FORMATS.iter().position(|format| *format == twelve);
    let date = w
        .prefs
        .get::<usize>("date_format")
        .filter(|&at| at < DATE_FORMATS.len())
        .unwrap_or_else(|| DateFormat::default_for(twelve.unwrap_or(false)) as usize);
    let dates = DATE_FORMATS.map(tr);
    let clock_rows = vec![
        form::setting(
            w,
            "settings/time-format",
            Key::TimeFormat,
            Some(form::choice(
                w,
                "settings/time-format",
                &[tr("Auto"), tr("12-hour"), tr("24-hour")],
                time,
                |w, at| {
                    match TIME_FORMATS[at] {
                        Some(twelve) => w.prefs.put("twelve_hour_clock", &twelve),
                        None => w.prefs.unset("twelve_hour_clock"),
                    }
                    apply_clock(&w.prefs);
                },
            )),
        ),
        flag_switch(w, "settings/clock-seconds", Key::ClockSeconds),
        form::setting_below(
            w,
            "settings/date-format",
            Key::DateFormat,
            None,
            Some(form::choice(
                w,
                "settings/date-format",
                &dates,
                Some(date),
                |w, at| {
                    w.prefs.put("date_format", &at);
                    apply_clock(&w.prefs);
                },
            )),
        ),
    ];
    col()
        .w_full()
        .gap(16.0)
        .child(form::card(w, Card::Language, language))
        .child(form::card(w, Card::DateTime, clock_rows))
}
