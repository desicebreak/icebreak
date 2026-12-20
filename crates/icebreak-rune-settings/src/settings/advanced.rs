//! Advanced: the GPU for drawing, Developer Mode, Discord links, how much
//! the log takes, and the log itself.

use crate::areas::settings::settings::desktop::WindowSettingsDesktop;
use icebreak_core::{
    i18n::{self, tr},
    logging::{self, LogLevel},
};
use rune::{El, ScrollSpec, Tx, col, row, text};

use super::{
    catalog::{Card, Key},
    form,
};
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

const LEVELS: [LogLevel; 3] = [LogLevel::Info, LogLevel::Error, LogLevel::Off];

/// Reads the log again, as Advanced opens.
pub(super) fn read_logs(w: &mut Window) {
    w.areas.settings.logs = Some(
        logging::recent(w.client.root())
            .map_err(|error| i18n::fill(tr("Could not read the log: {}"), &[&error])),
    );
}

pub(super) fn page(w: &Window) -> El {
    let gpu_setting = !w.prefs.software_rendering;
    let mut render = vec![form::switch(
        w,
        "settings/gpu-rendering",
        Key::GpuRendering,
        gpu_setting,
        |w| {
            let software = !w.prefs.software_rendering;
            w.prefs.set_software_rendering(software);
        },
    )];
    if gpu_setting == w.gpu {
        render.push(form::note(
            w,
            if w.gpu {
                tr("Icebreak draws with the GPU, and with the CPU if no GPU starts.")
            } else {
                tr("Icebreak draws with the CPU.")
            },
        ));
    } else {
        render.push(restart_row(
            w,
            if gpu_setting {
                tr("Icebreak switches to the GPU when it restarts. Restarting leaves any call.")
            } else {
                tr("Icebreak switches to the processor when it restarts. Restarting leaves any call.")
            },
        ));
    }
    col()
        .w_full()
        .gap(16.0)
        .child(form::card(w, Card::Performance, render))
        .child(form::card(w, Card::Developer, developer(w)))
        .child(log_card(w))
        .child(
            text(format!("Icebreak (Rune) v{}", env!("CARGO_PKG_VERSION")))
                .font(type_::SMALL)
                .color(w.look.muted),
        )
}

/// What a change takes effect at, with Restart Icebreak beside it.
pub(super) fn restart_row(w: &Window, words: &str) -> El {
    let look = &w.look;
    row()
        .w_full()
        .gap(10.0)
        .px(12.0)
        .items_center()
        .child(
            text(words)
                .font(type_::SMALL)
                .color(look.text)
                .grow(1.0)
                .wrap(),
        )
        .child(
            small_button(
                look,
                "settings/restart",
                tr("Restart Icebreak"),
                Kind::Plain,
                |_| {},
            )
            .on_press(|w: &mut Window, tx: &mut Tx| {
                crate::areas::settings::updates::exit_for(
                    crate::areas::settings::updates::Exit::Restart,
                );
                w.around.quit();
                tx.quit();
            }),
        )
}

fn developer(w: &Window) -> Vec<El> {
    let mut rows = vec![form::switch(
        w,
        "settings/developer-mode",
        Key::DeveloperMode,
        w.prefs.developer_mode,
        |w| {
            let next = !w.prefs.developer_mode;
            w.prefs.set_developer_mode(next);
        },
    )];
    if let Some(on) = w.settings.platform.discord_links {
        rows.push(form::switch(
            w,
            "settings/discord-links",
            Key::DiscordLinks,
            on,
            |w| {
                let on = w.settings.platform.discord_links == Some(true);
                w.set_discord_links(!on);
            },
        ));
    }
    let level = w
        .prefs
        .get::<LogLevel>("log_level")
        .unwrap_or_else(logging::desktop_level);
    let labels: Vec<&str> = LEVELS.iter().map(|level| tr(level.label())).collect();
    rows.push(form::setting(
        w,
        "settings/log-level",
        Key::LogLevel,
        Some(form::choice(
            w,
            "settings/log-level",
            &labels,
            LEVELS.iter().position(|choice| *choice == level),
            |w, at| {
                let level = LEVELS[at];
                logging::set_desktop_level(level);
                w.prefs.put("log_level", &level);
            },
        )),
    ));
    rows
}

/// The log, with Copy and Clear at its title's end.
fn log_card(w: &Window) -> El {
    let look = &w.look;
    let Some(logs) = w.areas.settings.logs.as_ref() else {
        return col();
    };
    let empty = matches!(logs, Ok(logs) if logs.is_empty());
    let mut head = row().w_full().gap(6.0).items_center().child(
        text(tr("Log"))
            .font(type_::HEADING)
            .color(look.muted)
            .grow(1.0),
    );
    if matches!(logs, Ok(logs) if !logs.is_empty()) {
        head = head.child(
            small_button(look, "settings/log/copy", tr("Copy"), Kind::Plain, |_| {}).on_press(
                |w: &mut Window, tx: &mut Tx| {
                    if let Some(Ok(logs)) = &w.areas.settings.logs {
                        tx.copy(logs.clone());
                    }
                },
            ),
        );
    }
    if !empty {
        head = head.child(small_button(
            look,
            "settings/log/clear",
            tr("Clear"),
            Kind::Danger,
            |w| {
                w.areas.settings.logs = Some(
                    logging::clear(w.client.root())
                        .map(|()| String::new())
                        .map_err(|error| i18n::fill(tr("Could not clear the log: {}"), &[&error])),
                );
            },
        ));
    }
    let body = match logs {
        Ok(logs) if logs.is_empty() => form::note(w, tr("The log is empty.")),
        Ok(logs) => {
            let mut lines = col().w_full().gap(1.0);
            for line in logs.lines() {
                let mut fields = line.split_ascii_whitespace();
                let level = fields
                    .next()
                    .filter(|time| time.contains('T') && time.ends_with('Z'))
                    .and_then(|_| fields.next());
                let ink = match level {
                    Some("ERROR") => look.danger,
                    Some("WARN") => look.accent,
                    Some("INFO") => look.secondary,
                    Some("DEBUG" | "TRACE") => look.muted,
                    _ => look.text,
                };
                lines = lines.child(text(line).font(type_::SMALL).color(ink).w_full().wrap());
            }
            col()
                .key("settings/log")
                .w_full()
                .h(240.0)
                .padding(8.0)
                .radius(8.0)
                .fill(look.raised)
                .scroll(ScrollSpec { stick_bottom: true })
                .child(lines)
        }
        Err(error) => form::warning(w, error.as_str()),
    };
    col().w_full().gap(6.0).child(head).child(body)
}
