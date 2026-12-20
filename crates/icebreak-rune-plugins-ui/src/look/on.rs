//! The plugin build's half of [`super`].

use icebreak_app_account::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use std::{collections::BTreeSet, sync::Arc};

use icebreak_app_state::{Action, OverlayAction};
use icebreak_model::chat::Permission;
use icebreak_plugins_ui::{
    Input, Manifest,
    ui::{self, Checked, NetworkName, Subject, Target, UiOverrides},
};
use rune::{El, row, text};

use super::{
    Part, PlaceKind,
    rows::{SEPARATOR, added_rows, edit_rows},
};
use icebreak_rune_kit::{look::type_, ui::menu::Row, window::Window};

/// What these plugins' manifests ask of the interface, or nothing when none
/// changes it.
fn overrides(manifests: &[Manifest]) -> Option<Arc<UiOverrides>> {
    let checked: Vec<Checked> = manifests.iter().map(ui::check).collect();
    for plugin in checked.iter().filter(|plugin| !plugin.refused.is_empty()) {
        tracing::warn!(
            plugin = %plugin.id,
            refused = plugin.refused.len(),
            "some of a plugin's changes to the interface were refused"
        );
    }
    let (overrides, conflicts) = ui::derive(&checked, &Default::default());
    for conflict in &conflicts {
        tracing::warn!(
            kept = %conflict.kept,
            lost = %conflict.lost,
            "two plugins change the same part of the interface"
        );
    }
    overrides
}

