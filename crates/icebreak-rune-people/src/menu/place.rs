//! The menus of places: a server's (from its name over the channels), a
//! channel's, a category's, a folder's or a DM's (a right click on its
//! row), built from the core's `menu_choices`: Discord's wording, a line
//! between groups, and Copy ID only with Developer Mode on. Muting opens
//! the times it mutes for (a click on the row itself mutes until it's
//! turned back on), notification settings their levels, and a server's
//! switches tick. The header's bell opens the open channel's notification
//! choices.

use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::MenuChoice;
use icebreak_model::chat::{Muting, NotificationChange};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_text::i18n::tr;

use super::{
    Act, Check, Menu, Row,
    labels::{danger, group_of, header_group, label, level_name, server_icon},
    notify::{
        FolderKnown, Notify, folder_levels, folder_muted_until, folder_rows, mute_times,
        muted_until, server_levels, until,
    },
    person,
};
use icebreak_rune_kit::{category_folds::WindowCategoryFolds, icons, window::Window};
use icebreak_rune_plugins_ui::look::PlaceKind;

/// What Copy Server Info copies: the server's name, its link, and with
/// Developer Mode its id.
fn copy_rows(developer: bool) -> Vec<Row> {
    let copied = |choice, text| Row {
        icon: server_icon(choice),
        ..Row::plain(Act::Place(choice), text)
    };
    let name = Row {
        icon: Some(&icons::COPY),
        ..Row::plain(Act::CopyServerName, tr("Copy Server Name"))
    };
    let mut rows = vec![name, copied(MenuChoice::CopyLink, tr("Copy Link"))];
    if developer {
        rows.push(copied(MenuChoice::CopyId, tr("Copy Server ID")));
    }
    rows
}

#[allow(
    dead_code,
    reason = "the header, thread and events triggers open these as their areas port"
)]
pub trait WindowMenuPlace {
    /// Opens the menu of the place `id` at `at`: the server's header menu
    /// when `header`.
    fn open_place_menu(&mut self, id: &str, at: (f32, f32), header: bool);
    /// The open server's menu, dropped down from the `control` its name is
    /// over the channels: Discord's header choices, or on a network without
    /// them the server's own menu.
    fn open_server_menu(&mut self, id: &str, control: &'static str);
    /// A thread's header's More: its menu without Mark as read, with Open
    /// in full view while it's in the side panel, and Search and Pins where
    /// its history may be read.
    fn open_thread_more(&mut self, room: &str, at: (f32, f32));
    fn place_menu(&mut self, id: &str, at: (f32, f32), header: bool, choices: Vec<MenuChoice>);
    /// The header's bell: the open channel's mute and levels.
    fn open_bell(&mut self, at: (f32, f32));
    /// A channel's mute and levels at `at`, as the header's bell and the
    /// inbox's Notification Settings open them.
    fn open_bell_for(&mut self, room: &str, at: (f32, f32));
    /// The server's scheduled events, under its events row: each one's
    /// name, with when it starts (or "Happening now") and where under it;
    /// "No upcoming events", greyed, for a server with none.
    fn open_events_menu(&mut self, server: &str, at: (f32, f32));
}

impl WindowMenuPlace for Window {
    fn open_place_menu(&mut self, id: &str, at: (f32, f32), header: bool) {
        let core = &self.client.app;
        let choices = if header {
            core.header_choices(id)
        } else {
            core.menu_choices(id)
        };
        self.place_menu(id, at, header, choices);
    }

    fn open_server_menu(&mut self, id: &str, control: &'static str) {
        let header = !self.client.app.header_choices(id).is_empty();
        self.open_place_menu(id, (0.0, 0.0), header);
        if let Some(menu) = self.areas.menus.menu.as_mut() {
            menu.under = Some(control);
        }
    }

    fn open_thread_more(&mut self, room: &str, at: (f32, f32)) {
        let core = &self.client.app;
        let mut choices = core.thread_more_choices(room);
        if core
            .state
            .aside
            .as_ref()
            .is_some_and(|aside| aside.room == room)
        {
            choices.insert(0, MenuChoice::ExpandThread);
        }
        if core.may(room, icebreak_model::chat::Permission::ReadHistory) {
            let at = choices
                .iter()
                .position(|choice| {
                    matches!(
                        choice,
                        MenuChoice::CloseThread
                            | MenuChoice::ReopenThread
                            | MenuChoice::DeleteChannel
                            | MenuChoice::CopyLink
                    )
                })
                .unwrap_or(choices.len());
            choices.splice(at..at, [MenuChoice::SearchThread, MenuChoice::ThreadPins]);
        }
        self.place_menu(room, at, false, choices);
    }

