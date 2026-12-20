//! The window's view: the sign-in screen, or the rail, the sidebar and the
//! open conversation side by side. Rune builds it again after each change
//! the window takes in, and keeps what didn't change (keyed elements,
//! virtualized rows), so a view only reads.

#[cfg(not(feature = "plugins"))]
use crate::fold_off::WindowPluginsFold;
use crate::plugins::WindowPlugins;
#[cfg(feature = "plugins")]
use crate::plugins::fold::WindowPluginsFold;
#[cfg(not(feature = "plugins"))]
use crate::plugins::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use crate::plugins::look::on::WindowPluginsLookOn;
pub(crate) mod account;
pub(crate) mod accounts;
pub(crate) mod actions;
mod activity;
pub(crate) mod arrange;
mod aside;
mod attachment;
pub(crate) mod boosts;
mod browse;
pub(crate) mod call;
pub(crate) mod call_video;
pub(crate) mod channel_settings;
pub(crate) mod channels;
pub(crate) mod chrome;
pub(crate) mod commands;
pub(crate) mod composer_tools;
mod conversation;
pub(crate) mod discover;
mod embed;
mod fold;
pub(crate) mod forum;
pub(crate) mod forward;
pub(crate) mod friends;
pub(crate) mod friends_extra;
pub(crate) mod header;
pub(crate) mod header_popovers;
pub(crate) mod inbox;
mod interaction_modals;
pub(crate) mod interactions;
pub(crate) mod link_dialogs;
pub(crate) mod media_menu;
pub(crate) mod members;
pub(crate) mod menu;
mod message_cards;
mod message_extras;
pub(crate) mod message_keys;
pub(crate) mod message_menu;
mod message_quick;
pub(crate) mod mfa;
pub(crate) mod name_style;
mod new_dm;
mod new_thread;
pub(crate) mod onboarding;
mod panels;
pub(crate) mod peek;
pub(crate) mod person_dialog;
pub(crate) mod picker;
pub(crate) mod playback;
pub(crate) mod profile;
pub(crate) mod profile_actions;
pub(crate) mod profile_editor;
pub(crate) mod profile_full;
pub(crate) mod profile_tabs;
pub(crate) mod rail;
pub(crate) mod reaction_tip;
pub(crate) mod reactions;
mod requests;
pub(crate) mod search_filters;
pub(crate) mod server_dialogs;
pub(crate) mod server_settings;
pub(crate) mod servers;
pub(crate) mod settings;
mod sidebar_top;
pub(crate) mod signin;
mod signin_compact;
pub(crate) mod signin_matrix;
pub(crate) mod status;
pub(crate) mod switcher;
mod timeline;
mod timeline_edges;
mod title_bar;
mod viewer;
pub(crate) mod viewer_zoom;
mod voice;
mod voice_message;

// Shared modules now in `kit/`, at the paths the views use.
pub(crate) use icebreak_rune_kit::{
    code, device_menu, info_cards, leave_ask, link_tip, markdown, mobile, poll, profile_kit,
    profile_look, sheet, threads, times, uploads, widgets as kit,
};

use icebreak_core::application::{DmScreen, Navigation};
use rune::{Cx, El, el, row};

use crate::{plugins::look::Part, window::Window};

