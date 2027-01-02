//! Servers: server dialogs, channel and server settings, boosts, onboarding, discover, forums, threads, members, MFA and sign-in.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, ChannelAsk, INVITE_AGES, INVITE_USES, PlaceAction};
use rune::{El, TextEdit, Tx};

use crate::server_dialogs;
use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

/// True when this area closed something at `layer`.
pub fn escape(w: &mut Window, layer: Layer) -> bool {
    if layer == Layer::Menu && w.forum_ui.sort_menu {
        w.forum_ui.sort_menu = false;
        return true;
    }
    if layer == Layer::Overlay && w.forum_ui.tags_menu {
        w.forum_ui.tags_menu = false;
        return true;
    }
    if layer != Layer::Dialog {
        return false;
    }
    let state = w.client.state();
    let action = if let Some(edit) = &state.group_edit {
        if edit.discarding {
            Action::Place(PlaceAction::KeepEditingGroup)
        } else {
            Action::Place(PlaceAction::CloseGroupEdit)
        }
    } else if state.move_sync.is_some() {
        Action::Place(PlaceAction::AnswerMoveSync(None))
    } else if state.server_privacy.is_some() {
        Action::Place(PlaceAction::CloseServerPrivacy)
    } else if state.folder_dialog.is_some() {
        Action::Place(PlaceAction::CloseFolderSettings)
    } else if state.new_event.is_some() {
        Action::Place(PlaceAction::CloseNewEvent)
    } else {
        return false;
    };
    w.dispatch(action);
    true
}

/// True when this area changed what the view shows.
pub fn sync(w: &mut Window, _tx: &mut Tx) -> bool {
    let mut changed = false;
    let state = w.client.state();
    let invite = state
        .invite
        .as_ref()
        .map(|invite| (invite.max_age, invite.max_uses));
    let tags = match state.channel_dialog.as_ref().map(|asked| &asked.ask) {
        Some(ChannelAsk::EditThreadTags(room)) => Some(
            w.client
                .app
                .thread_tags(room)
                .map(|(_, tags)| tags)
                .unwrap_or_default(),
        ),
        _ => None,
    };
    let ui = &mut w.areas.servers;
    match invite {
        Some((age, uses)) if !ui.invite_open => {
            let index = |list: &[u32], value| list.iter().position(|&known| known == value);
            ui.invite_age = index(&INVITE_AGES, age).unwrap_or(0);
            ui.invite_uses = index(&INVITE_USES, uses).unwrap_or(0);
            ui.invite_copied = None;
            ui.invite_edit = false;
            ui.invite_query = TextEdit::new("");
            ui.invite_open = true;
            changed = true;
        }
        None => ui.invite_open = false,
        Some(_) => {}
    }
    match tags {
        Some(tags) if !ui.tags_open => {
            ui.tags = tags;
            ui.tags_open = true;
            changed = true;
        }
        None => {
            ui.tags_open = false;
            ui.tags.clear();
        }
        Some(_) => {}
    }
    match &w.client.state().folder_dialog {
        Some(dialog) if !w.areas.servers.folder_open => {
            let (name, color) = (dialog.name.clone().unwrap_or_default(), dialog.color);
            let ui = &mut w.areas.servers;
            ui.folder_name = TextEdit::new(name);
            ui.folder_color = color;
            ui.folder_open = true;
            changed = true;
        }
        Some(_) => {}
        None => w.areas.servers.folder_open = false,
    }
    match &w.client.state().new_event {
        Some(dialog) if w.areas.servers.event.is_none() => {
            let blank = server_dialogs::blank_event(dialog, icebreak_text::clock::now_ms());
            w.areas.servers.event = Some(blank);
            changed = true;
        }
        Some(_) => {}
        None => w.areas.servers.event = None,
    }
    changed |= w.sync_sign_in();
    changed | w.sync_group_edit()
}

