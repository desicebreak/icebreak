//! Plugin detail view inside Settings → Plugins: lifecycle buttons,
//! capabilities/host grants, per-place scopes, settings form, and logs.

use crate::plugins::WindowPlugins;
use icebreak_core::{
    application::{Action, plugins::Action as PluginAction},
    i18n::tr,
    plugins::{
        page::{Installed, Origin, Permission, Request},
        settings::{Edit, Input as SettingInput, Kind as SettingKind, Setting, Value},
    },
};
use icebreak_plugin_api::PluginId;
use rune::{El, col, el, row, text, text_input};

use super::status_color;
use crate::{
    look::{Look, type_},
    view::kit::{Kind, line, small_button},
    window::Window,
};

pub(super) fn view(w: &Window, plugin: &Installed) -> El {
    let look = &w.look;
    let id = plugin.id.clone();
    let id_toggle = id.clone();
    let id_restart = id.clone();
    let id_update = id.clone();
    let id_rollback = id.clone();
    let id_uninstall = id.clone();
    let enabled = plugin.enabled;
    let confirming_delete = w.plugins_ui.delete_confirm.as_deref() == Some(plugin.id.as_str());

    let mut out = col().w_full().gap(12.0);
    out = out.child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(small_button(
                look,
                "settings/plugins/back",
                "← Plugins",
                Kind::Plain,
                |w| {
                    w.plugins_ui.selected = None;
                    w.plugins_ui.delete_confirm = None;
                },
            ))
            .child(el().grow(1.0))
            .child(small_button(
                look,
                "settings/plugins/detail-toggle",
                if enabled { tr("Disable") } else { tr("Enable") },
                if enabled { Kind::Primary } else { Kind::Plain },
                move |w| {
                    w.plugin_request(Request::SetEnabled {
                        plugin: id_toggle.clone(),
                        enabled: !enabled,
                    });
                },
            )),
    );

    let origin_label = match plugin.origin {
        Origin::Marketplace => "Marketplace",
        Origin::Url => "Git URL",
        Origin::Folder => "Local folder",
    };
    out = out.child(
        col()
            .w_full()
            .gap(4.0)
            .child(
                row()
                    .gap(8.0)
                    .items_center()
                    .child(text(&plugin.name).font(type_::TITLE).color(look.text))
                    .child(
                        text(format!("v{}", plugin.version))
                            .font(type_::SMALL)
                            .color(look.muted),
                    )
                    .child(
                        text(plugin.status.text())
                            .font(type_::SMALL)
                            .color(status_color(look, &plugin.status)),
                    ),
            )
            .child(
                text(format!("{} · {origin_label}", plugin.id))
                    .font(type_::SMALL)
                    .color(look.muted),
            ),
    );
    if !plugin.description.is_empty() {
        out = out.child(
            text(&plugin.description)
                .font(type_::ROW)
                .color(look.secondary)
                .w_full()
                .wrap(),
        );
    }

    let mut lifecycle = row().w_full().gap(8.0).items_center();
    lifecycle = lifecycle.child(small_button(
        look,
        "settings/plugins/restart",
        tr("Restart"),
        Kind::Plain,
        move |w| {
            w.plugin_request(Request::Restart {
                plugin: id_restart.clone(),
            });
        },
    ));
    if plugin.update.is_some() {
        lifecycle = lifecycle.child(small_button(
            look,
            "settings/plugins/update",
            tr("Update"),
            Kind::Primary,
            move |w| {
                w.plugin_request(Request::Update {
                    plugin: id_update.clone(),
                });
            },
        ));
    }
    if plugin.previous.is_some() {
        lifecycle = lifecycle.child(small_button(
            look,
            "settings/plugins/rollback",
            tr("Roll back"),
            Kind::Plain,
            move |w| {
                w.plugin_request(Request::RollBack {
                    plugin: id_rollback.clone(),
                });
            },
        ));
    }
    lifecycle = lifecycle.child(el().grow(1.0));
    if confirming_delete {
        let id_keep = id.clone();
        let id_wipe = id;
        lifecycle = lifecycle
            .child(small_button(
                look,
                "settings/plugins/uninstall-cancel",
                tr("Cancel"),
                Kind::Plain,
                |w| w.plugins_ui.delete_confirm = None,
            ))
            .child(small_button(
                look,
                "settings/plugins/uninstall-keep-data",
                tr("Remove (keep data)"),
                Kind::Danger,
                move |w| {
                    w.plugins_ui.delete_confirm = None;
                    w.plugins_ui.selected = None;
                    w.plugin_request(Request::Uninstall {
                        plugin: id_keep.clone(),
                        delete_data: false,
                    });
                },
            ))
            .child(small_button(
                look,
                "settings/plugins/uninstall-wipe-data",
                tr("Remove & delete data"),
                Kind::Danger,
                move |w| {
                    w.plugins_ui.delete_confirm = None;
                    w.plugins_ui.selected = None;
                    w.plugin_request(Request::Uninstall {
                        plugin: id_wipe.clone(),
                        delete_data: true,
                    });
                },
            ));
    } else {
        lifecycle = lifecycle.child(small_button(
            look,
            "settings/plugins/uninstall",
            tr("Uninstall"),
            Kind::Danger,
            move |w| w.plugins_ui.delete_confirm = Some(id_uninstall.clone()),
        ));
    }
    out = out.child(lifecycle).child(line(look));

    // Scope section
    out = out.child(scope_section(w, plugin));

    // Plugin's custom SettingsPage slot
    if let Some(custom) = crate::plugins::slots::settings_page(w, &plugin.id) {
        out = out.child(line(look)).child(custom);
    }

    // Settings form section
    if let Some(refused) = &plugin.settings_refused {
        out = out.child(
            text(format!("Settings couldn't be loaded: {refused}"))
                .font(type_::SMALL)
                .color(look.danger)
                .w_full()
                .wrap(),
        );
    } else if !plugin.settings.schema.settings.is_empty() {
        out = out.child(line(look)).child(settings_section(w, plugin));
    }

    // Permissions & host grants
    if !plugin.capabilities.is_empty() || !plugin.grants.is_empty() {
        out = out
            .child(line(look))
            .child(permissions_section(look, plugin));
    }

    // Recent log lines
    if !plugin.log.is_empty() {
        out = out.child(line(look)).child(log_section(look, plugin));
    }

    out
}