/// The window: the page under the title bar, where there is one.
pub fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    let bar = title_bar::plan(w, cx);
    let page = page(w, cx);
    title_bar::wrap(w, cx, bar, page)
}

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    w.around.observe(cx);
    if w.motion_reduced() {
        // Settings' reduced motion holds Rune's own transitions too.
        cx.reduced_motion(true);
    }
    let state = w.client.state();
    mobile::note(w, cx);
    if !(state.preview || state.account.is_some()) {
        return signin::view(w);
    }
    let dm_screen = (state.navigation == Navigation::DirectMessages && state.selected.is_none())
        .then_some(state.dm_screen)
        .flatten();
    let search = state.search_shown();
    let special_main = dm_screen.is_some() || state.onboarding.is_some() || state.browse.is_some();
    let members = !special_main
        && !w.plugin_hides(Part::Members)
        && state.lists_members()
        && w.roster.open.unwrap_or(cx.window_size().0 >= 1000.0);
    let main = if mobile::skip_main(w, members) {
        el()
    } else if let Some(screen) = &state.onboarding {
        onboarding::view(w, screen)
    } else if let Some(browse) = &state.browse {
        browse::view(w, browse)
    } else if dm_screen == Some(DmScreen::Discover) {
        discover::discover_view(w, state.discover.as_ref())
    } else if let Some(screen) = dm_screen {
        let page = friends::view(w, screen);
        if screen == DmScreen::Friends {
            chrome::active_now::beside(w, page, cx.window_size().0)
        } else {
            page
        }
    } else {
        conversation::view(w, members)
    };
    let mut workspace = row()
        .key("workspace")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(w.look.chat)
        .on_drop_hover(|w: &mut Window, over, _| {
            w.set_drop_hover(uploads::Place::Channel, over);
        })
        .on_drop_files(|w: &mut Window, paths, _| {
            w.stage_dropped(uploads::Place::Channel, paths);
        })
        .child(mobile::home(w, rail::view))
        .child(mobile::home(w, rail::column))
        .child(mobile::home(w, Window::plugin_sidebar))
        .child(main);
    if mobile::on_home(w) {
        // Home shows the lists alone, whatever panel is open.
    } else if w.inbox_ui.open {
        workspace = workspace.child(inbox::panel(w));
    } else if let Some(profile) = state.profile.as_ref().filter(|view| !view.large) {
        workspace = workspace.child(profile::view(w, profile));
    } else if let Some(pins) = &state.pins {
        workspace = workspace.child(panels::pins(w, pins));
    } else if let Some(search) = search {
        workspace = workspace.child(panels::search(w, search));
    } else if let Some(form) = state.new_thread() {
        workspace = workspace.child(new_thread::new_thread_panel(w, form));
    } else if state.aside.is_some() {
        workspace = workspace.child(aside::panel(w));
    } else if let Some(list) = state.thread_list() {
        workspace = workspace.child(chrome::thread_list::panel(w, list));
    } else if members {
        workspace = workspace.child(w.plugin_members());
    }
    let workspace = mobile::frame(w, workspace);
    let server_menu_id = w
        .servers_ui
        .server_menu_open
        .then_some(&state.navigation)
        .and_then(|nav| match nav {
            Navigation::Server(id) => Some(id.as_str()),
            _ => None,
        });
    let drop_card = uploads::drop_overlay(w);
    let video_full = playback::fullscreen_overlay(w);
    let area_overlays = crate::area::overlays(w);
    let has_overlay = drop_card.is_some()
        || video_full.is_some()
        || !area_overlays.is_empty()
        || state.viewer.is_some()
        || state.forwarding.is_some()
        || state.switch_voice.is_some()
        || state.poll_draft.is_some()
        || state.new_dm.is_some()
        || state.create_server.is_some()
        || state.join.is_some()
        || state.invite.is_some()
        || state.leave.is_some()
        || state.channel_dialog.is_some()
        || state.interaction_modal.is_some()
        || state.select_menu.is_some()
        || !state.mfa.is_empty()
        || state.server_settings.is_some()
        || state.channel_settings.is_some()
        || state.person_dialog.is_some()
        || state.switcher.is_some()
        || w.settings.open
        || w.picker.open
        || w.account_ui.open
        || server_menu_id.is_some()
        || w.plugin_has_overlay()
        || w.plugin_has_fold_overlay();
    if !has_overlay {
        return workspace;
    }
    let mut root = w.plugin_fold_overlays(el().w_full().h_full().child(workspace));
    if let Some(server_id) = server_menu_id {
        root = root.child(servers::server_menu(w, server_id));
    }
    if w.account_ui.open {
        root = root.child(account::popover(w));
    }
    if w.picker.open {
        root = root.child(picker::modal(w));
    }
    if w.settings.open {
        root = root.child(settings::view(w));
    }
    if state.switcher.is_some() {
        root = root.child(switcher::view(w));
    }
    if let Some(dm) = &state.new_dm {
        root = root.child(new_dm::modal(w, dm));
    }
    if let Some(draft) = &state.poll_draft {
        root = root.child(composer_tools::poll_modal(w, draft));
    }
    if let Some(dialog) = &state.create_server {
        root = root.child(server_dialogs::create_modal(w, dialog));
    }
    if let Some(dialog) = &state.join {
        root = root.child(server_dialogs::join_modal(w, dialog));
    }
    if let Some(dialog) = &state.invite {
        root = root.child(server_dialogs::invite_modal(w, dialog));
    }
    if let Some(dialog) = &state.leave {
        root = root.child(server_dialogs::leave_modal(w, dialog));
    }
    if let Some(dialog) = &state.channel_dialog {
        root = root.child(server_dialogs::channel_modal(w, dialog));
    }
    if let Some(modal) = &state.interaction_modal {
        root = root.child(interaction_modals::interaction_modal(w, modal));
    }
    if let Some(menu) = &state.select_menu {
        root = root.child(interaction_modals::select_modal(w, menu));
    }
    if let Some(settings) = &state.server_settings {
        root = root.child(server_settings::view(w, settings));
    }
    if let Some(settings) = &state.channel_settings {
        root = root.child(channel_settings::view(w, settings));
    }
    if let Some(dialog) = &state.person_dialog {
        root = root.child(person_dialog::modal(w, dialog));
    }
    if let Some(prompt) = state.mfa.first() {
        root = root.child(mfa::modal(w, prompt));
    }
    if let Some(target) = &state.switch_voice {
        root = root.child(voice::switch_modal(w, target));
    }
    if let Some(forwarding) = &state.forwarding {
        root = root.child(forward::view(w, forwarding));
    }
    for overlay in area_overlays {
        root = root.child(overlay);
    }
    if let Some(v) = &state.viewer {
        root = root.child(viewer::view(w, v));
    }
    if let Some(full) = video_full {
        root = root.child(full);
    }
    if let Some(card) = drop_card {
        root = root.child(card);
    }
    w.plugin_overlays(root)
}