    fn place_menu(&mut self, id: &str, at: (f32, f32), header: bool, mut choices: Vec<MenuChoice>) {
        let core = &self.client.app;
        let state = &core.state;
        let server = state.servers.iter().any(|server| server.id == id);
        let folder = !server && state.is_folder(id);
        let thread = core.is_thread(id);
        let post = thread && core.is_forum_post(id);
        let category = !server && !folder && !thread && state.is_category(id);
        let voice = state.rooms.iter().any(|room| room.id == id && room.voice);
        // A DM with people in its call offers to join it rather than start one.
        let in_call = state
            .rooms
            .iter()
            .any(|room| room.id == id && !room.people.is_empty());
        // A conversation's and a server's menu starts with Mark as read,
        // greyed when there's nothing to read.
        let mut unread = !folder || state.folder_unread(id);
        if !header
            && !state.preview
            && (server || category || state.rooms.iter().any(|room| room.id == id))
            && !choices.contains(&MenuChoice::MarkRead)
        {
            choices.insert(0, MenuChoice::MarkRead);
            unread = false;
        }
        let developer = self.prefs.developer_mode;
        let server_notifications = if server {
            core.server_notifications(id)
        } else {
            None
        };
        // A channel's or category's own notification choices.
        let notify = (!server)
            .then(|| core.notifications(id))
            .flatten()
            .filter(|_| {
                thread || state.rooms.iter().any(|room| room.id == id && !room.direct) || category
            })
            .map(|settings| Notify {
                thread: if post {
                    Some("post")
                } else if thread {
                    Some("thread")
                } else {
                    None
                },
                category,
                in_category: core.category_of(id).is_some(),
                settings,
            });
        let person_of = state
            .rooms
            .iter()
            .find(|room| room.id == id)
            .and_then(|room| room.person.as_deref());
        let folder_known: FolderKnown = if folder {
            core.folder_notifications(id)
                .map(|(server, known)| (server.to_owned(), known))
                .collect()
        } else {
            Vec::new()
        };
        let mut group = None;
        let mut rows: Vec<Row> = choices
            .into_iter()
            .filter(|choice| developer || *choice != MenuChoice::CopyId)
            .map(|choice| {
                let text = match choice {
                    MenuChoice::MarkRead if folder => tr("Mark Folder as Read"),
                    MenuChoice::Invite if server => tr("Invite to Server"),
                    MenuChoice::CreateChannel if server => tr("Create Channel"),
                    MenuChoice::CreateChannel if voice => tr("Create Voice Channel"),
                    MenuChoice::EditChannel if category => tr("Edit Category"),
                    MenuChoice::DeleteChannel if category => tr("Delete Category"),
                    MenuChoice::DeleteChannel if post => tr("Delete Post"),
                    MenuChoice::DeleteChannel if thread => tr("Delete Thread"),
                    MenuChoice::EditThread if post => tr("Edit Post"),
                    MenuChoice::CloseThread if post => tr("Close Post"),
                    MenuChoice::ReopenThread if post => tr("Reopen Post"),
                    MenuChoice::JoinThread if post => tr("Follow Post"),
                    MenuChoice::LeaveThread if post => tr("Unfollow Post"),
                    MenuChoice::EditServerProfile if server => tr("Edit Per-server Profile"),
                    MenuChoice::CopyId if thread => tr("Copy Thread ID"),
                    MenuChoice::CopyId if server => tr("Copy Server ID"),
                    MenuChoice::CopyId if folder => tr("Copy Folder ID"),
                    MenuChoice::CopyId if category => tr("Copy Category ID"),
                    MenuChoice::CopyId if person_of.is_none() => tr("Copy Channel ID"),
                    MenuChoice::Call if in_call => tr("Join Call"),
                    choice => label(choice),
                };
                let starts = if header {
                    header_group(choice)
                } else {
                    group_of(choice)
                };
                let separated = group.replace(starts).is_some_and(|last| last != starts);
                let mut row = Row {
                    danger: danger(choice),
                    separated,
                    disabled: choice == MenuChoice::MarkRead && !unread,
                    icon: server.then(|| server_icon(choice)).flatten(),
                    ..Row::plain(Act::Place(choice), text)
                };
                match choice {
                    MenuChoice::MuteServer | MenuChoice::MuteFolder => {
                        row.submenu = mute_times(Act::Notify);
                        row.click = Some(Act::Notify(NotificationChange::Mute(Muting::Always)));
                    }
                    MenuChoice::UnmuteServer => {
                        row.act = Act::Notify(NotificationChange::Mute(Muting::Off));
                        row.subtitle = server_notifications
                            .and_then(|known| known.own.muted_until)
                            .map(|until| muted_until(until / 1000));
                    }
                    MenuChoice::UnmuteFolder => {
                        row.act = Act::Notify(NotificationChange::Mute(Muting::Off));
                        row.subtitle = folder_muted_until(&folder_known)
                            .map(|until| muted_until(until / 1000));
                    }
                    MenuChoice::ServerNotifications => {
                        if let Some(known) = server_notifications {
                            let own = known.own;
                            row.subtitle =
                                Some(level_name(own.level.unwrap_or(own.inherited)).to_owned());
                            row.submenu = server_levels(&known);
                        }
                    }
                    MenuChoice::FolderNotifications => {
                        row.submenu = folder_levels(&folder_known);
                    }
                    MenuChoice::HideMuted => {
                        let hidden = server_notifications.is_some_and(|known| known.hide_muted);
                        row.act = Act::Notify(NotificationChange::HideMuted(!hidden));
                        row.check = Check::Box(hidden);
                    }
                    MenuChoice::CopyServerInfo => row.submenu = copy_rows(developer),
                    MenuChoice::ShowAllChannels => {
                        row.act = Act::ShowAll;
                        row.check = Check::Box(
                            server_notifications.is_some_and(|known| known.show_all == Some(true)),
                        );
                    }
                    MenuChoice::ChannelMute => {
                        if let Some(notify) = &notify {
                            row = Row {
                                separated,
                                ..notify.mute_row()
                            };
                        }
                    }
                    MenuChoice::ChannelNotifications => {
                        if let Some(notify) = &notify {
                            let settings = notify.settings;
                            row.subtitle = Some(
                                level_name(settings.level.unwrap_or(settings.inherited)).to_owned(),
                            );
                            row.submenu = notify.levels();
                        }
                    }
                    // A DM's, about its person.
                    MenuChoice::Mute | MenuChoice::InviteToServer | MenuChoice::Apps => {
                        person::submenu(core, &mut row, choice, person_of, Some(id));
                    }
                    MenuChoice::Unmute => row.act = Act::MuteDm(Muting::Off),
                    _ => {}
                }
                row
            })
            .collect();
        if category {
            // After Mark as Read, as in Discord's menu.
            let at = usize::from(
                rows.first()
                    .is_some_and(|row| row.act == Act::Place(MenuChoice::MarkRead)),
            );
            let folds = [
                (
                    Act::FoldCategory,
                    tr("Collapse Category"),
                    state.folded_categories.contains(id),
                ),
                (
                    Act::FoldCategories,
                    tr("Collapse All Categories"),
                    self.categories_folded(),
                ),
            ];
            rows.splice(
                at..at,
                folds
                    .into_iter()
                    .enumerate()
                    .map(|(index, (act, text, on))| Row {
                        separated: index == 0 && at > 0,
                        check: Check::Box(on),
                        ..Row::plain(act, text)
                    }),
            );
            if let Some(next) = rows.get_mut(at + 2) {
                next.separated = true;
            }
        }
        if state.servers.iter().any(|server| {
            server.id == id && server.icon.as_ref().is_some_and(|icon| !icon.is_empty())
        }) {
            rows.push(Row {
                separated: !header,
                icon: Some(&icons::IMAGE),
                ..Row::plain(Act::ViewServerIcon, tr("View Server Icon"))
            });
        }
        if folder && !header {
            rows.extend(folder_rows(state, id, &folder_known));
        }
        if !rows.is_empty() {
            let room = state.rooms.iter().find(|room| room.id == id);
            let kind = if folder {
                PlaceKind::Folder
            } else if category {
                PlaceKind::Category
            } else if server {
                if header {
                    PlaceKind::ServerHeader
                } else {
                    PlaceKind::Server
                }
            } else if room.is_some_and(|room| room.direct && room.person.is_some()) {
                PlaceKind::Dm
            } else if room.is_some_and(|room| room.direct) {
                PlaceKind::GroupDm
            } else if thread {
                PlaceKind::Thread
            } else {
                PlaceKind::Channel
            };
            self.plugin_edit_place_rows(kind, id, &mut rows);
        }
        if rows.is_empty() {
            return;
        }
        self.areas.menus.menu = Some(Menu::new(at, id, rows));
    }