fn scope_section(w: &Window, plugin: &Installed) -> El {
    let look = &w.look;
    let id = plugin.id.clone();
    let only = plugin.scope.only;
    let dms_on = plugin.scope.dms;
    let mut section = col().w_full().gap(6.0).child(
        text(tr("Where it runs"))
            .font(type_::HEADING)
            .color(look.muted),
    );

    if let Ok(pid) = PluginId::parse(&id) {
        let p_only = pid.clone();
        let p_dms = pid;
        section = section.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(small_button(
                    look,
                    "settings/plugins/scope-mode",
                    if only {
                        tr("Only listed places")
                    } else {
                        tr("Everywhere except listed")
                    },
                    Kind::Plain,
                    move |w| {
                        w.dispatch(Action::Plugin(PluginAction::SetScopeOnly {
                            plugin: p_only.clone(),
                            only: !only,
                        }));
                        w.refresh_plugin_page();
                    },
                ))
                .child(small_button(
                    look,
                    "settings/plugins/scope-dms",
                    if dms_on {
                        tr("DMs: listed")
                    } else {
                        tr("DMs: not listed")
                    },
                    if dms_on { Kind::Primary } else { Kind::Plain },
                    move |w| {
                        w.dispatch(Action::Plugin(PluginAction::SetPlaceOn {
                            plugin: p_dms.clone(),
                            place: "dms".to_owned(),
                            on: !dms_on,
                        }));
                        w.refresh_plugin_page();
                    },
                )),
        );
    }
    section
}

