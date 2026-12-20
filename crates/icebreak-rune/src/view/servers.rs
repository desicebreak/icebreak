//! Server and channel management dialogs: Create Server, Join Server (invite
//! preview), Invite People, Leave Server/Group confirmation, Channel create /
//! duplicate / delete dialog, and the server header menu.

use icebreak_core::application::prelude::*;
use icebreak_core::{application::Action, chat::ChannelKind, i18n::tr};
use rune::{El, TextEdit, col, el, row, text};

use super::kit::line;
use crate::{look::type_, window::Window};

/// Window-local inputs for server and channel dialogs.
pub struct ServersUi {
    pub create_name: TextEdit,
    create_open: bool,
    told_create_name: String,
    pub join_input: TextEdit,
    join_open: bool,
    told_join_input: String,
    pub channel_name: TextEdit,
    pub channel_topic: TextEdit,
    pub channel_kind: ChannelKind,
    channel_open: bool,
    pub server_menu_open: bool,
}

impl Default for ServersUi {
    fn default() -> Self {
        Self {
            create_name: TextEdit::new(""),
            create_open: false,
            told_create_name: String::new(),
            join_input: TextEdit::new(""),
            join_open: false,
            told_join_input: String::new(),
            channel_name: TextEdit::new(""),
            channel_topic: TextEdit::new(""),
            channel_kind: ChannelKind::Text,
            channel_open: false,
            server_menu_open: false,
        }
    }
}

impl Window {
    pub(crate) fn sync_servers(&mut self) {
        let create = self
            .client
            .state()
            .create_server
            .as_ref()
            .map(|d| d.name.clone());
        match create {
            None => {
                if self.servers_ui.create_open {
                    self.servers_ui.create_open = false;
                    self.servers_ui.create_name = TextEdit::new("");
                    self.servers_ui.told_create_name.clear();
                }
            }
            Some(name) => {
                if !self.servers_ui.create_open {
                    self.servers_ui.create_open = true;
                    self.servers_ui.create_name = TextEdit::new(name.clone());
                    self.servers_ui.told_create_name = name;
                } else if self.servers_ui.create_name.text != self.servers_ui.told_create_name {
                    let next = self.servers_ui.create_name.text.clone();
                    self.servers_ui.told_create_name.clone_from(&next);
                    self.client.dispatch(Action::CreateServerName(next));
                }
            }
        }

        let join = self.client.state().join.as_ref().map(|d| d.code.clone());
        match join {
            None => {
                if self.servers_ui.join_open {
                    self.servers_ui.join_open = false;
                    self.servers_ui.join_input = TextEdit::new("");
                    self.servers_ui.told_join_input.clear();
                }
            }
            Some(code) => {
                if !self.servers_ui.join_open {
                    self.servers_ui.join_open = true;
                    let init = code.unwrap_or_default();
                    self.servers_ui.join_input = TextEdit::new(init.clone());
                    self.servers_ui.told_join_input = init;
                } else if self.servers_ui.join_input.text != self.servers_ui.told_join_input {
                    let next = self.servers_ui.join_input.text.clone();
                    self.servers_ui.told_join_input.clone_from(&next);
                    self.client.dispatch(Action::EditInvite(next));
                }
            }
        }

        let chan = self.client.state().channel_dialog.as_ref().map(|d| {
            let (name, topic) = d.settings.as_ref().map_or_else(
                || (String::new(), String::new()),
                |s| (s.name.clone(), s.topic.clone()),
            );
            (d.kind, name, topic)
        });
        match chan {
            None => {
                if self.servers_ui.channel_open {
                    self.servers_ui.channel_open = false;
                    self.servers_ui.channel_name = TextEdit::new("");
                    self.servers_ui.channel_topic = TextEdit::new("");
                }
            }
            Some((kind, name, topic)) => {
                if !self.servers_ui.channel_open {
                    self.servers_ui.channel_open = true;
                    self.servers_ui.channel_kind = kind;
                    self.servers_ui.channel_name = TextEdit::new(name);
                    self.servers_ui.channel_topic = TextEdit::new(topic);
                }
            }
        }
    }
}

/// Server sidebar header menu popover.
pub fn server_menu(w: &Window, server_id: &str) -> El {
    let look = &w.look;
    let community = w
        .client
        .state()
        .servers
        .iter()
        .any(|s| s.id == server_id && s.community);
    let inv_id = server_id.to_owned();
    let chan_id = server_id.to_owned();
    let leave_id = server_id.to_owned();
    let settings_id = server_id.to_owned();
    let has_settings = !w.client.app.settings_sections(server_id).is_empty();

    let mut menu = col()
        .key("server/menu")
        .w(216.0)
        .padding(8.0)
        .gap(4.0)
        .radius(10.0)
        .fill(look.raised)
        .child(menu_item(
            look,
            "server/menu-invite",
            "Invite People",
            false,
            move |w| {
                w.servers_ui.server_menu_open = false;
                w.dispatch(Action::OpenInvite(inv_id.clone()));
            },
        ))
        .child(menu_item(
            look,
            "server/menu-channel",
            tr("Create Channel"),
            false,
            move |w| {
                w.servers_ui.server_menu_open = false;
                w.dispatch(Action::NewChannel {
                    place: chan_id.clone(),
                    kind: ChannelKind::Text,
                });
            },
        ));
    if has_settings {
        menu = menu.child(menu_item(
            look,
            "server/menu-settings",
            tr("Server Settings"),
            false,
            move |w| {
                w.servers_ui.server_menu_open = false;
                w.dispatch(Action::OpenServerSettings(settings_id.clone()));
            },
        ));
    }
    if community {
        menu = menu.child(menu_item(
            look,
            "server/menu-browse",
            tr("Browse Channels"),
            false,
            |w| {
                w.servers_ui.server_menu_open = false;
                w.dispatch(Action::BrowseChannels);
            },
        ));
    }
    menu = menu.child(line(look)).child(menu_item(
        look,
        "server/menu-leave",
        "Leave Server",
        true,
        move |w| {
            w.servers_ui.server_menu_open = false;
            w.dispatch(Action::AskLeaveServer(leave_id.clone()));
        },
    ));

    el().w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .child(
            el().key("server/menu-backdrop")
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .on_press(|w: &mut Window| w.servers_ui.server_menu_open = false),
        )
        .child(menu.absolute(84.0, 52.0))
}

fn menu_item(
    look: &crate::look::Look,
    key: &str,
    label: &str,
    danger: bool,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .h(32.0)
        .px(10.0)
        .items_center()
        .radius(6.0)
        .hover(look.hover)
        .on_press(press)
        .child(
            text(label)
                .font(type_::ROW)
                .color(if danger { look.danger } else { look.text })
                .truncate(),
        )
}
