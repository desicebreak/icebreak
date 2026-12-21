//! Someone's menu: a right click on a member, a friend or a DM lists what
//! the core offers for them (`Application::person_choices`) in Discord's
//! order. Unfriending, blocking, a note, a friend's nickname, a call's
//! question and a server's moderation ask first in the person dialog.
//! Roles, Invite to server, Mute and Apps open submenus beside their rows.

use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, Application, CommandTarget, MenuChoice, OverlayAction, OwnershipInput, PersonAsk,
    PlaceAction, SettingsAction, network_id, network_link,
};
use icebreak_model::chat::Muting;
use icebreak_protocol::chat::{MemberChange, RelationshipChange};
pub use icebreak_rune_kit::ui::menu::CONTEXT_MENU;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_text::i18n::tr;

use super::{
    Act, Check, Menu, Row,
    labels::{danger, discord_rank, group_of, label, named},
    notify::mute_times_with,
};
use icebreak_rune_kit::window::Window;

/// Whether this client acts on a choice of someone's menu; what opens a
/// submenu shows greyed when it has nothing to offer.
fn acts(choice: MenuChoice) -> bool {
    use MenuChoice as C;
    matches!(
        choice,
        C::Profile
            | C::Message
            | C::Call
            | C::AddFriend
            | C::AcceptFriend
            | C::CancelFriendRequest
            | C::AddNote
            | C::AddNickname
            | C::EditNickname
            | C::Unfriend
            | C::Block
            | C::Ignore
            | C::Unignore
            | C::Unblock
            | C::Pin
            | C::Unpin
            | C::AddFavorite
            | C::RemoveFavorite
            | C::CloseDm
            | C::Unmute
            | C::ServerNickname
            | C::Timeout
            | C::Kick
            | C::Ban
            | C::RemoveTimeout
            | C::TransferOwnership
            | C::RemoveFromGroup
            | C::TransferGroupOwnership
            | C::Mention
            | C::CopyLink
            | C::CopyId
            | C::ServerMute
            | C::ServerDeafen
            | C::Disconnect
            | C::EditServerProfile
    )
}

