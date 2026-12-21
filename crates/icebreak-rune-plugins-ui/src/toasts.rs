//! Plugin floating toast cards (`Slot::Toast`), rate-limit warning, agent
//! indicator, recording bar, and activity notice.

use icebreak_app_plugins::Action as PluginAction;
use icebreak_app_state::{Action, OverlayAction};
use icebreak_plugins_ui::{Input, slots::Slot};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

const MAX_VISIBLE: usize = 3;

pub fn has_visible(w: &Window) -> bool {
    let Some(slots) = w.client.state().plugin_slots.as_deref() else {
        return false;
    };
    slots.drawn(Slot::Toast).any(|drawn| {
        let key = toast_key(slots, drawn);
        !w.plugins_ui.dismissed_toasts.contains(&key)
    })
}

fn toast_key(
    slots: &icebreak_plugins_ui::slots::Slots,
    drawn: &icebreak_plugins_ui::slots::Drawn,
) -> String {
    let plugin = slots
        .names()
        .get(drawn.plugin)
        .map_or("plugin", |p| p.id.as_str());
    let title = drawn.tree.toast.as_ref().map_or("", |t| t.title.as_str());
    let first_text = drawn
        .tree
        .rows
        .first()
        .and_then(|r| r.cells.first())
        .map_or("", |c| c.text.as_str());
    format!("{plugin}:{title}:{first_text}")
}

pub fn status_bars(w: &Window) -> Option<El> {
    let state = w.client.state();
    let look = &w.look;
    let mut bars = col().w(340.0).gap(6.0);
    let mut any = false;

    if let Some(rec) = &state.plugin_recording {
        any = true;
        bars = bars.child(
            row()
                .key("plugin-recording")
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(8.0)
                .items_center()
                .radius(8.0)
                .fill(look.danger)
                .child(
                    text(format!("{} is recording the microphone", rec.by))
                        .font(type_::SMALL)
                        .color(look.on_accent)
                        .grow(1.0)
                        .wrap(),
                )
                .child(small_button(
                    look,
                    "plugin-recording/stop",
                    tr("Stop"),
                    Kind::Plain,
                    |w| w.dispatch(Action::Plugin(PluginAction::StopRecording)),
                )),
        );
    }

    if let Some(agent) = &state.plugin_agent {
        any = true;
        let plugin = agent.plugin.clone();
        bars = bars.child(
            row()
                .key("plugin-agent")
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(8.0)
                .items_center()
                .radius(8.0)
                .fill(look.raised)
                .border(1.0, look.line)
                .child(
                    text(format!("{} is sending messages as an agent", agent.name))
                        .font(type_::SMALL)
                        .color(look.text)
                        .grow(1.0)
                        .wrap(),
                )
                .child(small_button(
                    look,
                    "plugin-agent/stop",
                    tr("Stop"),
                    Kind::Danger,
                    move |w| w.dispatch(Action::Plugin(PluginAction::StopAgent(plugin.clone()))),
                )),
        );
    }

    if let Some(rate) = &state.plugin_rate_warning {
        any = true;
        bars = bars.child(
            row()
                .key("plugin-rate-warning")
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(8.0)
                .items_center()
                .radius(8.0)
                .fill(look.raised)
                .border(1.0, look.danger)
                .child(
                    text(&rate.words)
                        .font(type_::SMALL)
                        .color(look.text)
                        .grow(1.0)
                        .wrap(),
                )
                .child(icons::icon_button(
                    look,
                    "plugin-rate-warning/dismiss",
                    &icons::X,
                    tr("Close"),
                    Kind::Plain,
                    |w| w.dispatch(Action::Plugin(PluginAction::DismissRateWarning)),
                )),
        );
    }

    if let Some(activity) = &state.plugin_activity {
        any = true;
        bars = bars.child(
            row()
                .key("plugin-activity")
                .w_full()
                .px(12.0)
                .py(6.0)
                .gap(8.0)
                .items_center()
                .radius(8.0)
                .fill(look.raised)
                .border(1.0, look.line)
                .child(
                    text(format!("{} set activity: {}", activity.by, activity.name))
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .grow(1.0)
                        .wrap(),
                ),
        );
    }

    any.then(|| {
        col()
            .absolute(0.0, 0.0)
            .w_full()
            .padding(12.0)
            .items_end()
            .child(bars)
    })
}

