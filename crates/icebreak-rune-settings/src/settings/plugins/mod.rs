//! Settings → Plugins page: installed plugin list, search, safe-mode bulk
//! toggle, installing from an [`address`] or a local `.js`, update-all,
//! powerful capabilities switch, and drill-down into [`detail`].

use icebreak_rune_plugins_ui::WindowPlugins;
mod address;
mod detail;

use icebreak_app_plugins::Action as PluginAction;
use icebreak_app_state::Action;
use icebreak_plugins_ui::page::{Helper, Installed, Request, Status, Tone};
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text, text_input};

use icebreak_rune_kit::{
    look::{Look, type_},
    sheet,
    widgets::{Kind, small_button},
    window::Window,
};

pub(in crate::settings) fn plugins_page(w: &Window) -> El {
    let Some(view) = w.plugins_ui.page.as_ref() else {
        return col()
            .w_full()
            .gap(10.0)
            .child(text(tr("Plugins")).font(type_::HEADING).color(w.look.muted))
            .child(
                text(tr("Loading installed plugins…"))
                    .font(type_::ROW)
                    .color(w.look.secondary),
            );
    };

    if let Some(selected_id) = w.plugins_ui.selected.as_deref()
        && let Some(plugin) = view.installed.iter().find(|p| p.id == selected_id)
    {
        return detail::view(w, plugin);
    }

    let look = &w.look;
    let mut top = sheet::over();

    if let Some(banner) = helper_banner(look, &view.helper) {
        top = top.child(banner);
    }

    let updatable = view.installed.iter().filter(|p| p.update.is_some()).count();
    let mut actions = row().w_full().gap(8.0).items_center();
    // A phone's file picker hands over one file, without the manifest beside
    // it that says what the plugin is.
    if cfg!(not(any(target_os = "android", target_os = "ios"))) {
        actions = actions.child(small_button(
            look,
            "settings/plugins/install-file",
            tr("Install from a file…"),
            Kind::Plain,
            |w| w.pick_plugin_file(),
        ));
    }
    if updatable > 0 {
        actions = actions.child(small_button(
            look,
            "settings/plugins/update-all",
            icebreak_text::i18n::fill(tr("Update all ({})"), &[&updatable]),
            Kind::Plain,
            |w| w.plugin_request(Request::UpdateAll),
        ));
    }
    if !view.all_off.is_empty() {
        actions = actions.child(small_button(
            look,
            "settings/plugins/turn-back-on",
            tr("Turn them back on"),
            Kind::Primary,
            |w| w.plugin_request(Request::TurnBackOn),
        ));
    } else if view.installed.iter().any(|p| p.enabled) {
        actions = actions.child(small_button(
            look,
            "settings/plugins/turn-all-off",
            tr("Turn all off"),
            Kind::Plain,
            |w| w.plugin_request(Request::TurnAllOff),
        ));
    }
    actions = actions.child(el().grow(1.0)).child(small_button(
        look,
        "settings/plugins/refresh",
        tr("Refresh"),
        Kind::Plain,
        |w| w.refresh_plugin_page(),
    ));
    top = top
        .child(address::section(w, &view.find))
        .child(actions)
        .child(
            text_input(&w.plugins_ui.search, type_::ROW)
                .key("settings/plugins/search")
                .label(tr("Search plugins"))
                .placeholder(tr("Search installed plugins…"), look.faint)
                .color(look.text)
                .w_full()
                .h(36.0)
                .align_y(rune::Align::Center)
                .px(10.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.plugins_ui.search),
        );
    let mut out = col().w_full().gap(12.0).child(top);

    let query = w.plugins_ui.search.text.trim();
    let shown: Vec<&Installed> = view
        .installed
        .iter()
        .filter(|p| {
            query.is_empty()
                || super::catalog::contains_ignore_ascii_case(&p.name, query)
                || super::catalog::contains_ignore_ascii_case(&p.id, query)
                || super::catalog::contains_ignore_ascii_case(&p.description, query)
        })
        .collect();

    if shown.is_empty() {
        let empty = if view.installed.is_empty() {
            tr("No plugins installed yet.")
        } else {
            tr("No plugins match your search.")
        };
        out = out.child(
            el().w_full()
                .padding(18.0)
                .radius(8.0)
                .fill(look.raised)
                .child(text(empty).font(type_::ROW).color(look.muted)),
        );
    } else {
        let mut list = col().w_full().gap(8.0);
        for plugin in shown {
            list = list.child(plugin_row(w, plugin));
        }
        out = out.child(list);
    }

    out = out.child(super::form::untitled(vec![super::form::toggle_row(
        w,
        "settings/plugins/powerful",
        tr("Allow powerful plugin capabilities"),
        tr("Plugins can ask to do what Icebreak refuses by default. You're asked the first time."),
        view.advanced.powerful,
        |w| {
            let next = !w
                .plugins_ui
                .page
                .as_ref()
                .is_some_and(|v| v.advanced.powerful);
            w.dispatch(Action::Plugin(PluginAction::SetPowerful(next)));
            w.refresh_plugin_page();
        },
    )]));

    let partly: Vec<&str> = view.advanced.sandbox_partly().collect();
    if view.advanced.sandbox_unavailable && !partly.is_empty() {
        out = out.child(
            text(icebreak_text::i18n::fill(
                tr("Only part of the system's sandbox is on here: {}."),
                &[&partly.join("; ")],
            ))
            .font(type_::SMALL)
            .color(look.muted)
            .w_full()
            .wrap(),
        );
    } else if view.advanced.sandbox_unavailable {
        out = out.child(
            text(tr(
                "OS sandbox is unavailable here; plugins run under QuickJS isolation only.",
            ))
            .font(type_::SMALL)
            .color(look.danger)
            .w_full()
            .wrap(),
        );
    }

    out
}