pub trait WindowAreaServers {
    /// The sign-in screen: whether a saved Matrix session can be tried
    /// again, and Discord's token field closing once linked.
    fn sync_sign_in(&mut self) -> bool;
    /// Edit Group's name field: it starts as the dialog opens, and what's
    /// typed goes to the core. True when the field was set.
    fn sync_group_edit(&mut self) -> bool;
    /// The system's file dialog for a new server's or a group's icon.
    fn pick_dialog_icon(&mut self, target: icebreak_rune_kit::pump::DialogIcon);
}

impl WindowAreaServers for Window {
    fn sync_sign_in(&mut self) -> bool {
        let state = self.client.state();
        let taps = icebreak_app_state::state::network_taps();
        let fields = &mut self.areas.servers.sign_in;
        for info in taps.networks {
            let network = icebreak_model::network::Network::of_info(info);
            if let Some(flow) = (taps.sign_in)(network) {
                fields.follow(network, flow);
                fields.challenge(
                    network,
                    matches!(
                        state.account_on(network).sign_in,
                        Some(icebreak_app_state::SignInPhase::Challenge(_))
                    ),
                );
            }
        }
        // What was typed goes once it's used: an account signed in or
        // linked, the preview opened, or Manage Accounts closed.
        let seen = (
            state.preview,
            state
                .accounts
                .iter()
                .filter(|account| account.linked || account.signed_in.is_some())
                .count(),
            state.manage_accounts.is_some(),
        );
        let was = std::mem::replace(&mut fields.seen, seen);
        let mut changed = false;
        if (seen.0 && !was.0) || seen.1 > was.1 || (was.2 && !seen.2) {
            changed = fields.token_open;
            fields.drop_secrets();
        }
        if state.preview || state.primary().signed_in.is_some() {
            fields.restore_checked_for = None;
            return changed;
        }
        let network = state.signing_in();
        if fields.restore_checked_for != Some(network) {
            let available = icebreak_core::chat::has_saved(network, self.client.root());
            let fields = &mut self.areas.servers.sign_in;
            fields.restore_checked_for = Some(network);
            changed |= fields.restore_available != available;
            fields.restore_available = available;
        }
        changed
    }

    fn sync_group_edit(&mut self) -> bool {
        let name = self
            .client
            .state()
            .group_edit
            .as_ref()
            .map(|edit| edit.name.clone());
        let ui = &mut self.areas.servers;
        match name {
            None => {
                if ui.group_open {
                    ui.group_open = false;
                    ui.group_name = TextEdit::new("");
                    ui.told_group_name.clear();
                }
                false
            }
            Some(name) if !ui.group_open => {
                ui.group_open = true;
                ui.group_name = TextEdit::new(name.clone());
                ui.told_group_name = name;
                true
            }
            Some(_) => {
                if ui.group_name.text != ui.told_group_name {
                    let next = ui.group_name.text.clone();
                    ui.told_group_name.clone_from(&next);
                    self.dispatch(Action::Place(PlaceAction::GroupEditName(next)));
                }
                false
            }
        }
    }

    fn pick_dialog_icon(&mut self, target: icebreak_rune_kit::pump::DialogIcon) {
        self.ask(icebreak_rune_kit::dialogs::Ask::DialogIcon(target));
    }
}

/// Pushes this area's overlays over the workspace.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    let state = w.client.state();
    if let Some(edit) = &state.group_edit {
        out.push(server_dialogs::group_edit_modal(w, edit));
    }
    if let Some(asked) = &state.move_sync {
        out.push(server_dialogs::move_sync_modal(w, asked));
    }
    if let Some(dialog) = &state.server_privacy {
        out.push(server_dialogs::privacy_modal(w, dialog));
    }
    if let Some(dialog) = &state.folder_dialog {
        out.push(server_dialogs::folder_modal(w, dialog));
    }
    if let Some(dialog) = &state.new_event {
        out.push(server_dialogs::event_modal(w, dialog));
    }
}
