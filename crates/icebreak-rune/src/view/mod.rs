//! The window's view: the sign-in screen, or the rail, the sidebar and the
//! open conversation side by side. Rune builds it again after each change
//! the window takes in, and keeps what didn't change (keyed elements,
//! virtualized rows), so a view only reads.

#[cfg(not(feature = "plugins"))]
use crate::fold_off::WindowPluginsFold;
#[cfg(feature = "plugins")]
use icebreak_rune_nav::plugins::fold::WindowPluginsFold;
use icebreak_rune_plugins_ui::WindowPlugins;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
mod frame;
mod title_bar;

use icebreak_app_state::{DmScreen, Navigation};
use icebreak_rune_calls::{call_video::WindowCallVideo, playback, voice};
use icebreak_rune_composer::{
    app_launcher, composer_tools, forward, new_thread, picker, plus_menu, share_to,
};
use icebreak_rune_kit::{mobile, uploads};
use icebreak_rune_nav::{account, browse, chrome::thread_list, discover, inbox, rail, switcher};
use icebreak_rune_people::{friends, new_dm, person_dialog, profile, profile_card, profile_panel};
use icebreak_rune_server_admin::{channel_settings, onboarding, server_dialogs, server_settings};
use icebreak_rune_settings::{mfa, problems, settings, signin};
use icebreak_rune_timeline::{aside, conversation, interaction_modals, panels, viewer};
use rune::{Cx, El, col, el, row};

use crate::window::Window;
use icebreak_rune_plugins_ui::look::Part;

/// The window: the page under the title bar, where there is one.
pub fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    // Set again where this view draws the account's own stream.
    w.call_video.own_drawn.set(false);
    w.playback.new_view();
    w.call_video.watched_drawn.borrow_mut().clear();
    w.call_video.cameras_drawn.borrow_mut().clear();
    // The bar goes by the width too.
    mobile::note(w, cx);
    let bar = title_bar::plan(w, cx);
    let page = page(w, cx);
    let window = title_bar::wrap(w, cx, bar, page);
    w.apply_video_visibility();
    window
}

