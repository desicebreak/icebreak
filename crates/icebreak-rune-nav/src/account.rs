//! Account footer bar at the bottom of the channel sidebar: the avatar with
//! its presence, the name and what the account is up to, then the mic and the
//! headphones (which mute and deafen the call, as the iced card did), each
//! with its caret, Reconnect while offline and Settings, all drawn as
//! Icebreak's icons. Its popover is `status`; the carets open the call's
//! device menus in a call and `device_menu` out of one.

use icebreak_app_state::Action;
use icebreak_model::voice::{Command, Phase};
use icebreak_rune_calls::call::popups::{self, Popup};
use icebreak_rune_kit::device_menu::WindowDeviceMenu;
use icebreak_rune_kit::icons;
use icebreak_rune_people::members::nameplate;
use icebreak_rune_people::status::WindowStatus;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_rune_settings::settings::WindowSettings;
use icebreak_text::i18n::tr;
use rune::{El, Icon, col, el, row, text};

use icebreak_rune_kit::widgets::{avatar, with_presence};
use icebreak_rune_kit::{look::type_, window::Window};
use icebreak_rune_people::status::{dot, presence_label};
use icebreak_rune_plugins_ui::look::Part;

/// What the account says it's up to, under its name.
fn words(w: &Window) -> String {
    let state = w.client.state();
    let live = state.online && !state.preview;
    let custom = state
        .discord()
        .custom_status
        .as_ref()
        .filter(|_| live)
        .and_then(|cs| {
            let trimmed = cs.text.trim();
            let emoji = match (&cs.emoji, &cs.emoji_id) {
                (Some(name), Some(id)) => Some(format!("<:{name}:{id}>")),
                (emoji, _) => emoji.clone(),
            };
            match (emoji, trimmed.is_empty()) {
                (Some(emoji), true) => Some(emoji),
                (Some(emoji), false) => Some(format!("{emoji} {trimmed}")),
                (None, false) => Some(trimmed.to_owned()),
                (None, true) => None,
            }
        });
    if state.preview {
        tr("Local only").to_owned()
    } else if let Some(custom) = custom {
        custom
    } else if let Some(playing) = state
        .discord()
        .playing
        .as_ref()
        .filter(|_| live && state.discord().show_game)
    {
        playing.name.clone()
    } else if live
        && state.discord().online
        && let Some(status) = state.discord().presence
    {
        presence_label(status).to_owned()
    } else if let Some(status) = &state.discord().status {
        status.clone()
    } else if state.online {
        tr("Online").to_owned()
    } else {
        tr("Offline, sync paused").to_owned()
    }
}

