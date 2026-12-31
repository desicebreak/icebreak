//! Safe mode crash dialog, host consent dialog, powerful capability dialog,
//! plugin sign-in paste dialog, and plugin link confirmation dialog.

use icebreak_app_plugins::{Action as PluginAction, CrashAnswer};
use icebreak_app_state::Action;
use icebreak_text::i18n::tr;
use rune::{El, col, row, text, text_input};

use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

pub(crate) fn dialog_frame(w: &Window, key: &'static str, body: El) -> El {
    let look = &w.look;
    let card = col()
        .w(w.card_width(440.0))
        .padding(20.0)
        .gap(12.0)
        .radius(12.0)
        .fill(look.raised)
        .border(1.0, look.line);
    icebreak_rune_kit::motion::layer(
        col()
            .key(key)
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(look.rail.alpha(0.75))
            .center()
            .child(icebreak_rune_kit::motion::dialog(w.clear(w.scrolling(
                card,
                key,
                vec![body],
            )))),
    )
}

pub fn active_dialog(w: &Window) -> Option<El> {
    if let Some((url, plugin)) = &w.plugins_ui.confirm_open {
        return Some(confirm_open_dialog(w, url, plugin));
    }
    let state = w.client.state();
    if let Some(ask) = &state.plugin_sign_in {
        return Some(sign_in_dialog(w, &ask.plugin, &ask.name, &ask.provider));
    }
    if let Some(ask) = &state.plugin_powerful {
        return Some(powerful_dialog(
            w,
            &ask.plugin,
            &ask.name,
            ask.capability,
            &ask.sentence,
        ));
    }
    if let Some(ask) = &state.plugin_consent {
        return Some(consent_dialog(w, &ask.plugin, &ask.name, &ask.host));
    }
    if let Some(crash) = state
        .plugin_crash
        .as_ref()
        .filter(|_| !w.plugins_ui.crash_later)
    {
        return Some(crash_dialog(w, crash));
    }
    None
}

fn confirm_open_dialog(w: &Window, url: &str, plugin: &str) -> El {
    let look = &w.look;
    let url_open = url.to_owned();
    let mut address = text(url)
        .font(type_::SMALL)
        .color(look.secondary)
        .w_full()
        .wrap();
    // An address has few places to break, and a phone's card is narrow.
    if w.compact() {
        address = address.wrap_anywhere();
    }
    let body = col()
        .w_full()
        .gap(12.0)
        .child(
            text(format!("{plugin} wants to open a link"))
                .font(type_::TITLE)
                .color(look.text)
                .w_full()
                .wrap(),
        )
        .child(address)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(small_button(
                    look,
                    "plugin-confirm-open/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    |w| {
                        w.plugins_ui.confirm_open = None;
                    },
                ))
                .child(small_button(
                    look,
                    "plugin-confirm-open/open",
                    tr("Open link"),
                    Kind::Primary,
                    move |w| {
                        w.plugins_ui.confirm_open = None;
                        w.client.queue_open_url(url_open.clone());
                    },
                )),
        );
    dialog_frame(w, "plugin-confirm-open", body)
}

fn crash_dialog(w: &Window, crash: &icebreak_plugins_store::safe_mode::Crash) -> El {
    let look = &w.look;
    let mut body = col()
        .w_full()
        .gap(10.0)
        .child(
            text(tr("Icebreak didn't close properly"))
                .font(type_::TITLE)
                .color(look.text)
                .w_full()
                .wrap(),
        )
        .child(
            text(crash.sentence())
                .font(type_::ROW)
                .color(look.text)
                .w_full()
                .wrap(),
        );
    if !crash.paused.is_empty() {
        body = body.child(
            text(tr("Plugins stay off until you choose."))
                .font(type_::SMALL)
                .color(look.muted)
                .w_full()
                .wrap(),
        );
    }
    let mut answers = col().w_full().gap(6.0);
    if crash.plugin.is_some() {
        let name = if crash.name.is_empty() {
            "it"
        } else {
            &crash.name
        };
        answers = answers.child(small_button(
            look,
            "plugin-crash/turn-off",
            icebreak_text::i18n::fill(tr("Turn {} off"), &[&name]),
            Kind::Primary,
            |w| w.dispatch(Action::Plugin(PluginAction::Crash(CrashAnswer::TurnOff))),
        ));
    }
    answers = answers
        .child(small_button(
            look,
            "plugin-crash/all-off",
            tr("Turn all plugins off"),
            if crash.plugin.is_some() {
                Kind::Plain
            } else {
                Kind::Primary
            },
            |w| w.dispatch(Action::Plugin(PluginAction::Crash(CrashAnswer::AllOff))),
        ))
        .child(small_button(
            look,
            "plugin-crash/keep",
            tr("Keep them"),
            Kind::Plain,
            |w| w.dispatch(Action::Plugin(PluginAction::Crash(CrashAnswer::Keep))),
        ));
    dialog_frame(w, "plugin-crash", body.child(answers))
}