pub fn layer(w: &Window) -> Option<El> {
    let slots = w.client.state().plugin_slots.as_deref()?;
    let look = &w.look;
    let visible: Vec<_> = slots
        .drawn(Slot::Toast)
        .filter(|drawn| {
            let key = toast_key(slots, drawn);
            !w.plugins_ui.dismissed_toasts.contains(&key)
        })
        .collect();
    if visible.is_empty() {
        return None;
    }

    let limit = if w.plugins_ui.toasts_expanded {
        visible.len()
    } else {
        MAX_VISIBLE
    };
    let hidden = visible.len().saturating_sub(limit);
    let mut stack = col().w(340.0).gap(8.0);

    for drawn in visible.iter().take(limit) {
        let key = toast_key(slots, drawn);
        let key_dismiss = key.clone();
        let plugin_id = slots
            .names()
            .get(drawn.plugin)
            .map_or_else(String::new, |p| p.id.clone());
        let title = drawn
            .tree
            .toast
            .as_ref()
            .map(|t| t.title.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| slots.names().get(drawn.plugin).map(|p| p.name.as_str()))
            .unwrap_or("Plugin");
        let click = drawn.tree.click.clone();
        let plugin_click = plugin_id.clone();

        let subject = drawn.tree.subject.clone();
        let subject_close = subject.clone();
        let subject_click = subject;
        let mut card_body = col().w_full().gap(4.0).child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(text(title).font(type_::HEADING).color(look.text).grow(1.0))
                .child(icons::icon_button(
                    look,
                    format!("plugin-toast/close/{key}"),
                    &icons::X,
                    tr("Close"),
                    Kind::Plain,
                    move |w| {
                        w.plugins_ui.dismissed_toasts.insert(key_dismiss.clone());
                        w.dispatch(Action::Overlay(OverlayAction::PluginInput(
                            Input::Dismissed {
                                plugin: plugin_id.clone(),
                                slot: Slot::Toast,
                                toast: subject_close.clone(),
                            },
                        )));
                    },
                )),
        );
        if let Some(card) = &drawn.tree.toast
            && !card.from.is_empty()
        {
            card_body = card_body.child(
                text(&card.from)
                    .font(type_::SMALL)
                    .color(look.muted)
                    .w_full()
                    .wrap(),
            );
        }
        card_body = card_body.child(super::tree::render(
            w,
            &plugin_click,
            Slot::Toast,
            &drawn.tree,
        ));

        let mut card = el()
            .key(format!("plugin-toast/{key}"))
            .w_full()
            .padding(12.0)
            .radius(10.0)
            .fill(look.raised)
            .border(1.0, look.line)
            .child(card_body);
        if let Some(click) = click {
            let room = click.room.clone();
            let id = click.id.clone();
            let message = click.message.clone();
            let key_click = key;
            card = card.on_press(move |w: &mut Window| {
                w.plugins_ui.dismissed_toasts.insert(key_click.clone());
                if let Some(room) = &room {
                    w.dispatch(Action::OpenChat(room.clone()));
                }
                w.dispatch(Action::Overlay(OverlayAction::PluginInput(
                    Input::Clicked {
                        plugin: plugin_click.clone(),
                        notification: false,
                        id: id.clone(),
                        room: room.clone(),
                        message: message.clone(),
                        toast: subject_click.clone(),
                    },
                )));
            });
        }
        stack = stack.child(card);
    }

    if hidden > 0 || (w.plugins_ui.toasts_expanded && visible.len() > MAX_VISIBLE) {
        let mut bar = row().w_full().gap(8.0).justify_end();
        if hidden > 0 {
            bar = bar.child(small_button(
                look,
                "plugin-toasts/expand",
                format!("+{hidden} more"),
                Kind::Plain,
                |w| w.plugins_ui.toasts_expanded = true,
            ));
        } else {
            bar = bar.child(small_button(
                look,
                "plugin-toasts/collapse",
                tr("Show fewer"),
                Kind::Plain,
                |w| w.plugins_ui.toasts_expanded = false,
            ));
        }
        bar = bar.child(small_button(
            look,
            "plugin-toasts/clear",
            tr("Clear all"),
            Kind::Plain,
            |w| {
                if let Some(slots) = w.client.state().plugin_slots.as_deref() {
                    let keys: Vec<String> = slots
                        .drawn(Slot::Toast)
                        .map(|d| toast_key(slots, d))
                        .collect();
                    w.plugins_ui.dismissed_toasts.extend(keys);
                }
                w.plugins_ui.toasts_expanded = false;
            },
        ));
        stack = stack.child(bar);
    }

    Some(
        col()
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .padding(16.0)
            .items_end()
            .justify_end()
            .child(stack),
    )
}
