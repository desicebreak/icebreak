//! The composer: the field and its buttons, the line over it saying why
//! it can't send, the reply bar, a message request's answer, and the
//! formatting preview (docs/client/writing.md).

use crate::chrome::emoji_suggest::WindowChromeEmojiSuggest;
use crate::picker::WindowPicker;
use icebreak_app_account::prelude::*;
use icebreak_app_expressions::prelude::*;
use icebreak_app_state::{Action, AppState, SettingsAction};
use icebreak_model::{capability::Capability, chat::ChatRoom, network::Network};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces3;
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{Align, El, Icon, col, el, row, text, text_input};

use crate::composer_tools;
use icebreak_rune_kit::{
    icons,
    look::type_,
    widgets::{Kind, button, small_button},
    window::Window,
};
use icebreak_rune_plugins_ui::look::Part;

/// What the composer shows for the open room .
pub struct Look {
    pub enabled: bool,
    pub locked: bool,
    pub hint: String,
    pub relink: bool,
    pub request: Option<String>,
}

pub(super) fn look(state: &AppState, room: Option<&ChatRoom>) -> Look {
    let discord = room.is_some_and(|room| room.network == Network::Discord);
    let needs_trust =
        room.is_some_and(|room| room.network.capabilities().contains(Capability::Encryption));
    let enabled = state.room_ready
        && !state.busy
        && state.shows_text()
        && room.is_some_and(|room| {
            if !needs_trust {
                state.writable(room)
            } else {
                state.preview || room.encrypted
            }
        });
    let timed_out = room
        .and_then(|room| room.timed_out_until)
        .filter(|_| discord)
        .map(|until| {
            i18n::fill(
                tr("You're timed out in this server until {}."),
                &[&until_text(until / 1000)],
            )
        });
    let request = room.filter(|room| room.request).map(|room| {
        if room.category == icebreak_rune_kit::discord::SPAM {
            i18n::fill(tr("Discord thinks {} may be spam"), &[&room.name])
        } else {
            i18n::fill(tr("{} wants to message you"), &[&room.name])
        }
    });
    let locked = timed_out.is_none()
        && !state.preview
        && discord
        && room.is_some_and(|room| !room.request && (room.read_only || room.locked));
    let hint = if room.is_none() {
        tr("Choose a DM or server channel to write a message.")
    } else if state.preview || request.is_some() || locked {
        ""
    } else if let Some(timed_out) = &timed_out {
        timed_out.as_str()
    } else if let Some(stopped) = state.discord().stopped.as_ref().filter(|_| discord) {
        stopped.reason.as_str()
    } else if discord && !state.discord().online {
        tr("Discord is disconnected. Icebreak is reconnecting.")
    } else if !needs_trust {
        ""
    } else if !state.primary().trusted {
        tr("Sending is locked until this device is verified.")
    } else if room.is_some_and(|room| !room.encrypted) {
        tr("Unencrypted room. Reading only in this build.")
    } else {
        ""
    };
    let relink = state
        .discord()
        .stopped
        .as_ref()
        .is_some_and(|stopped| stopped.relink && hint == stopped.reason);
    Look {
        enabled,
        locked,
        hint: hint.to_owned(),
        relink,
        request,
    }
}

/// When something ends, a Unix time: the time today, or the day too.
fn until_text(seconds: u64) -> String {
    let time = clock::time(seconds);
    let on = clock::day(seconds);
    if on == clock::day(clock::now_ms() / 1000) {
        time
    } else {
        format!("{on}, {time}")
    }
}

