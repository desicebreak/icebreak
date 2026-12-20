//! The rows plugins add to the menus of the window's other surfaces: a
//! message's, the composer's and its attach menu, a picture's, a sticker's,
//! an emoji's and a role's, and the edits they make to a message's own rows.

#[cfg(feature = "plugins")]
use crate::areas::plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_core::{
    chat::ChatMessage,
    plugins::ui::{NetworkName, Subject, Target},
};

use super::{
    Editable, Surface,
    rows::{added_rows, edit_rows},
};
use icebreak_rune_kit::{ui::menu::Row, window::Window};

fn target(surface: Surface) -> Target {
    match surface {
        Surface::Composer => Target::Composer,
        Surface::Attach => Target::Attach,
        Surface::Image => Target::Image,
        Surface::Sticker => Target::Sticker,
        Surface::Emoji => Target::Emoji,
        Surface::Role => Target::Role,
        Surface::Tab => Target::Tab,
    }
}

pub(crate) trait WindowPluginsLookSurfaces {
    /// The subject of a menu that is about where it is: the open room, with
    /// nothing said of a message or a person.
    fn plugin_room_subject<'a>(&self, granted: &'a [&'static str]) -> Subject<'a>;
    /// The rows plugins add to `surface`'s menu, about `about` (the room, a
    /// picture as `<message>:<index>`, a sticker's or role's id, an emoji's
    /// markup).
    fn plugin_surface_rows(&self, surface: Surface, about: &str) -> Vec<Row>;
    /// Opens a menu of the rows plugins add about `about`, at `at`, for a
    /// surface Icebreak has no menu of its own for (an emoji, a role, a tab);
    /// nothing when no plugin adds one.
    fn open_plugin_rows(&mut self, surface: Surface, about: &str, at: (f32, f32));
    /// A message's menu with the plugins' changes: its built-in rows hidden,
    /// relabelled or moved, and the rows they add (a voice message's own as
    /// well), which the caller puts last.
    fn plugin_edit_message_rows<R: Editable>(
        &self,
        message: &ChatMessage,
        rows: &mut Vec<R>,
    ) -> Vec<Row>;
}

impl WindowPluginsLookSurfaces for Window {
    fn plugin_room_subject<'a>(&self, granted: &'a [&'static str]) -> Subject<'a> {
        let state = self.client.state();
        let room = state.selected_room();
        Subject {
            network: match room.map(|room| room.network) {
                Some(icebreak_core::network::Network::Discord) => NetworkName::Discord,
                _ => NetworkName::Matrix,
            },
            own: false,
            dm: room.is_some_and(|room| room.direct),
            has_attachment: false,
            has_embeds: false,
            voice: false,
            is_bot: false,
            roles: &[],
            granted,
        }
    }

    fn plugin_surface_rows(&self, surface: Surface, about: &str) -> Vec<Row> {
        let Some(overrides) = self.plugins_ui.look.overrides.as_deref() else {
            return Vec::new();
        };
        let granted = self
            .client
            .state()
            .selected
            .as_deref()
            .map(|place| self.plugin_granted(place))
            .unwrap_or_default();
        let subject = self.plugin_room_subject(&granted);
        added_rows(overrides, target(surface), &subject, about)
    }

    fn open_plugin_rows(&mut self, surface: Surface, about: &str, at: (f32, f32)) {
        let mut rows = self.plugin_surface_rows(surface, about);
        let Some(first) = rows.first_mut() else {
            return;
        };
        first.separated = false;
        self.areas.menus.menu = Some(icebreak_rune_kit::ui::menu::Menu::new(at, about, rows));
    }

    fn plugin_edit_message_rows<R: Editable>(
        &self,
        message: &ChatMessage,
        rows: &mut Vec<R>,
    ) -> Vec<Row> {
        let Some(overrides) = self.plugins_ui.look.overrides.as_deref() else {
            return Vec::new();
        };
        let state = self.client.state();
        let room = state.selected_room();
        let granted = state
            .selected
            .as_deref()
            .map(|place| self.plugin_granted(place))
            .unwrap_or_default();
        // The author's roles where the member list knows them, for `when.role`.
        let author = icebreak_core::discord::sender_user(&message.sender)
            .and_then(|user| state.person(user));
        let subject = Subject {
            network: match room.map(|room| room.network) {
                Some(icebreak_core::network::Network::Discord) => NetworkName::Discord,
                _ => NetworkName::Matrix,
            },
            own: message.own,
            dm: room.is_some_and(|room| room.direct),
            has_attachment: !message.attachments.is_empty(),
            has_embeds: !message.embeds.is_empty(),
            voice: room.is_some_and(|room| room.voice),
            is_bot: message.bot,
            roles: author.as_ref().map_or(&[][..], |member| &member.roles[..]),
            granted: &granted,
        };
        edit_rows(overrides, Target::Message, &subject, rows);
        let mut added = added_rows(overrides, Target::Message, &subject, &message.item);
        // A voice message's rows are about its recording, its first
        // attachment, named as a picture is (`<message>:0`).
        if message.voice.is_some() {
            added.extend(added_rows(
                overrides,
                Target::VoiceMessage,
                &subject,
                &format!("{}:0", message.item),
            ));
        }
        added
    }
}

pub(crate) trait WindowPluginsLookSurfaces2 {
    /// The rows plugins add to the menu of a message's picture
    /// (`<message>:<index>`), or of its sticker (by the sticker's id); none
    /// for a video.
    fn plugin_media_rows(&self, item: &str, index: usize) -> Vec<Row>;
}

impl WindowPluginsLookSurfaces2 for Window {
    fn plugin_media_rows(&self, item: &str, index: usize) -> Vec<Row> {
        let Some(message) = self.client.state().message(item) else {
            return Vec::new();
        };
        let Some(file) = message.attachments.get(index) else {
            return Vec::new();
        };
        if file.placement == icebreak_core::chat::Placement::Sticker {
            let id = file
                .url
                .as_deref()
                .and_then(icebreak_plugin_api::event::StickerView::id_of);
            return match id {
                Some(id) => self.plugin_surface_rows(Surface::Sticker, id),
                None => Vec::new(),
            };
        }
        if file.video {
            return Vec::new();
        }
        self.plugin_surface_rows(Surface::Image, &format!("{}:{index}", message.item))
    }
}

/// What a menu's row id starts with when a plugin's row is in a menu Rune
/// builds from ids.
const FIELD_ROW: &str = "plugin:";

pub(crate) trait WindowPluginsLookSurfaces3 {
    /// The composer's own menu with the rows plugins add to it, after a line.
    fn plugin_field_menu(&self, menu: rune::PopupMenu) -> rune::PopupMenu;
    /// An item of the composer's menu was picked: a plugin's row tells its
    /// plugin.
    fn plugin_field_picked(&mut self, id: &str);
}

impl WindowPluginsLookSurfaces3 for Window {
    fn plugin_field_menu(&self, menu: rune::PopupMenu) -> rune::PopupMenu {
        let Some(room) = self.client.state().selected.clone() else {
            return menu;
        };
        let rows = self.plugin_surface_rows(Surface::Composer, &room);
        if rows.is_empty() {
            return menu;
        }
        let mut menu = menu.separator();
        for added in rows {
            let credit = added.subtitle.as_deref().unwrap_or_default();
            menu = menu.item(rune::PopupItem::new(
                format!("{FIELD_ROW}{}", added.key),
                format!("{} \u{b7} {credit}", added.label),
            ));
        }
        menu
    }