fn helper_banner(look: &Look, helper: &Helper) -> Option<El> {
    let (label, color) = match helper {
        Helper::Stopped => return None,
        Helper::Running {
            memory: Some(bytes),
        } => {
            let mib = (*bytes as f64) / (1024.0 * 1024.0);
            (
                icebreak_text::i18n::fill(
                    tr("Plugin helper running · {} MiB"),
                    &[&format!("{mib:.1}")],
                ),
                look.secondary,
            )
        }
        Helper::Running { memory: None } => {
            (tr("Plugin helper running").to_owned(), look.secondary)
        }
        Helper::Missing => (
            tr("The icebreak-plugins helper binary wasn't found beside Icebreak.").to_owned(),
            look.danger,
        ),
        Helper::Crashed => (
            tr("The plugin helper crashed repeatedly; plugins stay off until restart.").to_owned(),
            look.danger,
        ),
    };
    Some(
        el().w_full()
            .px(12.0)
            .py(8.0)
            .radius(8.0)
            .fill(look.raised)
            .border(1.0, look.line)
            .child(text(label).font(type_::SMALL).color(color).w_full().wrap()),
    )
}

pub(super) fn status_color(look: &Look, status: &Status) -> rune::Color {
    match status.tone() {
        Tone::Success => icebreak_rune_kit::look::rgb(0x43b581),
        Tone::Danger => look.danger,
        Tone::Muted | Tone::Warning | Tone::Normal | Tone::Strong => look.muted,
    }
}

fn plugin_row(w: &Window, plugin: &Installed) -> El {
    let look = &w.look;
    let id_open = plugin.id.clone();
    let id_toggle = plugin.id.clone();
    let enabled = plugin.enabled;
    let status = plugin.status.text();
    let status_col = status_color(look, &plugin.status);

    let mut header = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text(&plugin.name)
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        )
        .child(
            text(format!("v{}", plugin.version))
                .font(type_::SMALL)
                .color(look.muted),
        )
        .child(text(status).font(type_::SMALL).color(status_col));
    if plugin.update.is_some() {
        header = header.child(
            el().px(6.0)
                .py(2.0)
                .radius(6.0)
                .fill(look.accent)
                .child(text(tr("Update")).font(type_::SMALL).color(look.on_accent)),
        );
    }

    let mut info = col().grow(1.0).min_w(0.0).gap(3.0).child(header);
    info = info.child(networks(w, plugin));
    if !plugin.description.is_empty() {
        info = info.child(
            text(&plugin.description)
                .font(type_::SMALL)
                .color(look.secondary)
                .w_full()
                .wrap(),
        );
    }

    row()
        .key(format!("settings/plugins/row/{}", plugin.id))
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .fill(look.raised)
        .hover(look.hover)
        .child(info.on_press(move |w: &mut Window| {
            w.plugins_ui.selected = Some(id_open.clone());
            w.plugins_ui.delete_confirm = None;
        }))
        .child(small_button(
            look,
            format!("settings/plugins/toggle/{}", plugin.id),
            if enabled { tr("On") } else { tr("Off") },
            if enabled { Kind::Primary } else { Kind::Plain },
            move |w| {
                w.plugin_request(Request::SetEnabled {
                    plugin: id_toggle.clone(),
                    enabled: !enabled,
                });
            },
        ))
}

fn networks(w: &Window, plugin: &Installed) -> El {
    let (label, color) = if let Some(ids) = &plugin.networks {
        let state = w.client.state();
        let available = state.accounts.iter().any(|account| {
            (account.linked || account.user.is_some())
                && ids.iter().any(|id| id == account.network.info().id)
        });
        let names = ids.join(", ");
        if available {
            (
                icebreak_text::i18n::fill(tr("Networks · {}"), &[&names]),
                w.look.secondary,
            )
        } else {
            (
                icebreak_text::i18n::fill(tr("Unavailable · No linked account for {}"), &[&names]),
                w.look.muted,
            )
        }
    } else {
        (tr("All networks").to_owned(), w.look.secondary)
    };
    text(label)
        .key(format!("settings/plugins/networks/{}", plugin.id))
        .font(type_::SMALL)
        .color(color)
        .w_full()
        .wrap()
}
