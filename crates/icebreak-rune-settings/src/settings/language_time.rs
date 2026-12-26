//! Language & Time: the app's language, and the formats used to show dates
//! and times, kept in `layout.toml` and handed
//! to the core's clock.

use icebreak_text::{
    clock::{self, DateFormat},
    i18n::{Language, later, tr},
};
use rune::{El, col};

use super::{
    catalog::{Card, Key},
    desktop::flag_switch,
    dropdown, form,
};
use icebreak_rune_kit::{prefs::Prefs, window::Window};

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
    let current = w.prefs.interface_language.as_deref();
    let mut choices = vec![(None, "default", tr("System language"))];
    choices.extend(Language::offered().map(|lang| (Some(lang), lang.code(), lang.name())));
    let chosen = choices
        .iter()
        .position(|(lang, ..)| current == lang.map(|lang| lang.code()));
    let items = choices.iter().map(|(_, code, name)| dropdown::Item {
        key: format!("settings/lang/{code}"),
        name,
    });
    let picks: Vec<Option<Language>> = choices.iter().map(|(lang, ..)| *lang).collect();
    let languages = dropdown::view(
        w,
        "settings/lang",
        "language",
        items,
        chosen,
        tr("System language"),
        move |w, at, _| {
            w.prefs.set_language(picks[at]);
            apply_clock(&w.prefs);
        },
    );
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
            Some(form::choice_wide(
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
