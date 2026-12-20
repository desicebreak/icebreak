//! Servers: server dialogs, channel and server settings, boosts, onboarding, discover, forums, threads, members, MFA and sign-in.

use icebreak_core::application::prelude::*;
use icebreak_core::application::{Action, ChannelAsk, INVITE_AGES, INVITE_USES};
use rune::{El, TextEdit, Tx};

use super::Layer;
use crate::{view::server_dialogs, window::Window};

/// What this area keeps between frames.
pub struct Ui {
    /// The invite dialog's next link (each an index into its list), and the
    /// link last copied, while it's open.
    pub invite_age: usize,
    pub invite_uses: usize,
    pub invite_copied: Option<String>,
    /// The message the picker is choosing a reaction for (a forum post's).
    pub react_item: Option<String>,
    /// Sign-in: Matrix's fields, and whether Discord's token field is open.
    pub matrix: crate::view::signin_matrix::Fields,
    pub token_open: bool,
    invite_open: bool,
    /// The tags picked in the thread-tags dialog, while it's open.
    pub tags: Vec<String>,
    tags_open: bool,
    /// Edit Group's name field, and what the core was told of it.
    pub group_name: TextEdit,
    told_group_name: String,
    group_open: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            invite_age: 0,
            invite_uses: 0,
            invite_copied: None,
            react_item: None,
            matrix: Default::default(),
            token_open: false,
            invite_open: false,
            tags: Vec::new(),
            tags_open: false,
            group_name: TextEdit::new(""),
            told_group_name: String::new(),
            group_open: false,
        }
    }
}

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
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
            Action::KeepEditingGroup
        } else {
            Action::CloseGroupEdit
        }
    } else if state.move_sync.is_some() {
        Action::AnswerMoveSync(None)
    } else if state.server_privacy.is_some() {
        Action::CloseServerPrivacy
    } else {
        return false;
    };
    w.dispatch(action);
    true
}

/// True when this area changed what the view shows.
pub(super) fn sync(w: &mut Window, _tx: &mut Tx) -> bool {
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
    changed |= w.sync_sign_in();
    changed | w.sync_group_edit()
}

impl Window {
    /// The sign-in screen: whether a saved Matrix session can be tried
    /// again, and Discord's token field closing once linked.
    fn sync_sign_in(&mut self) -> bool {
        let state = self.client.state();
        let signed = state.preview || state.account.is_some();
        let ui = &mut self.areas.servers;
        if signed {
            let was = ui.token_open;
            ui.token_open = false;
            return was;
        }
        if crate::view::signin::MATRIX {
            let available = icebreak_core::chat::can_restore(self.client.root());
            let ui = &mut self.areas.servers;
            let changed = ui.matrix.restore_available != available;
            ui.matrix.restore_available = available;
            return changed;
        }
        false
    }

    /// Edit Group's name field: it starts as the dialog opens, and what's
    /// typed goes to the core. True when the field was set.
    pub(crate) fn sync_group_edit(&mut self) -> bool {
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
                    self.dispatch(Action::GroupEditName(next));
                }
                false
            }
        }
    }

    /// The system's file dialog for a new server's or a group's icon.
    pub(crate) fn pick_dialog_icon(&mut self, target: crate::pump::DialogIcon) {
        self.ask(crate::dialogs::Ask::DialogIcon(target));
    }
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(w: &Window, out: &mut Vec<El>) {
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
}