fn settings_section(w: &Window, plugin: &Installed) -> El {
    let look = &w.look;
    let mut section = col().w_full().gap(8.0).child(
        text(tr("Plugin Settings"))
            .font(type_::HEADING)
            .color(look.muted),
    );
    let states = plugin.settings.schema.states(&plugin.settings.values);
    for (setting, state) in plugin.settings.schema.settings.iter().zip(states) {
        if setting.hidden || !state.shown {
            continue;
        }
        section = section.child(render_setting(w, plugin, setting, state.enabled));
    }
    section
}

fn render_setting(w: &Window, plugin: &Installed, setting: &Setting, enabled: bool) -> El {
    let look = &w.look;
    let key = setting.key.clone();
    let plugin_id = plugin.id.clone();
    let value = plugin.settings.values.get(&key);

    if matches!(setting.kind, SettingKind::Heading) {
        let mut hdr = col()
            .w_full()
            .gap(2.0)
            .child(text(&setting.label).font(type_::HEADING).color(look.text));
        if !setting.description.is_empty() {
            hdr = hdr.child(
                text(&setting.description)
                    .font(type_::SMALL)
                    .color(look.muted)
                    .wrap(),
            );
        }
        return hdr;
    }

    let mut info = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(&setting.label)
            .font(type_::ROW)
            .color(if enabled { look.text } else { look.muted }),
    );
    if !setting.description.is_empty() {
        info = info.child(
            text(&setting.description)
                .font(type_::SMALL)
                .color(look.muted)
                .wrap(),
        );
    }

    let control =
        match &setting.kind {
            SettingKind::Bool { default } => {
                let on = match value {
                    Some(Value::Bool(b)) => *b,
                    _ => *default,
                };
                small_button(
                    look,
                    format!("settings/plugins/s/{plugin_id}/{key}"),
                    if on { tr("On") } else { tr("Off") },
                    if on { Kind::Primary } else { Kind::Plain },
                    move |w| {
                        if enabled {
                            w.plugin_request(Request::Setting {
                                plugin: plugin_id.clone(),
                                edit: Edit::Set {
                                    key: key.clone(),
                                    value: SettingInput::Bool(!on),
                                },
                            });
                        }
                    },
                )
            }
            SettingKind::Select { options, default } => {
                let current = match value {
                    Some(Value::Text(s)) => s.as_str(),
                    _ => default.as_str(),
                };
                let mut choices = row().gap(4.0).items_center();
                for opt in options {
                    let active = current == opt.value;
                    let p = plugin_id.clone();
                    let k = key.clone();
                    let v = opt.value.clone();
                    choices = choices.child(small_button(
                        look,
                        format!("settings/plugins/s/{plugin_id}/{key}/{}", opt.value),
                        &opt.label,
                        if active { Kind::Primary } else { Kind::Plain },
                        move |w| {
                            if enabled {
                                w.plugin_request(Request::Setting {
                                    plugin: p.clone(),
                                    edit: Edit::Set {
                                        key: k.clone(),
                                        value: SettingInput::Text(v.clone()),
                                    },
                                });
                            }
                        },
                    ));
                }
                choices
            }
            SettingKind::Widget => {
                if let Some(tree) = plugin.settings.widgets.get(&key) {
                    return col().w_full().gap(6.0).child(info).child(
                        crate::plugins::tree::render(
                            w,
                            &plugin_id,
                            icebreak_core::plugins::slots::Slot::SettingsPage,
                            tree,
                        ),
                    );
                }
                text(tr("(empty)")).font(type_::SMALL).color(look.muted)
            }
            SettingKind::String(_)
            | SettingKind::Colour { .. }
            | SettingKind::Number(_)
            | SettingKind::Integer { .. }
            | SettingKind::Slider(_) => {
                let current = match value {
                    Some(Value::Text(s)) => s.clone(),
                    Some(Value::Number(n)) => format!("{n}"),
                    Some(Value::Integer(n)) => format!("{n}"),
                    _ => String::new(),
                };
                let edit_key = format!("{plugin_id}/{key}");
                let edit = w
                    .plugins_ui
                    .inputs
                    .get(&edit_key)
                    .unwrap_or(&w.plugins_ui.empty_input);
                let k_edit = edit_key.clone();
                let k_apply = edit_key;
                let p_apply = plugin_id.clone();
                let s_key = key.clone();
                row()
                    .gap(6.0)
                    .items_center()
                    .child(
                        text_input(edit, type_::SMALL)
                            .key(format!("settings/plugins/in/{plugin_id}/{key}"))
                            .placeholder(current.clone(), look.faint)
                            .w(180.0)
                            .h(30.0)
                            .px(8.0)
                            .radius(6.0)
                            .color(look.text)
                            .fill(look.field)
                            .on_edit(move |w: &mut Window| {
                                w.plugins_ui
                                    .inputs
                                    .entry(k_edit.clone())
                                    .or_insert_with(|| rune::TextEdit::new(&current))
                            }),
                    )
                    .child(small_button(
                        look,
                        format!("settings/plugins/apply/{plugin_id}/{key}"),
                        tr("Apply"),
                        Kind::Plain,
                        move |w| {
                            if enabled
                                && let Some(text) =
                                    w.plugins_ui.inputs.get(&k_apply).map(|e| e.text.clone())
                            {
                                w.plugin_request(Request::Setting {
                                    plugin: p_apply.clone(),
                                    edit: Edit::Set {
                                        key: s_key.clone(),
                                        value: SettingInput::Text(text),
                                    },
                                });
                            }
                        },
                    ))
            }
            SettingKind::List { .. } | SettingKind::Pick { .. } | SettingKind::Heading => {
                text(tr("Managed via plugin"))
                    .font(type_::SMALL)
                    .color(look.muted)
            }
        };

    row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(10.0)
        .items_center()
        .radius(6.0)
        .fill(look.raised)
        .child(info)
        .child(control)
}