/// The overrides with what the running plugins asked for (`ui.hide_parts`)
/// laid over them, leaving out a plugin whose changes to Icebreak's look the
/// person turned off.
fn with_asked(
    overrides: Option<Arc<UiOverrides>>,
    hidden: &[(ui::Part, String)],
    colours: &[(&'static str, u32, String)],
    looks_off: &BTreeSet<String>,
) -> Option<Arc<UiOverrides>> {
    let hidden: Vec<ui::Part> = hidden
        .iter()
        .filter(|(_, plugin)| !looks_off.contains(plugin))
        .map(|(part, _)| *part)
        .collect();
    let colours: Vec<_> = colours
        .iter()
        .filter(|(_, _, plugin)| !looks_off.contains(plugin))
        .collect();
    if hidden.is_empty() && colours.is_empty() {
        return overrides;
    }
    let mut merged = overrides.map_or_else(UiOverrides::default, |overrides| (*overrides).clone());
    for part in hidden {
        merged.hide(part);
    }
    // A colour a manifest sets keeps over a running plugin's; a plugin that
    // sets one and declares no `ui` joins the names.
    for (token, colour, plugin) in colours {
        if merged.colours.iter().any(|(set, _, _)| set == token) {
            continue;
        }
        let index = match merged.plugins.iter().position(|name| name.id == *plugin) {
            Some(index) => index,
            None => {
                merged.plugins.push(ui::PluginName {
                    id: plugin.clone(),
                    name: plugin.clone(),
                });
                merged.plugins.len() - 1
            }
        };
        merged.colours.push((token, *colour, index));
    }
    Some(Arc::new(merged))
}

fn part(part: Part) -> ui::Part {
    match part {
        Part::TimelineTyping => ui::Part::TimelineTyping,
        Part::MessageReply => ui::Part::MessageReply,
        Part::MessageReact => ui::Part::MessageReact,
        Part::MessageMore => ui::Part::MessageMore,
        Part::AccountIdentity => ui::Part::AccountIdentity,
        Part::TimelineIntro => ui::Part::TimelineIntro,
        Part::ComposerGif => ui::Part::ComposerGif,
        Part::ComposerSticker => ui::Part::ComposerSticker,
        Part::ComposerEmoji => ui::Part::ComposerEmoji,
        Part::ComposerPlus => ui::Part::ComposerPlus,
        Part::Rail => ui::Part::Rail,
        Part::Sidebar => ui::Part::Sidebar,
        Part::Header => ui::Part::Header,
        Part::AccountPanel => ui::Part::AccountPanel,
        Part::Members => ui::Part::Members,
    }
}

fn target(kind: PlaceKind) -> Target {
    match kind {
        PlaceKind::Folder => Target::Folder,
        PlaceKind::Category => Target::Category,
        PlaceKind::Server => Target::Server,
        PlaceKind::ServerHeader => Target::ServerHeader,
        PlaceKind::Dm => Target::Dm,
        PlaceKind::GroupDm => Target::GroupDm,
        PlaceKind::Thread => Target::Thread,
        PlaceKind::Channel => Target::Channel,
    }
}

pub trait WindowPluginsLookOn {
    /// Builds what the enabled plugins ask of the window again, after one was
    /// turned on or off, installed, updated or removed: their changes to the
    /// interface, and their names in the slots, which is what lets their
    /// toasts, banners, dialogs, buttons and badges draw.
    ///
    /// The plugins of the development folder (`ICEBREAK_PLUGINS_DIR`) come
    /// first, then the store's enabled ones; a plugin in both is the
    /// folder's. A plugin turned off keeps its place in the slots with
    /// nothing drawn, so what the others drew stays theirs.
    fn refresh_plugins(&mut self);
    /// Whether the plugins hide `part`.
    fn plugin_hides(&self, hidden: Part) -> bool;
    /// The Discord permissions this account holds at `place` (a server, or a
    /// channel of one), by the names a menu row's `when.permission` uses.
    fn plugin_granted(&self, place: &str) -> Vec<&'static str>;
    /// A place's menu with the plugins' changes: its built-in rows hidden,
    /// relabelled or moved, and the rows they add after them.
    fn plugin_edit_place_rows(&self, kind: PlaceKind, id: &str, rows: &mut Vec<Row>);
    /// Someone's menu with the plugins' changes, and the rows they add to a
    /// profile's own menu when `profile` is where it opened.
    fn plugin_edit_person_rows(&self, user: &str, profile: bool, rows: &mut Vec<Row>);
    /// A plugin's added menu row was chosen: its plugin is told, with what the
    /// menu was about.
    fn plugin_menu_row(&mut self, key: &str);
    /// The buttons plugins add at the foot of the server rail: a `side` tile
    /// each, named by its label and its plugin on hover, so none passes for
    /// Icebreak's own.
    fn plugin_rail_buttons(&self, side: f32) -> Vec<El>;
    /// The buttons plugins add at the end of a conversation's header.
    fn plugin_header_buttons(&self) -> Vec<El>;
    /// A rail item or header button was pressed: its plugin is told, with the
    /// open conversation as its target, as a menu row's is.
    fn plugin_button(&mut self, id: &str);
}

impl WindowPluginsLookOn for Window {
    fn refresh_plugins(&mut self) {
        let found = icebreak_app_state::plugins::load_from_environment();
        // What a development folder's `slots.json` shows, once: a stand-in
        // for what its module would draw, for trying the widgets.
        let previews: Vec<_> = if self.plugins_ui.look.previewed {
            Vec::new()
        } else {
            self.plugins_ui.look.previewed = true;
            found
                .iter()
                .flat_map(icebreak_plugins_ui::preview)
                .collect()
        };
        let mut manifests: Vec<Manifest> = found.into_iter().map(|found| found.manifest).collect();
        let store: Vec<_> = self
            .client
            .app
            .plugin_interfaces()
            .into_iter()
            .filter(|manifest| !manifests.iter().any(|found| found.id == manifest.id))
            .collect();
        manifests.extend(store);
        let names = manifests
            .iter()
            .map(|manifest| ui::PluginName {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
            })
            .collect();
        self.client.app.add_plugin_names(names);
        // A plugin whose changes to Icebreak's look the person turned off
        // keeps its rows and buttons.
        let looks_off: BTreeSet<String> = self.prefs.get("plugin_looks_off").unwrap_or_default();
        for manifest in manifests
            .iter_mut()
            .filter(|manifest| looks_off.contains(&manifest.id))
        {
            manifest.ui = None;
        }
        // A menu row that follows one of its plugin's settings shows only
        // while the setting says so.
        for manifest in manifests
            .iter_mut()
            .filter(|manifest| manifest.menus_follow_settings())
        {
            if let Some(values) = self.client.app.plugin_setting_values(&manifest.id) {
                manifest.keep_menus_for(&values);
            }
        }
        // A plugin turned off where the person is changes nothing of the
        // window there.
        if let Some(slots) = self.client.state().plugin_slots.as_deref() {
            for manifest in manifests
                .iter_mut()
                .filter(|manifest| slots.is_off_here(&manifest.id))
            {
                manifest.ui = None;
            }
        }
        self.plugins_ui.look.overrides = with_asked(
            overrides(&manifests),
            &self.client.app.plugin_hidden_parts(),
            &self.client.app.plugin_colours(),
            &looks_off,
        );
        self.plugins_ui.look.version += 1;
        for output in previews {
            self.client.apply(icebreak_protocol::chat::Event::Plugin(
                icebreak_protocol::chat::PluginEvent::Slot(output),
            ));
        }
    }

    fn plugin_hides(&self, hidden: Part) -> bool {
        self.plugins_ui
            .look
            .overrides
            .as_deref()
            .is_some_and(|overrides| overrides.hides(part(hidden)))
    }

    fn plugin_granted(&self, place: &str) -> Vec<&'static str> {
        const NAMED: [(&str, Permission); 21] = [
            ("create_instant_invite", Permission::CreateInvite),
            ("kick_members", Permission::Kick),
            ("ban_members", Permission::Ban),
            ("moderate_members", Permission::Moderate),
            ("manage_roles", Permission::ManageRoles),
            ("manage_channels", Permission::ManageChannels),
            ("manage_guild", Permission::ManageServer),
            ("change_nickname", Permission::ChangeNickname),
            ("manage_nicknames", Permission::ManageNicknames),
            ("view_channel", Permission::ViewChannel),
            ("send_messages", Permission::SendMessages),
            ("read_message_history", Permission::ReadHistory),
            ("manage_messages", Permission::ManageMessages),
            ("manage_threads", Permission::ManageThreads),
            ("connect", Permission::Connect),
            ("mute_members", Permission::MuteMembers),
            ("deafen_members", Permission::DeafenMembers),
            ("move_members", Permission::MoveMembers),
            ("view_audit_log", Permission::ViewAuditLog),
            ("manage_guild_expressions", Permission::ManageExpressions),
            ("create_events", Permission::CreateEvents),
        ];
        // The names are of a server's role permissions, as Discord's are.
        if !icebreak_model::network::Network::of(place)
            .info()
            .servers
            .contains(icebreak_model::capability::ServerCapability::Roles)
        {
            return Vec::new();
        }
        let core = &self.client.app;
        let mut granted: Vec<&'static str> = NAMED
            .into_iter()
            .filter(|(_, permission)| core.may(place, *permission))
            .map(|(name, _)| name)
            .collect();
        // Discord's administrator holds every permission, so every bit says so.
        if granted.len() == NAMED.len() {
            granted.push("administrator");
        }
        granted
    }

    fn plugin_edit_place_rows(&self, kind: PlaceKind, id: &str, rows: &mut Vec<Row>) {
        let Some(overrides) = self.plugins_ui.look.overrides.clone() else {
            return;
        };
        let state = self.client.state();
        let room = state.rooms.iter().find(|room| room.id == id);
        let granted = self.plugin_granted(id);
        let subject = Subject {
            network: match room.map(|room| room.network) {
                Some(icebreak_model::network::Network::Discord) => NetworkName::Discord,
                _ => NetworkName::Matrix,
            },
            own: false,
            // One-to-one, as `when.dm` says: a group DM's menu is `group_dm`.
            dm: room.is_some_and(|room| room.direct && room.person.is_some()),
            has_attachment: false,
            has_embeds: false,
            voice: room.is_some_and(|room| room.voice),
            is_bot: false,
            roles: &[],
            granted: &granted,
        };
        let target = target(kind);
        edit_rows(&overrides, target, &subject, rows);
        // A server as `servers.list` and `room_selected` name it, the bare
        // guild, rather than the rail's own `discord:<guild>`.
        let named = match target {
            Target::Server | Target::ServerHeader => icebreak_plugin_api::shapes::server(id),
            _ => id,
        };
        rows.extend(added_rows(&overrides, target, &subject, named));
    }

    fn plugin_edit_person_rows(&self, user: &str, profile: bool, rows: &mut Vec<Row>) {
        let Some(overrides) = self.plugins_ui.look.overrides.clone() else {
            return;
        };
        let state = self.client.state();
        let granted = state
            .selected
            .as_deref()
            .map(|place| self.plugin_granted(place))
            .unwrap_or_default();
        let member = state.person(user);
        let room = state.selected_room();
        let subject = Subject {
            network: match room.map(|room| room.network) {
                Some(icebreak_model::network::Network::Discord) => NetworkName::Discord,
                _ => NetworkName::Matrix,
            },
            // The account by its Discord id, as the menu's person is named.
            own: state.discord().user.as_deref() == Some(user)
                || state.primary().signed_in.as_deref() == Some(user),
            dm: room.is_some_and(|room| room.direct),
            has_attachment: false,
            has_embeds: false,
            voice: false,
            is_bot: member.as_ref().is_some_and(|person| person.bot),
            roles: member.as_ref().map_or(&[][..], |person| &person.roles[..]),
            granted: &granted,
        };
        edit_rows(&overrides, Target::User, &subject, rows);
        rows.extend(added_rows(&overrides, Target::User, &subject, user));
        if profile {
            rows.extend(added_rows(&overrides, Target::UserProfile, &subject, user));
        }
    }

    fn plugin_menu_row(&mut self, key: &str) {
        let mut parts = key.split(SEPARATOR);
        let (Some(id), Some(about)) = (parts.next(), parts.next()) else {
            return;
        };
        // An emoji row says what the emoji is, as a reaction's menu does.
        let emoji = (parts.next() == Some("emoji"))
            .then(|| icebreak_plugin_api::shapes::emoji(about))
            .flatten();
        let Some(overrides) = self.plugins_ui.look.overrides.clone() else {
            return;
        };
        if let Some((plugin, action)) = overrides.chosen(id) {
            self.dispatch(Action::Overlay(OverlayAction::PluginInput(Input::Menu {
                plugin: plugin.id.clone(),
                action: action.to_owned(),
                target: about.to_owned(),
                emoji: emoji.map(Box::new),
            })));
        }
    }

    fn plugin_rail_buttons(&self, side: f32) -> Vec<El> {
        let Some(overrides) = self.plugins_ui.look.overrides.as_deref() else {
            return Vec::new();
        };
        let look = &self.look;
        overrides
            .rail
            .iter()
            .enumerate()
            .map(|(at, (button, plugin))| {
                let credit = credit(overrides, *plugin, &button.label);
                let id = UiOverrides::row_id(*plugin, &button.action);
                let face = match button.icon.as_deref().and_then(crate::kit_icons::kit_icon) {
                    Some(icon) => rune::icon(icon, side * 0.5).color(look.text),
                    None => {
                        let initial: String = button.label.chars().take(1).collect();
                        text(initial).font(type_::TITLE).color(look.text)
                    }
                };
                row()
                    .key(format!("rail/plugin/{at}"))
                    .role("button")
                    .label(credit.clone())
                    .help(credit)
                    .focusable(true)
                    .size(side, side)
                    .center()
                    .radius(side / 3.0)
                    .fill(look.chat)
                    .hover(look.hover)
                    .child(face)
                    .on_press(move |w: &mut Window| w.plugin_button(&id))
            })
            .collect()
    }

    fn plugin_header_buttons(&self) -> Vec<El> {
        let Some(overrides) = self.plugins_ui.look.overrides.as_deref() else {
            return Vec::new();
        };
        let look = &self.look;
        overrides
            .header
            .iter()
            .enumerate()
            .map(|(at, (button, plugin))| {
                let credit = credit(overrides, *plugin, &button.label);
                let id = UiOverrides::row_id(*plugin, &button.action);
                // One of the kit's icons takes the label's place.
                let face = match button.icon.as_deref().and_then(crate::kit_icons::kit_icon) {
                    Some(icon) => rune::icon(icon, 16.0).color(look.secondary),
                    None => text(button.label.clone())
                        .font(type_::SMALL)
                        .color(look.secondary),
                };
                row()
                    .key(format!("header/plugin/{at}"))
                    .role("button")
                    .label(credit.clone())
                    .help(credit)
                    .focusable(true)
                    .px(10.0)
                    .h(30.0)
                    .center()
                    .radius(6.0)
                    .fill(look.chat)
                    .hover(look.hover)
                    .child(face)
                    .on_press(move |w: &mut Window| w.plugin_button(&id))
            })
            .collect()
    }

    fn plugin_button(&mut self, id: &str) {
        let target = self
            .client
            .state()
            .selected_room()
            .map_or_else(String::new, |room| room.id.clone());
        self.plugin_menu_row(&format!("{id}{SEPARATOR}{target}"));
    }
}

/// A button's label with its plugin's name.
fn credit(overrides: &UiOverrides, plugin: usize, label: &str) -> String {
    match overrides.plugins.get(plugin) {
        Some(name) => format!("{label} \u{b7} {}", name.name),
        None => label.to_owned(),
    }
}

#[cfg(any(test, feature = "testing"))]
pub trait WindowPluginsLookOnTests {
    /// Takes `manifests` as the enabled plugins' interface changes, as
    /// `refresh_plugins` does with the ones it finds.
    fn use_plugin_manifests(&mut self, manifests: &[Manifest]);
}

#[cfg(any(test, feature = "testing"))]
impl WindowPluginsLookOnTests for Window {
    fn use_plugin_manifests(&mut self, manifests: &[Manifest]) {
        self.plugins_ui.look.overrides = overrides(manifests);
        self.plugins_ui.look.version += 1;
    }
}