    fn plugin_field_picked(&mut self, id: &str) {
        if let Some(key) = id.strip_prefix(FIELD_ROW) {
            self.plugin_menu_row(key);
        }
    }
}

pub(crate) trait WindowPluginsLookSurfaces4 {
    /// Whether any plugin adds rows to `surface`'s menu, which is a cheap test
    /// for a view that would otherwise build them for every element.
    fn plugin_adds_to(&self, surface: Surface) -> bool;
    /// `chip`, a reaction's, with a right click that opens the rows plugins
    /// add to an emoji's menu, when any do.
    fn plugin_emoji_chip(&self, chip: rune::El, key: &str) -> rune::El;
}

impl WindowPluginsLookSurfaces4 for Window {
    fn plugin_adds_to(&self, surface: Surface) -> bool {
        let target = target(surface);
        self.plugins_ui
            .look
            .overrides
            .as_deref()
            .is_some_and(|overrides| {
                overrides
                    .added
                    .iter()
                    .any(|(added, _)| added.target == target)
            })
    }

    fn plugin_emoji_chip(&self, chip: rune::El, key: &str) -> rune::El {
        if !self.plugin_adds_to(Surface::Emoji) {
            return chip;
        }
        let key = key.to_owned();
        chip.on_secondary_press(move |w: &mut Window, press, _| {
            w.open_plugin_rows(Surface::Emoji, &key, (press.x, press.y));
        })
    }
}

pub(crate) trait WindowPluginsLookSurfaces5 {
    /// `line`, a role in a profile, with a right click that opens the rows
    /// plugins add to a role's menu, when any do. A role is named
    /// `<server>:<role>`, the server the open conversation is in, so a plugin
    /// can read the server's roles; the role's id alone outside one.
    fn plugin_role_line(&self, line: rune::El, role: &str) -> rune::El;
}

impl WindowPluginsLookSurfaces5 for Window {
    fn plugin_role_line(&self, line: rune::El, role: &str) -> rune::El {
        if !self.plugin_adds_to(Surface::Role) {
            return line;
        }
        let about = match self
            .client
            .state()
            .selected
            .as_deref()
            .and_then(icebreak_core::discord::parse_room)
            .filter(|(server, _)| *server != icebreak_core::discord::DM_GUILD)
        {
            Some((server, _)) => format!("{server}:{role}"),
            None => role.to_owned(),
        };
        line.on_secondary_press(move |w: &mut Window, press, _| {
            w.open_plugin_rows(Surface::Role, &about, (press.x, press.y));
        })
    }
}