fn permissions_section(look: &Look, plugin: &Installed) -> El {
    let mut section = col().w_full().gap(6.0).child(
        text(tr("Permissions"))
            .font(type_::HEADING)
            .color(look.muted),
    );
    for cap in &plugin.capabilities {
        let p = plugin.id.clone();
        let c = cap.clone();
        section = section.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(text(cap).font(type_::SMALL).color(look.text).grow(1.0))
                .child(small_button(
                    look,
                    format!("settings/plugins/revoke-cap/{}/{cap}", plugin.id),
                    tr("Revoke"),
                    Kind::Plain,
                    move |w| {
                        w.plugin_request(Request::Revoke {
                            plugin: p.clone(),
                            permission: Permission::Capability(c.clone()),
                        });
                    },
                )),
        );
    }
    for grant in &plugin.grants {
        let p = plugin.id.clone();
        let h = grant.host.clone();
        let state = if grant.allowed { "Allowed" } else { "Denied" };
        section = section.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    text(format!("{} · {state}", grant.host))
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .grow(1.0),
                )
                .child(small_button(
                    look,
                    format!("settings/plugins/revoke-host/{}/{}", plugin.id, grant.host),
                    tr("Revoke"),
                    Kind::Plain,
                    move |w| {
                        w.plugin_request(Request::Revoke {
                            plugin: p.clone(),
                            permission: Permission::Host(h.clone()),
                        });
                    },
                )),
        );
    }
    section
}

fn log_section(look: &Look, plugin: &Installed) -> El {
    let mut section = col().w_full().gap(4.0).child(
        text(tr("Recent Log"))
            .font(type_::HEADING)
            .color(look.muted),
    );
    for entry in plugin.log.iter().rev().take(20) {
        section = section.child(
            text(format!("{}  {}", entry.at, entry.text))
                .font(type_::SMALL)
                .color(if entry.error { look.danger } else { look.muted })
                .w_full()
                .wrap(),
        );
    }
    section
}