/// Gives a row of someone's menu, or a conversation's, the submenu its
/// choice opens, built as the menu opens: the roles `user` may be given in
/// the open channel's server, the servers to invite them to, how long to
/// mute their DM for, the user commands `apps` (a room) offers. A row that
/// has none to offer keeps none.
pub fn submenu(
    app: &Application,
    row: &mut Row,
    choice: MenuChoice,
    user: Option<&str>,
    apps: Option<&str>,
) {
    let state = &app.state;
    row.submenu = match choice {
        MenuChoice::Roles => match (state.selected.as_deref(), user) {
            (Some(place), Some(user)) => app
                .role_choices(place, user)
                .into_iter()
                // As Discord's list: a role this account can't give or take
                // shows only while the member holds it, and can't be changed.
                .filter(|choice| choice.grantable || choice.held)
                .map(|choice| Row {
                    check: Check::Box(choice.held),
                    disabled: !choice.grantable,
                    ..Row::plain(Act::Role, choice.role.name).key(choice.role.id)
                })
                .collect(),
            _ => Vec::new(),
        },
        MenuChoice::InviteToServer => user
            .map(|user| {
                app.invite_servers(user)
                    .into_iter()
                    .map(|server| Row::plain(Act::InviteTo, server.name.clone()).key(&server.id))
                    .collect()
            })
            .unwrap_or_default(),
        MenuChoice::Mute => {
            row.click = Some(Act::MuteDm(Muting::Always));
            mute_times_with(Act::MuteDm)
        }
        MenuChoice::Apps => apps
            .map(|room| {
                app.commands_for_target(room, CommandTarget::User)
                    .into_iter()
                    .map(|command| Row {
                        subtitle: Some(command.app_name),
                        ..Row::plain(Act::App, command.name).key(command.command)
                    })
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
}

pub trait WindowMenuPerson {
    /// Opens `user`'s menu at `at`, said to come from `location`.
    fn open_person_menu(&mut self, user: &str, at: (f32, f32), location: &'static str);
    /// A row of someone's menu was chosen; `ticked` is a checkbox row's
    /// new state where the menu showed one.
    fn choose_person(&mut self, user: String, location: &'static str, choice: MenuChoice);
}

impl WindowMenuPerson for Window {
    fn open_person_menu(&mut self, user: &str, at: (f32, f32), location: &'static str) {
        let core = &self.client.app;
        let state = &core.state;
        let mut choices = core.person_choices(user);
        choices.sort_by_key(|choice| discord_rank(*choice));
        let name = state
            .person(user)
            .map_or_else(|| "them".to_owned(), |person| person.name);
        let in_call = state.rooms.iter().any(|room| {
            room.direct && room.person.as_deref() == Some(user) && !room.people.is_empty()
        });
        let developer = self.prefs.developer_mode;
        let mut group = None;
        let rows: Vec<Row> = choices
            .into_iter()
            .filter(|choice| developer || *choice != MenuChoice::CopyId)
            .map(|choice| {
                let text: std::borrow::Cow<'static, str> = match named(choice, &name) {
                    Some(text) => text.into(),
                    None if choice == MenuChoice::Call && in_call => tr("Join call").into(),
                    None => label(choice).into(),
                };
                let starts = group_of(choice);
                let separated = group.replace(starts).is_some_and(|last| last != starts);
                let mut row = Row {
                    danger: danger(choice),
                    separated,
                    subtitle: (choice == MenuChoice::AddNote)
                        .then(|| tr("Only visible to you").to_owned()),
                    ..Row::plain(Act::Person(choice), text)
                };
                submenu(
                    core,
                    &mut row,
                    choice,
                    Some(user),
                    state.selected.as_deref(),
                );
                row.disabled = !(acts(choice) || !row.submenu.is_empty());
                row
            })
            .collect();
        let mut rows = rows;
        if !rows.is_empty() {
            self.plugin_edit_person_rows(user, false, &mut rows);
        }
        if rows.is_empty() {
            return;
        }
        self.areas.menus.menu = Some(Menu {
            location,
            ..Menu::new(at, user, rows)
        });
        // Its Apps follow the permissions as they are now.
        self.client
            .dispatch(Action::Overlay(OverlayAction::AskAppCommands));
    }

    fn choose_person(&mut self, user: String, location: &'static str, choice: MenuChoice) {
        let state = self.client.state();
        // Their DM, for what acts on the conversation.
        let room = state
            .rooms
            .iter()
            .find(|room| room.direct && room.person.as_deref() == Some(user.as_str()))
            .map(|room| room.id.clone());
        let place = self
            .client
            .app
            .member_place(&user)
            .map(str::to_owned)
            .or_else(|| state.selected.clone());
        let ask = |ask| {
            Action::Settings(SettingsAction::AskPerson {
                user: user.clone(),
                ask,
                location,
            })
        };
        let change = |change| {
            Action::Settings(SettingsAction::ChangeRelationship {
                user: user.clone(),
                change,
                location,
            })
        };
        let ask_member = |ask| {
            place.clone().map(|place| {
                Action::Settings(SettingsAction::AskMember {
                    place,
                    user: user.clone(),
                    ask,
                })
            })
        };
        let member = |change| {
            place.clone().map(|place| {
                Action::Settings(SettingsAction::ChangeMember {
                    place,
                    user: user.clone(),
                    change,
                })
            })
        };
        let action = match choice {
            MenuChoice::Profile => Some(Action::ShowProfile {
                user: user.clone(),
                large: true,
            }),
            MenuChoice::Message => Some(Action::MessagePerson(user.clone())),
            MenuChoice::Call => Some(ask(PersonAsk::Call)),
            MenuChoice::AddFriend | MenuChoice::AcceptFriend => {
                Some(Action::Befriend(user.clone()))
            }
            MenuChoice::CancelFriendRequest => Some(Action::RemoveFriendRequest(user.clone())),
            MenuChoice::AddNote => Some(ask(PersonAsk::Note)),
            MenuChoice::AddNickname | MenuChoice::EditNickname => Some(ask(PersonAsk::Nickname)),
            MenuChoice::Unfriend => Some(ask(PersonAsk::Unfriend)),
            MenuChoice::Block => Some(ask(PersonAsk::Block)),
            MenuChoice::Ignore => Some(change(RelationshipChange::Ignore)),
            MenuChoice::Unignore => Some(change(RelationshipChange::Unignore)),
            MenuChoice::Unblock => Some(change(RelationshipChange::Unblock)),
            MenuChoice::Pin | MenuChoice::Unpin => room.map(|room| Action::Pin {
                room,
                pinned: choice == MenuChoice::Pin,
            }),
            MenuChoice::AddFavorite | MenuChoice::RemoveFavorite => room.map(|room| {
                Action::Place(PlaceAction::FavoriteChannel {
                    room,
                    favorite: choice == MenuChoice::AddFavorite,
                })
            }),
            MenuChoice::CloseDm => room.map(Action::CloseDm),
            MenuChoice::Unmute => room.map(|room| {
                Action::Place(PlaceAction::MuteDm {
                    room,
                    muting: Muting::Off,
                })
            }),
            MenuChoice::EditServerProfile => place
                .clone()
                .map(|value| Action::Place(PlaceAction::EditServerProfile(value))),
            MenuChoice::ServerNickname => ask_member(PersonAsk::ServerNickname),
            MenuChoice::Timeout => ask_member(PersonAsk::Timeout),
            MenuChoice::Kick => ask_member(PersonAsk::Kick),
            MenuChoice::Ban => ask_member(PersonAsk::Ban),
            MenuChoice::TransferOwnership => Some(Action::Settings(SettingsAction::Ownership(
                OwnershipInput::Transfer(user.clone()),
            ))),
            // Discord's client removes them at once, with nothing asked first.
            MenuChoice::RemoveFromGroup => Some(Action::Settings(SettingsAction::RemoveFromGroup(
                user.clone(),
            ))),
            MenuChoice::TransferGroupOwnership => Some(ask(PersonAsk::TransferGroupOwnership)),
            MenuChoice::RemoveTimeout => member(MemberChange::Timeout {
                until_ms: None,
                reason: String::new(),
            }),
            MenuChoice::ServerMute => member(MemberChange::ServerMute(true)),
            MenuChoice::ServerDeafen => member(MemberChange::ServerDeafen(true)),
            MenuChoice::Disconnect => member(MemberChange::Move(None)),
            MenuChoice::Mention => Some(Action::Settings(SettingsAction::MentionPerson(
                user.clone(),
            ))),
            _ => None,
        };
        match choice {
            MenuChoice::CopyLink => self.areas.menus.copy = Some(network_link(&user)),
            MenuChoice::CopyId => self.areas.menus.copy = Some(network_id(&user).to_owned()),
            _ => {}
        }
        if let Some(action) = action {
            self.dispatch(action);
        }
    }
}
