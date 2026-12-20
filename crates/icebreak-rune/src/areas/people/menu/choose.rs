//! A row chosen: what each act sends the core.

use crate::areas::people::menu::activity::WindowMenuActivity;
use crate::areas::people::menu::person::WindowMenuPerson;
#[cfg(not(feature = "plugins"))]
use crate::areas::plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use crate::areas::plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_core::application::prelude::*;
use icebreak_core::{
    application::{Action, ChannelAsk, MenuChoice, network_id, network_link},
    chat::{ChannelKind, MemberChange, NotificationChange},
};
use icebreak_rune_kit::rail_folders::WindowAreaRail;

use super::{Act, Check, Row};
use icebreak_rune_kit::window::Window;

/// Carries out `row` of the open menu and closes it.
pub fn choose(w: &mut Window, row: &Row) {
    let Some(menu) = w.areas.menus.menu.take() else {
        return;
    };
    let place = menu.place;
    // A switch says what it's turned to now.
    let ticked = match row.check {
        Check::Box(on) => Some(!on),
        _ => None,
    };
    match row.act {
        Act::Place(choice) => choose_place(w, place, choice),
        Act::Person(choice) => w.choose_person(place, menu.location, choice),
        Act::Notify(change) => w.dispatch(Action::ChangeNotifications { place, change }),
        // A folder's server's own, by the server in the row's key.
        Act::NotifyServer(change) => w.dispatch(Action::ChangeNotifications {
            place: row.key.clone(),
            change: match (change, ticked) {
                (NotificationChange::SuppressEveryone(_), Some(on)) => {
                    NotificationChange::SuppressEveryone(on)
                }
                (NotificationChange::SuppressRoles(_), Some(on)) => {
                    NotificationChange::SuppressRoles(on)
                }
                (change, _) => change,
            },
        }),
        // A DM's own menu, or its person's.
        Act::MuteDm(muting) => {
            let room =
                w.client
                    .state()
                    .rooms
                    .iter()
                    .find(|room| room.id == place)
                    .or_else(|| {
                        w.client.state().rooms.iter().find(|room| {
                            room.direct && room.person.as_deref() == Some(place.as_str())
                        })
                    })
                    .map(|room| room.id.clone());
            if let Some(room) = room {
                w.dispatch(Action::MuteDm { room, muting });
            }
        }
        Act::ShowAll => w.dispatch(Action::ShowAllChannels {
            server: place,
            show: ticked.unwrap_or(true),
        }),
        Act::Role => {
            let user = place;
            let core = &w.client.app;
            let at = core
                .member_place(&user)
                .map(str::to_owned)
                .or_else(|| w.client.state().selected.clone());
            if let Some(at) = at {
                w.dispatch(Action::ChangeMember {
                    place: at,
                    user,
                    change: MemberChange::Role {
                        role: row.key.clone(),
                        add: ticked.unwrap_or(true),
                    },
                });
            }
        }
        Act::InviteTo => {
            // From a DM's menu the person is the DM's, from someone's their own.
            let user = w
                .client
                .state()
                .rooms
                .iter()
                .find(|room| room.id == place)
                .and_then(|room| room.person.clone())
                .unwrap_or(place);
            w.dispatch(Action::InviteToServer {
                user,
                server: row.key.clone(),
            });
        }
        Act::Plugin => w.plugin_menu_row(&row.key),
        Act::App => {
            let target = w
                .client
                .state()
                .rooms
                .iter()
                .find(|room| room.id == place)
                .and_then(|room| room.person.clone())
                .unwrap_or(place);
            w.dispatch(Action::RunAppCommand {
                command: row.key.clone(),
                target: Some(target),
            });
        }
        Act::GoServer => w.dispatch(Action::Navigate(
            icebreak_core::application::Navigation::Server(row.key.clone()),
        )),
        Act::ViewServerIcon => w.view_server_icon(&place),
        Act::CloseFolders => w.keep_folders(Default::default()),
        Act::AllActivity => w.show_all_activity(),
        Act::ActivityPrivacy => w.show_activity_privacy(),
        Act::Event => {}
    }
}