/// Discord's words: `Message @sam` in a DM, `Message #general` in a
/// channel, and a group's or thread's own name as it is.
fn placeholder(w: &Window, room: &ChatRoom) -> String {
    let state = w.client.state();
    if state.compose().is_some() {
        tr("Write a reply").to_owned()
    } else if room.read_only {
        tr("You do not have permission to send messages in this channel.").to_owned()
    } else if let Some(command) = crate::commands::placeholder(w) {
        command
    } else {
        match (room.direct, room.person.is_some(), room.parent.is_some()) {
            (true, true, _) => i18n::fill(tr("Message @{}"), &[&room.name]),
            (false, _, false) => i18n::fill(tr("Message #{}"), &[&room.name]),
            _ => i18n::fill(tr("Message {}"), &[&room.name]),
        }
    }
}

/// The line over the field: why this account can't send, with the way to
/// link Discord again where that is what it needs.
fn strip(w: &Window, look: &Look) -> Option<El> {
    if look.hint.is_empty() {
        return None;
    }
    let colors = &w.look;
    let mut line = row()
        .key("composer/hint")
        .w_full()
        .px(16.0)
        .pb(4.0)
        .gap(6.0)
        .items_center()
        .child(
            text(look.hint.clone())
                .font(type_::SMALL)
                .color(colors.secondary)
                .truncate(),
        );
    if look.relink {
        line = line.child(
            row()
                .key("composer/relink")
                .role("button")
                .label(tr("Link again"))
                .focusable(true)
                .hover(colors.hover)
                .radius(4.0)
                .on_press(|w: &mut Window| {
                    w.dispatch(Action::Settings(SettingsAction::OpenManageAccounts));
                })
                .child(
                    text(tr("Link again"))
                        .font(type_::SMALL)
                        .color(colors.accent),
                ),
        );
    }
    Some(line)
}

/// A message request in place of the composer: its title, Ignore, Accept.
fn request_bar(w: &Window, title: &str) -> El {
    let look = &w.look;
    row()
        .key("composer/request")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(10.0)
        .items_center()
        .fill(look.field)
        .radius(10.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(title.to_owned())
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(tr(
                        "Accept to reply. Ignoring removes it without telling them.",
                    ))
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .truncate(),
                ),
        )
        .child(button(
            look,
            "composer/request-ignore",
            tr("Ignore"),
            Kind::Plain,
            Some(|w| w.dispatch(Action::AnswerRequest(false))),
        ))
        .child(button(
            look,
            "composer/request-accept",
            tr("Accept"),
            Kind::Primary,
            Some(|w| w.dispatch(Action::AnswerRequest(true))),
        ))
}

/// A square icon button of the composer, its words in a tooltip.
fn tool(w: &Window, key: &str, label: &str, icon: &'static Icon, lit: bool, on: bool) -> El {
    let look = &w.look;
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label)
        .help(label)
        .size(32.0, 32.0)
        .center()
        .radius(8.0)
        .fill(if lit { look.active } else { look.field })
        .child(icons::draw(
            icon,
            22.0,
            if on { look.secondary } else { look.faint },
        ));
    if on {
        button = button.focusable(true).hover(look.hover);
    }
    button
}