/// The rail and channel list scroll independently above one desktop card.
fn navigation(w: &Window) -> El {
    let panes = row()
        .h_full()
        .min_h(0.0)
        .child(rail::view(w))
        .child(rail::column(w))
        .child(w.plugin_sidebar());
    if !account::shared(w) {
        return panes;
    }
    // The sidebar's line before the conversation goes on down past the card.
    let edge = if w.compact() { 0.0 } else { 1.0 };
    col()
        .key("navigation")
        .on_layout(|w: &mut Window, bounds| w.areas.profile.card.sidebar = Some(bounds))
        .h_full()
        .min_h(0.0)
        .fill(w.look.sidebar)
        .child(panes.grow(1.0))
        // Pinned, so a long status can't widen the panes over it.
        .child(
            el().w_full()
                .h(66.0)
                .border_sides([0.0, edge, 0.0, 0.0], w.look.line)
                .child(
                    row()
                        .pin(Some(8.0), Some(0.0), Some(8.0), None)
                        .child(account::bar(w)),
                ),
        )
}

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    w.around.observe(cx);
    if w.motion_reduced() {
        // Settings' reduced motion holds Rune's own transitions too.
        cx.reduced_motion(true);
    }
    // Whatever can be pressed says so under the pointer.
    cx.press_cursor(rune::Cursor::Pointer);
    let state = w.client.state();
    if !(state.preview || state.primary().signed_in.is_some()) {
        return share_to::over_sign_in(w, signin::view(w));
    }
    let dm_screen = (state.selected.is_none()
        && (state.navigation == Navigation::DirectMessages || state.opening.is_some()))
    .then_some(state.dm_screen)
    .flatten();
    let search = state.search_shown();
    let special_main = dm_screen.is_some() || state.onboarding.is_some() || state.browse.is_some();
    let members = !special_main
        && !w.plugin_hides(Part::Members)
        && state.lists_members()
        && !conversation::chat_beside(w)
        && w.roster.shows(cx.window_size().0);
    let mut roster = None;
    // Desktop pins float over whichever column is already open.
    let pin_overlay = state
        .pins
        .as_ref()
        .filter(|_| !w.compact() && !w.inbox_ui.open && !special_main)
        .map(|pins| panels::pins(w, pins));
    let panel = if mobile::on_home(w) {
        None
    } else if w.inbox_ui.open {
        Some(inbox::panel(w))
    } else if let Some(profile) = state.profile.as_ref().filter(|view| !view.large)
        && w.compact()
    {
        // Elsewhere it's a card over the window (`profile_card`).
        Some(profile::view(w, profile))
    } else if let Some(pins) = &state.pins
        && w.compact()
    {
        Some(panels::pins(w, pins))
    } else if let Some(search) = search {
        if w.compact() || special_main || state.selected_room().is_none() {
            Some(panels::search(w, search))
        } else {
            roster = Some(panels::search(w, search));
            None
        }
    } else if let Some(form) = state.new_thread() {
        Some(new_thread::new_thread_panel(w, form))
    } else if state.aside.is_some() {
        Some(aside::panel(w))
    } else if let Some(list) = state.thread_list() {
        Some(thread_list::panel(w, list))
    } else if members && w.compact() {
        Some(w.plugin_members())
    } else if members {
        roster = Some(w.plugin_members().on_layout(|w: &mut Window, bounds| {
            w.areas.profile.card.members = Some(bounds);
        }));
        None
    } else if let Some(view) =
        profile_panel::open(w).filter(|_| !special_main && !conversation::chat_beside(w))
    {
        roster = Some(profile_panel::view(w, view));
        None
    } else {
        None
    };
    let main = if mobile::skip_main(w, members) {
        el()
    } else if let Some(screen) = &state.onboarding {
        onboarding::view(w, screen)
    } else if let Some(browse) = &state.browse {
        browse::view(w, browse)
    } else if dm_screen == Some(DmScreen::Discover) {
        discover::discover_view(w, state.discover.as_ref())
    } else if let Some(screen) = dm_screen {
        friends::view(w, screen)
    } else {
        conversation::view(w, members, roster)
    };
    let covered = mobile::panel_open(w, members);
    let workspace = row()
        .key("workspace")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(w.look.chat)
        .on_any_press(profile_card::note_press)
        .on_drop_hover(|w: &mut Window, over, _| {
            w.set_drop_hover(uploads::Place::Channel, over);
        })
        .on_drop_files(|w: &mut Window, paths, _| {
            w.stage_dropped(uploads::Place::Channel, paths);
        })
        .child(mobile::under(w, mobile::home(w, navigation), covered))
        .child(mobile::over(w, frame::top(w, main), covered))
        .children(panel.map(|panel| frame::top(w, icebreak_rune_kit::widgets::beside(w, panel))));
    let workspace = mobile::frame(w, icebreak_rune_calls::call::bar::view(w), workspace);
    let drop_card = uploads::drop_overlay(w);
    let video_full = playback::fullscreen_overlay(w);
    let area_overlays = crate::area::overlays(w);
    // The workspace is always one layer down, also with nothing over it: an
    // element is known by its place in the tree, so wrapping the workspace
    // only then would forget where its lists were scrolled.
    let mut root = w
        .plugin_fold_overlays(el().w_full().h_full().child(workspace))
        .children(pin_overlay);
    if w.account_ui.open {
        root = root.child(account::popover(w));
    }
    if w.composer_tools.tools_open {
        root = root.child(plus_menu::view(w));
    }
    if w.composer_tools.apps_open {
        root = root.child(app_launcher::view(w));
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
    // Server Settings opens it from Invites, so it stands over them.
    if let Some(dialog) = &state.invite {
        root = root.child(server_dialogs::invite_modal(w, dialog));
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
    if let Some(waiting) = w
        .incoming
        .waiting
        .as_ref()
        .filter(|_| w.choosing_a_destination())
    {
        root = root.child(share_to::view(w, waiting));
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
    if let Some(shown) = uploads::shown_overlay(w) {
        root = root.child(shown);
    }
    if let Some(card) = drop_card {
        root = root.child(card);
    }
    if let Some(problem) = problems::dialog(w) {
        root = root.child(problem);
    }
    // A link can be followed from any dialog, so its question stands over all.
    if let Some(link) = w.leaving.as_deref() {
        root = root.child(icebreak_rune_kit::link_tip::leaving(w, link));
    }
    w.plugin_overlays(root)
}