/// A place's menu row was chosen.
fn choose_place(w: &mut Window, place: String, choice: MenuChoice) {
    // The boosts dialog is the sidebar's (docs/client/menus.md).
    if choice == MenuChoice::ServerBoost {
        return;
    }
    if matches!(
        choice,
        MenuChoice::ExpandThread | MenuChoice::SearchThread | MenuChoice::ThreadPins
    ) {
        let state = w.client.state();
        if state.selected.as_deref() != Some(&place) {
            if !state
                .aside
                .as_ref()
                .is_some_and(|aside| aside.room == place)
            {
                return;
            }
            w.dispatch(Action::ExpandAside);
        }
        match choice {
            MenuChoice::SearchThread => w.dispatch(Action::Search(String::new())),
            MenuChoice::ThreadPins if w.client.state().pins.is_none() => {
                w.dispatch(Action::ShowPins(true));
            }
            _ => {}
        }
        return;
    }
    let action = match choice {
        MenuChoice::AddFavorite | MenuChoice::RemoveFavorite => Action::FavoriteChannel {
            room: place,
            favorite: choice == MenuChoice::AddFavorite,
        },
        MenuChoice::MarkRead => Action::MarkRead(place),
        MenuChoice::JoinVoice | MenuChoice::Call => Action::RequestJoinVoice(place),
        MenuChoice::OpenChat => Action::OpenChat(place),
        MenuChoice::Profile => Action::ShowDmProfile(place),
        MenuChoice::Pin | MenuChoice::Unpin => Action::Pin {
            room: place,
            pinned: choice == MenuChoice::Pin,
        },
        MenuChoice::CloseDm => Action::CloseDm(place),
        MenuChoice::LeaveGroup => Action::AskLeaveGroup(place),
        MenuChoice::EditGroup => Action::OpenGroupEdit(place),
        MenuChoice::EditServerProfile => Action::EditServerProfile(place),
        MenuChoice::ServerPrivacy => Action::OpenServerPrivacy(place),
        MenuChoice::ServerSettings => Action::OpenServerSettings(place),
        MenuChoice::EditChannel => Action::OpenChannelSettings(place),
        MenuChoice::Invite => Action::OpenInvite(place),
        MenuChoice::PinChannel | MenuChoice::UnpinChannel => Action::PinChannel {
            room: place,
            pinned: choice == MenuChoice::PinChannel,
        },
        MenuChoice::AddToChannelList | MenuChoice::RemoveFromChannelList => Action::FollowChannel {
            room: place,
            follow: choice == MenuChoice::AddToChannelList,
        },
        // The channel's category goes, with every channel it lists.
        MenuChoice::UnfollowCategory => {
            let Some(category) = w.client.app.category_of(&place) else {
                return;
            };
            Action::FollowChannel {
                room: category,
                follow: false,
            }
        }
        MenuChoice::CreateChannel => Action::NewChannel {
            place,
            kind: ChannelKind::Text,
        },
        MenuChoice::CreateCategory => Action::NewChannel {
            place,
            kind: ChannelKind::Category,
        },
        MenuChoice::DuplicateChannel => Action::AskChannel(ChannelAsk::Duplicate(place)),
        MenuChoice::DeleteChannel => Action::AskChannel(ChannelAsk::Delete(place)),
        MenuChoice::EditThread => Action::AskChannel(ChannelAsk::EditThread(place)),
        MenuChoice::EditThreadTags => Action::AskChannel(ChannelAsk::EditThreadTags(place)),
        MenuChoice::CloseThread | MenuChoice::ReopenThread => {
            Action::AskChannel(ChannelAsk::ArchiveThread {
                room: place,
                archived: choice == MenuChoice::CloseThread,
            })
        }
        MenuChoice::LeaveServer => Action::AskLeaveServer(place),
        MenuChoice::JoinThread | MenuChoice::LeaveThread => Action::JoinThread {
            room: place,
            join: choice == MenuChoice::JoinThread,
            location: "Context Menu",
        },
        MenuChoice::CopyLink => {
            w.areas.menus.copy = Some(network_link(&place));
            return;
        }
        MenuChoice::CopyId => {
            w.areas.menus.copy = Some(network_id(&place).to_owned());
            return;
        }
        // The rest of a DM's are about its person, as their own menu.
        choice => {
            let person = w
                .client
                .state()
                .rooms
                .iter()
                .find(|room| room.id == place)
                .and_then(|room| room.person.clone());
            if let Some(user) = person {
                w.choose_person(user, super::CONTEXT_MENU, choice);
            }
            return;
        }
    };
    w.dispatch(action);
}

pub(crate) trait WindowMenuChoose {
    /// The server's icon at the size the viewer shows, in the browser.
    fn view_server_icon(&mut self, server: &str);
}

impl WindowMenuChoose for Window {
    fn view_server_icon(&mut self, server: &str) {
        let icon = self
            .client
            .state()
            .servers
            .iter()
            .find(|found| found.id == server)
            .and_then(|found| found.icon.clone());
        let Some(icon) = icon else {
            return;
        };
        let large = match icon.rsplit_once("?size=") {
            Some((base, size))
                if size.parse::<u32>().is_ok()
                    && (base.contains("/avatars/") || base.contains("/icons/")) =>
            {
                format!("{base}?size={}", icebreak_core::chat::VIEW_AVATAR_SIDE)
            }
            _ => icon,
        };
        self.areas.menus.open = Some(large);
    }
}