fn consent_dialog(
    w: &Window,
    plugin: &icebreak_plugin_api::PluginId,
    name: &str,
    host: &str,
) -> El {
    let look = &w.look;
    let p_deny = plugin.clone();
    let h_deny = host.to_owned();
    let p_allow = plugin.clone();
    let h_allow = host.to_owned();
    let remember = w.plugins_ui.consent_remember;
    let body = col()
        .w_full()
        .gap(12.0)
        .child(
            text(format!("{name} wants to connect to {host}"))
                .font(type_::TITLE)
                .color(look.text)
                .w_full()
                .wrap(),
        )
        .child(small_button(
            look,
            "plugin-consent/remember",
            if remember {
                "☑ Don't ask again"
            } else {
                "☐ Don't ask again"
            },
            Kind::Plain,
            |w| {
                w.plugins_ui.consent_remember = !w.plugins_ui.consent_remember;
            },
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(small_button(
                    look,
                    "plugin-consent/deny",
                    tr("Deny"),
                    Kind::Plain,
                    move |w| {
                        let remember = w.plugins_ui.consent_remember;
                        w.plugins_ui.consent_remember = false;
                        w.dispatch(Action::Plugin(PluginAction::AnswerConsent {
                            plugin: p_deny.clone(),
                            host: h_deny.clone(),
                            allow: false,
                            remember,
                        }));
                    },
                ))
                .child(small_button(
                    look,
                    "plugin-consent/allow",
                    tr("Allow"),
                    Kind::Primary,
                    move |w| {
                        let remember = w.plugins_ui.consent_remember;
                        w.plugins_ui.consent_remember = false;
                        w.dispatch(Action::Plugin(PluginAction::AnswerConsent {
                            plugin: p_allow.clone(),
                            host: h_allow.clone(),
                            allow: true,
                            remember,
                        }));
                    },
                )),
        );
    dialog_frame(w, "plugin-consent", body)
}

fn powerful_dialog(
    w: &Window,
    plugin: &icebreak_plugin_api::PluginId,
    name: &str,
    capability: icebreak_plugin_api::capability::Capability,
    sentence: &str,
) -> El {
    let look = &w.look;
    let p_deny = plugin.clone();
    let p_allow = plugin.clone();
    let body = col()
        .w_full()
        .gap(12.0)
        .child(
            text(format!("{name} requests elevated permission"))
                .font(type_::TITLE)
                .color(look.danger)
                .w_full()
                .wrap(),
        )
        .child(
            text(sentence)
                .font(type_::ROW)
                .color(look.text)
                .w_full()
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(small_button(
                    look,
                    "plugin-powerful/deny",
                    tr("Deny"),
                    Kind::Plain,
                    move |w| {
                        w.dispatch(Action::Plugin(PluginAction::AnswerPowerful {
                            plugin: p_deny.clone(),
                            capability,
                            allow: false,
                            folder: None,
                        }));
                    },
                ))
                .child(small_button(
                    look,
                    "plugin-powerful/allow",
                    tr("Allow"),
                    Kind::Danger,
                    move |w| {
                        w.dispatch(Action::Plugin(PluginAction::AnswerPowerful {
                            plugin: p_allow.clone(),
                            capability,
                            allow: true,
                            folder: None,
                        }));
                    },
                )),
        );
    dialog_frame(w, "plugin-powerful", body)
}

fn sign_in_dialog(
    w: &Window,
    plugin: &icebreak_plugin_api::PluginId,
    name: &str,
    provider: &str,
) -> El {
    let look = &w.look;
    let p_cancel = plugin.clone();
    let p_submit = plugin.clone();
    let body = col()
        .w_full()
        .gap(12.0)
        .child(
            text(icebreak_text::i18n::fill(
                tr("Sign in to {} for {}"),
                &[&provider, &name],
            ))
            .font(type_::TITLE)
            .color(look.text)
            .w_full()
            .wrap(),
        )
        .child(
            text_input(&w.plugins_ui.sign_in_input, type_::ROW)
                .key("plugin-sign-in/input")
                .label(tr("Token or redirect URL"))
                .placeholder(tr("Paste the token or redirect URL"), look.faint)
                .color(look.text)
                .w_full()
                .h(38.0)
                .align_y(rune::Align::Center)
                .px(10.0)
                .radius(6.0)
                .fill(look.chat)
                .on_edit(|w: &mut Window| &mut w.plugins_ui.sign_in_input),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(small_button(
                    look,
                    "plugin-sign-in/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    move |w| {
                        w.dispatch(Action::Plugin(PluginAction::SignInClosed(p_cancel.clone())));
                    },
                ))
                .child(small_button(
                    look,
                    "plugin-sign-in/submit",
                    tr("Continue"),
                    Kind::Primary,
                    move |w| {
                        let text = w.plugins_ui.sign_in_input.text.trim().to_owned();
                        if !text.is_empty() {
                            w.dispatch(Action::Plugin(PluginAction::SignInPasted {
                                plugin: p_submit.clone(),
                                text,
                            }));
                        }
                    },
                )),
        );
    dialog_frame(w, "plugin-sign-in", body)
}