pub fn view(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let state = w.client.state();
    let chrome = look_of(w, room);
    if let Some(title) = &chrome.request {
        return col()
            .key("composer/frame")
            .w_full()
            .px(16.0)
            .pb(8.0)
            .child(request_bar(w, title));
    }
    let inert = chrome.locked || room.read_only;
    let mut field = text_input(&w.composer, w.look.size.body())
        .key("composer")
        .label(tr("Message"))
        .placeholder(placeholder(w, room), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .grow(1.0)
        .min_w(0.0)
        .min_h(44.0)
        .px(4.0)
        .py(12.0)
        .radius(8.0)
        .fill(look.field);
    if !inert {
        field = field
            .on_edit(|w: &mut Window| &mut w.composer)
            .on_input_key(|w: &mut Window, event, tx| {
                w.emoji_key(event, tx) || w.composer_steps_in(event, tx)
            })
            .on_input_paste(|w: &mut Window, content, _| {
                icebreak_rune_kit::clipboard::mask_paste(&mut w.composer, content)
            })
            .on_submit(|w: &mut Window, _| w.send())
            // What plugins add to the composer's own menu.
            .field_menu(
                |w: &mut Window, _, menu| w.plugin_field_menu(menu),
                |w: &mut Window, id, _, _| w.plugin_field_picked(id),
            );
    }
    let mut input_row = row()
        .w_full()
        .min_h(58.0)
        .key("composer/input-row")
        .on_layout(|w: &mut Window, bounds: [f32; 4]| {
            w.picker.composer_bounds = Some(bounds);
        })
        .px(12.0)
        .gap(if w.compact() { 2.0 } else { 8.0 })
        .items_center()
        .radius(8.0)
        .fill(look.field)
        .border(1.0, look.line);
    if !inert {
        let tools_open = w.composer_tools.tools_open;
        let plus = w.client.app.can_start_threads() || w.client.app.can_create_polls();
        if !w.plugin_hides(Part::ComposerPlus) {
            input_row = input_row.child(
                tool(
                    w,
                    "composer/tools-toggle",
                    if plus {
                        tr("More options")
                    } else {
                        tr("Attach files")
                    },
                    &icons::ADD,
                    tools_open,
                    true,
                )
                .on_press(|w: &mut Window| {
                    w.composer_tools.tools_open = !w.composer_tools.tools_open;
                }),
            );
        }
        if state.can_attach() {
            input_row = input_row.child(
                tool(
                    w,
                    "composer/attach",
                    tr("Upload a File"),
                    &icons::FILE,
                    false,
                    true,
                )
                .on_press(|w: &mut Window| {
                    w.attach_files(icebreak_rune_kit::uploads::Place::Channel);
                }),
            );
        }
    }
    if inert && !w.plugin_hides(Part::ComposerPlus) {
        input_row = input_row.child(
            el().key("composer/tools-disabled")
                .size(32., 32.)
                .mr(8.)
                .center()
                .child(icons::draw(&icons::ADD, 22., look.faint)),
        );
    }
    input_row = input_row.child(field);
    if !inert {
        input_row = buttons(w, input_row, &chrome);
    }
    let mut frame = col().key("composer/frame").w_full();
    if let Some(strip) = strip(w, &chrome) {
        frame = frame.child(strip);
    }
    if let Some(commands) = crate::commands::list_bar(w) {
        frame = frame.child(commands);
    } else if let Some(mentions) = composer_tools::mentions_bar(w) {
        frame = frame.child(mentions);
    } else if let Some(emoji) = super::emoji_suggest::bar(w) {
        frame = frame.child(emoji);
    }
    if let Some(pills) = crate::commands::pills_bar(w) {
        frame = frame.child(pills);
    }
    if let Some(tools) = composer_tools::tools_bar(w) {
        frame = frame.child(tools);
    }
    if let Some(preview) = preview(w) {
        frame = frame.child(preview);
    }
    if let Some(hint) = super::extras_hint::hint(w, room) {
        frame = frame.child(hint);
    }
    if let Some(tray) = icebreak_rune_kit::uploads::tray(w) {
        frame = frame.child(tray);
    }
    if let Some(extra) = icebreak_rune_plugins_ui::plugin_composer(w) {
        frame = frame.child(extra);
    }
    let typing: String = if w.plugin_hides(Part::TimelineTyping) {
        String::new()
    } else {
        state.typing_line().iter().map(|piece| piece.0).collect()
    };
    frame
        .pb(8.0)
        .child(
            el().w_full().h(16.0).px(16.0).child(
                text(typing)
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .truncate(),
            ),
        )
        .child(row().w_full().px(8.0).child(input_row))
}

fn look_of(w: &Window, room: &ChatRoom) -> Look {
    look(w.client.state(), Some(room))
}

/// The buttons at the field's end: the formatting preview, the voice
/// message, the GIFs, the stickers and the emoji.
fn buttons(w: &Window, mut input_row: El, chrome: &Look) -> El {
    let state = w.client.state();
    let shown = w.areas.chrome.preview;
    let filled = !w.composer.text.trim().is_empty();
    if state.command_draft().is_none() {
        input_row = input_row.child(
            tool(
                w,
                "composer/preview-toggle",
                if shown {
                    tr("Hide preview")
                } else {
                    tr("Preview formatting")
                },
                if shown { &icons::EYE_OFF } else { &icons::EYE },
                shown,
                chrome.enabled && filled,
            )
            .on_press(|w: &mut Window| w.areas.chrome.preview = !w.areas.chrome.preview),
        );
    }
    if chrome.enabled && w.client.app.can_record_voice_messages() {
        input_row = input_row.child(
            tool(
                w,
                "composer/record",
                tr("Record voice message"),
                &icons::MIC,
                false,
                true,
            )
            .on_press(|w: &mut Window| w.dispatch(Action::StartVoiceRecording)),
        );
    }
    let picker = w.picker.open;
    if state.can_pick_gifs() && !w.plugin_hides(Part::ComposerGif) {
        input_row = input_row.child(
            tool(
                w,
                "composer/gif",
                tr("Open GIF picker"),
                &icons::GIF,
                false,
                true,
            )
            .on_press(|w: &mut Window| w.open_picker(crate::picker::PickerTab::Gifs)),
        );
    }
    if state.can_pick_stickers() && !w.plugin_hides(Part::ComposerSticker) {
        input_row = input_row.child(
            tool(
                w,
                "composer/sticker",
                tr("Open sticker picker"),
                &icons::STICKER,
                false,
                true,
            )
            .on_press(|w: &mut Window| {
                w.open_picker(crate::picker::PickerTab::Stickers);
            }),
        );
    }
    if w.plugin_hides(Part::ComposerEmoji) {
        return input_row;
    }
    input_row.child(
        tool(
            w,
            "composer/emoji-toggle",
            tr("Add an emoji"),
            &icons::SMILE,
            picker,
            true,
        )
        .on_press(|w: &mut Window| w.open_picker(crate::picker::PickerTab::Emoji)),
    )
}

/// The draft as it will read once sent, under the bars.
fn preview(w: &Window) -> Option<El> {
    if !w.areas.chrome.preview || w.composer.text.trim().is_empty() {
        return None;
    }
    let look = &w.look;
    Some(
        col()
            .key("composer/preview")
            .w_full()
            .px(16.0)
            .pb(6.0)
            .child(
                col()
                    .w_full()
                    .padding(8.0)
                    .gap(4.0)
                    .radius(6.0)
                    .fill(look.sidebar)
                    .child(text(tr("Preview")).font(type_::SMALL).color(look.secondary))
                    .child(icebreak_rune_kit::markdown::field(
                        w,
                        "composer/preview-body".into(),
                        &w.composer.text,
                    )),
            ),
    )
}

/// The reply bar's mention toggle: `@ On` pings the person replied to.
pub fn ping_toggle(w: &Window, ping: bool) -> El {
    let look = &w.look;
    row()
        .key("reply/ping")
        .role("button")
        .label(tr("Mention the person you reply to"))
        .help(tr("Mention the person you reply to"))
        .focusable(true)
        .h(28.0)
        .px(8.0)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .on_press(|w: &mut Window| w.dispatch(Action::ToggleReplyPing { aside: false }))
        .child(
            text(if ping { tr("@ On") } else { tr("@ Off") })
                .font(type_::SMALL)
                .color(if ping { look.accent } else { look.muted }),
        )
}

/// A small button that cancels the reply.
pub fn cancel_reply(w: &Window) -> El {
    small_button(
        &w.look,
        "reply/cancel",
        tr("Cancel reply"),
        Kind::Plain,
        |w| w.dispatch(Action::CancelCompose),
    )
}
