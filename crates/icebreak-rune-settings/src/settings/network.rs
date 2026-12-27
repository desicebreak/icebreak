//! Networks: what each network lets the person set (`Network::settings`),
//! drawn as its specs say and kept under `networks.<id>.<key>` in the
//! preferences. A value goes to the network as it is changed, which says
//! why when it can't use it.

use icebreak_app_state::state::network_taps;
use icebreak_model::network::Network;
use icebreak_protocol::backend::{SettingKind, SettingSpec, SettingValue};
use icebreak_text::i18n::tr;
use rune::{Align, El, TextEdit, col, row, text_input};

use super::form;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

/// One card for each network that has settings.
pub(super) fn page(w: &Window) -> El {
    let taps = network_taps();
    let mut page = col().w_full().gap(16.0);
    for info in taps.networks {
        let network = Network::of_info(info);
        let rows = (taps.settings)(network)
            .iter()
            .map(|spec| setting(w, network, spec))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            continue;
        }
        page = page.child(form::titled(w, info.name, rows));
    }
    page
}

/// What the page and the network's errors call one setting.
fn id(network: Network, spec: &SettingSpec) -> String {
    format!("{}.{}", network.info().id, spec.key)
}

fn setting(w: &Window, network: Network, spec: &'static SettingSpec) -> El {
    let id = id(network, spec);
    let key = format!("settings/network/{id}");
    let value = w.prefs.network_setting(network, spec);
    let (label, help) = (tr(spec.label), tr(spec.help));
    let mut out = col().w_full();
    match (&spec.kind, &value) {
        (SettingKind::Toggle { .. }, SettingValue::Toggle(on)) => {
            let on = *on;
            out = out.child(
                form::line_row(w, &key, label, help, Some(form::pill(w, on)))
                    .role("button")
                    .label(label)
                    .focusable(true)
                    .hover(w.look.hover)
                    .on_press(move |w: &mut Window| {
                        set(w, network, spec, SettingValue::Toggle(!on));
                    }),
            );
        }
        (SettingKind::Choice { options, .. }, SettingValue::Choice(at)) => {
            let names: Vec<&str> = options.iter().map(|option| tr(option)).collect();
            let pick = form::choice(w, &key, &names, Some(*at), move |w, at| {
                set(w, network, spec, SettingValue::Choice(at));
            });
            out = out.child(form::line_row(w, &key, label, help, Some(pick)));
        }
        (SettingKind::Text { placeholder }, SettingValue::Text(saved)) => {
            out = out
                .child(form::line_row(w, &key, label, help, None))
                .child(field(w, network, spec, placeholder, saved));
        }
        _ => {}
    }
    if let Some(error) = w.areas.settings.network_errors.get(&id) {
        out = out.child(form::warning(w, error.as_str()));
    }
    if w.prefs.network_setting_needs_restart(network, spec) {
        out = out.child(super::advanced::restart_row(
            w,
            tr("This takes effect when Icebreak starts again."),
        ));
    }
    out
}

/// A line of text with Apply, which Enter presses too.
fn field(
    w: &Window,
    network: Network,
    spec: &'static SettingSpec,
    placeholder: &str,
    saved: &str,
) -> El {
    let look = &w.look;
    let id = id(network, spec);
    let key = format!("settings/network/{id}");
    let shown;
    let edit = match w.areas.settings.network_edits.get(&id) {
        Some(edit) => edit,
        None => {
            shown = TextEdit::new(saved);
            &shown
        }
    };
    let find = id.clone();
    let input = text_input(edit, type_::ROW)
        .key(format!("{key}/input"))
        .label(tr(spec.label))
        .placeholder(placeholder, look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .grow(1.0)
        .h(36.0)
        .px(10.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(move |w: &mut Window| {
            let saved = match w.prefs.network_setting(network, spec) {
                SettingValue::Text(saved) => saved,
                _ => String::new(),
            };
            w.areas
                .settings
                .network_edits
                .entry(find.clone())
                .or_insert_with(|| TextEdit::new(&saved))
        })
        .on_submit(move |w: &mut Window, _| apply_text(w, network, spec));
    row()
        .w_full()
        .gap(8.0)
        .px(12.0)
        .pb(10.0)
        .items_center()
        .child(input)
        .child(small_button(
            look,
            format!("{key}/apply"),
            tr("Apply"),
            Kind::Plain,
            move |w| apply_text(w, network, spec),
        ))
}

/// Sets a text setting to what its field says.
fn apply_text(w: &mut Window, network: Network, spec: &'static SettingSpec) {
    let id = id(network, spec);
    if let Some(edit) = w.areas.settings.network_edits.get(&id) {
        let text = edit.text.trim().to_owned();
        set(w, network, spec, SettingValue::Text(text));
    }
}

/// Gives the network the value; it's kept once the network takes it.
fn set(w: &mut Window, network: Network, spec: &'static SettingSpec, value: SettingValue) {
    let id = id(network, spec);
    match (network_taps().apply_setting)(network, spec.key, &value) {
        Ok(()) => {
            w.prefs.set_network_setting(network, spec.key, &value);
            w.areas.settings.network_errors.remove(&id);
        }
        Err(error) => {
            w.areas.settings.network_errors.insert(id, error);
        }
    }
}