/// A button of the footer, as the iced card's: an icon, its label (the tip
/// and what a screen reader says), and what it does; red while `danger`.
fn tool(
    w: &Window,
    key: &str,
    label: &str,
    (icon, glyph): (&'static Icon, f32),
    danger: bool,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let look = &w.look;
    let ink = if danger { look.danger } else { look.text };
    icons::ghost_button(look, key, icon, label, (32.0, glyph), ink, Some(press))
}

/// The caret of a device's menu, which opens above it: in a call the call's
/// device menu, with the mic's level and the output's volume, and otherwise
/// the list of devices.
fn caret(w: &Window, key: &str, label: &str, input: bool, off: bool) -> El {
    let look = &w.look;
    row()
        .key(key.to_owned())
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(16.0, 32.0)
        .center()
        .radius(4.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| device_menu(w, input))
        .child(icons::draw(
            &icons::CHEVRON_DOWN,
            14.0,
            if off { look.danger } else { look.muted },
        ))
}

/// The input (or output) menu opens, or closes when it's open.
fn device_menu(w: &mut Window, input: bool) {
    if w.client.state().voice.active() {
        popups::open(w, if input { Popup::Input } else { Popup::Output });
    } else {
        w.toggle_device_menu(input);
    }
}

/// Out of a call, the toggles mute or deafen the next one, or stop doing
/// so. Unmuting undeafens, as in a call.
pub fn toggle_on_join(w: &mut Window, deafen: bool) {
    if deafen {
        let next = !w.prefs.deafen_on_join;
        w.prefs.set_deafen_on_join(next);
    } else if w.prefs.deafen_on_join {
        w.prefs.set_deafen_on_join(false);
        w.prefs.set_unmute_on_join(true);
    } else {
        let next = !w.prefs.unmute_on_join;
        w.prefs.set_unmute_on_join(next);
    }
}

/// The mic and headphones, each with the caret of its menu.
fn devices(w: &Window) -> El {
    let state = w.client.state();
    let voice = &state.voice;
    let in_call = voice.active();
    let ready = matches!(voice.phase, Phase::Connected | Phase::Reconnecting);
    let blocked = voice.speaking_blocked();
    let join = (w.prefs.unmute_on_join, w.prefs.deafen_on_join);
    let muted = if in_call {
        voice.muted || blocked
    } else {
        !join.0 || join.1
    };
    let deafened = if in_call { voice.deafened } else { join.1 };
    let toggles = !in_call || ready;
    let (mic, mic_label) = if blocked {
        (
            &icons::MIC_OFF,
            tr("Speaking is restricted in this channel"),
        )
    } else if muted {
        (
            &icons::MIC_OFF,
            if in_call {
                tr("Unmute")
            } else {
                tr("Join calls unmuted")
            },
        )
    } else {
        (
            &icons::MIC,
            if in_call {
                tr("Mute")
            } else {
                tr("Join calls muted")
            },
        )
    };
    let (ear, ear_label) = if deafened {
        (
            &icons::HEADPHONE_OFF,
            if in_call {
                tr("Undeafen")
            } else {
                tr("Join calls undeafened")
            },
        )
    } else {
        (
            &icons::HEADPHONES,
            if in_call {
                tr("Deafen")
            } else {
                tr("Join calls deafened")
            },
        )
    };
    let muted_now = voice.muted;
    let deafened_now = voice.deafened;
    let mic = row()
        .key("account/mic-group")
        .gap(2.0)
        .radius(6.0)
        .child(
            tool(w, "account/mic", mic_label, (mic, 20.0), muted, move |w| {
                if blocked || !toggles {
                    return;
                }
                if in_call {
                    w.dispatch(Action::Voice(Command::Mute(!muted_now)));
                } else {
                    toggle_on_join(w, false);
                }
            })
            .on_secondary_press(|w: &mut Window, _, tx| {
                w.felt(tx);
                device_menu(w, true);
            }),
        )
        .child(caret(
            w,
            "account/mic-options",
            tr("Input options"),
            true,
            muted,
        ));
    // Discord sets a muted pair on a ground of its own.
    let mic = if muted {
        mic.fill(w.look.danger.alpha(0.1))
    } else {
        mic
    };
    let ear = row()
        .gap(2.0)
        .child(
            tool(
                w,
                "account/headphones",
                ear_label,
                (ear, 20.0),
                deafened,
                move |w| {
                    if !toggles {
                        return;
                    }
                    if in_call {
                        w.dispatch(Action::Voice(Command::Deafen(!deafened_now)));
                    } else {
                        toggle_on_join(w, true);
                    }
                },
            )
            .on_secondary_press(|w: &mut Window, _, tx| {
                w.felt(tx);
                device_menu(w, false);
            }),
        )
        .child(caret(
            w,
            "account/headphones-options",
            tr("Output options"),
            false,
            deafened,
        ));
    row().gap(8.0).items_center().child(mic).child(ear)
}

/// A folded sidebar owns its card so the controls follow the pane as it opens.
pub fn shared(w: &Window) -> bool {
    if w.compact() || w.plugin_hides(Part::Sidebar) || w.plugin_hides(Part::AccountPanel) {
        return false;
    }
    #[cfg(feature = "plugins")]
    if w.client
        .state()
        .plugin_slots
        .as_deref()
        .is_some_and(|slots| {
            slots
                .fold(icebreak_plugins_ui::prefs::FoldPane::Sidebar)
                .is_some()
        })
    {
        return false;
    }
    true
}

/// The account footer bar at the bottom of the sidebar.
pub fn bar(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let name = state
        .discord()
        .name
        .clone()
        .or_else(|| state.primary().signed_in.clone())
        .unwrap_or_else(|| tr("Preview").to_owned());
    let presence = dot(state.discord().presence, state.preview);
    let subtitle = words(w);
    let linked = state.discord().linked || state.servers.iter().any(|server| server.discord);

    let wide = shared(w);
    let ground = if wide { look.raised } else { look.rail };
    let side = 32.0;
    let mut face = avatar(
        w,
        state.discord().avatar.as_deref(),
        &name,
        side,
        None,
        ground,
    );
    // The decoration goes over the avatar, and the presence over both.
    let decoration = state.discord().decoration.as_deref();
    if let Some(art) = w.icon(
        decoration.filter(|_| w.prefs.flag("decorations", true)),
        40.0,
        0.0,
    ) {
        face = face.child(art.key("account/decoration").absolute(-4.0, -4.0));
    }
    let mut face = with_presence(
        face,
        look,
        side,
        (!state.preview).then_some(presence),
        ground,
    );
    if state.preview {
        face = face.child(
            el().size(12.0, 12.0)
                .absolute(side - 13.0, side - 13.0)
                .radius(6.0)
                .fill(ground)
                .center()
                .child(el().size(8.0, 8.0).radius(4.0).fill(look.accent)),
        );
    }
    let mut identity = row()
        .key("account/card")
        .role("button")
        .label(&name)
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .px(if wide { 12.0 } else { 6.0 })
        .py(4.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .hover(look.hover)
        .child(face)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(name).font(type_::NAME).color(look.text).truncate())
                .child(icebreak_rune_kit::status_text::view(
                    w, &subtitle, look.muted,
                )),
        );
    if linked || state.preview {
        identity = identity.on_press(|w: &mut Window| w.toggle_account_popover());
    }

    let mut tools = row()
        .items_center()
        .gap(if wide { 8.0 } else { 2.0 })
        .child(devices(w));
    if !state.preview && !state.online {
        let busy = state.busy;
        tools = tools.child(tool(
            w,
            "account/reconnect",
            tr("Reconnect"),
            (&icons::REFRESH, 20.0),
            false,
            move |w| {
                if !busy {
                    w.dispatch(Action::RetrySync);
                }
            },
        ));
    }
    tools = tools.child(tool(
        w,
        "account/settings",
        tr("Settings"),
        (&icons::SETTINGS, 20.0),
        false,
        |w| w.toggle_settings(),
    ));

    let identity = if let Some(custom) = icebreak_rune_plugins_ui::plugin_account_identity(w) {
        row()
            .key("plugin-slot/account-identity")
            .grow(1.0)
            .min_w(0.0)
            .items_center()
            .child(custom)
    } else if w.plugin_hides(Part::AccountIdentity) {
        el().grow(1.0)
    } else {
        identity
    };

    let card = row()
        .key("sidebar/account")
        .w_full()
        .h(if wide { 58.0 } else { 54.0 })
        .pl(if wide { 0.0 } else { 6.0 })
        .pr(if wide { 14.0 } else { 6.0 })
        .radius(if wide { 8.0 } else { 0.0 })
        .gap(4.0)
        .items_center()
        .fill(ground)
        .border(if wide { 1.0 } else { 0.0 }, look.line);
    // The account's own nameplate runs under its card, as a member's row's.
    let card = match state
        .discord()
        .nameplate
        .as_ref()
        .filter(|_| w.prefs.flag("nameplates", true) && !w.plugin_hides(Part::AccountIdentity))
    {
        Some(plate) => nameplate(
            w,
            plate,
            card,
            if wide { 58.0 } else { 54.0 },
            ground,
            false,
        ),
        None => card,
    };
    card.child(identity).child(tools)
}

pub use icebreak_rune_people::status::popover;