    fn open_bell(&mut self, at: (f32, f32)) {
        let Some(room) = self.client.state().selected.clone() else {
            return;
        };
        self.open_bell_for(&room, at);
    }

    fn open_bell_for(&mut self, room: &str, at: (f32, f32)) {
        let core = &self.client.app;
        let Some(settings) = core.notifications(room) else {
            return;
        };
        let notify = Notify {
            thread: None,
            category: false,
            in_category: core.category_of(room).is_some(),
            settings,
        };
        let mut rows = vec![notify.mute_row()];
        let mut levels = notify.levels();
        if let Some(first) = levels.first_mut() {
            first.separated = true;
        }
        rows.extend(levels);
        self.areas.menus.menu = Some(Menu::new(at, room, rows));
    }

    fn open_events_menu(&mut self, server: &str, at: (f32, f32)) {
        let mut rows: Vec<Row> = self
            .client
            .state()
            .servers
            .iter()
            .find(|found| found.id == server)
            .into_iter()
            .flat_map(|server| &server.events)
            .map(|event| {
                let when = match u64::try_from(event.start) {
                    Ok(_) if event.active => tr("Happening now").to_owned(),
                    Ok(start) => until(start),
                    Err(_) => String::new(),
                };
                let subtitle = match &event.location {
                    Some(place) if !when.is_empty() => format!("{when} · {place}"),
                    Some(place) => place.clone(),
                    None => when,
                };
                Row {
                    subtitle: (!subtitle.is_empty()).then_some(subtitle),
                    ..Row::plain(Act::Event, event.name.clone())
                }
            })
            .collect();
        if rows.is_empty() {
            rows.push(Row {
                disabled: true,
                ..Row::plain(Act::Event, tr("No upcoming events"))
            });
        }
        self.areas.menus.menu = Some(Menu::new(at, server, rows));
    }
}
