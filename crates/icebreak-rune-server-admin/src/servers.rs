//! Server and channel management dialogs: Create Server, Join Server (invite
//! preview), Invite People, Leave Server/Group confirmation, Channel create /
//! duplicate / delete dialog.

use icebreak_app_state::{Action, PlaceAction};
use icebreak_rune_kit::window::Window;
use rune::TextEdit;

pub trait WindowServers {
    fn sync_servers(&mut self);
}

impl WindowServers for Window {
    fn sync_servers(&mut self) {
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
                    self.client
                        .dispatch(Action::Place(PlaceAction::CreateServerName(next)));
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
                    self.client
                        .dispatch(Action::Place(PlaceAction::EditInvite(next)));
                }
            }
        }

        let chan = self.client.state().channel_dialog.as_ref().map(|d| {
            let (name, topic) = d.settings.as_ref().map_or_else(
                || (String::new(), String::new()),
                |s| (s.name.clone(), s.topic.clone()),
            );
            let private = d.settings.as_ref().is_some_and(|s| s.private);
            (d.kind, private, name, topic)
        });
        match chan {
            None => {
                if self.servers_ui.channel_open {
                    self.servers_ui.channel_open = false;
                    self.servers_ui.channel_name = TextEdit::new("");
                    self.servers_ui.channel_topic = TextEdit::new("");
                }
            }
            Some((kind, private, name, topic)) => {
                if !self.servers_ui.channel_open {
                    self.servers_ui.channel_open = true;
                    self.servers_ui.channel_kind = kind;
                    self.servers_ui.channel_private = private;
                    self.servers_ui.channel_name = TextEdit::new(name);
                    self.servers_ui.channel_topic = TextEdit::new(topic);
                }
            }
        }
    }
}
