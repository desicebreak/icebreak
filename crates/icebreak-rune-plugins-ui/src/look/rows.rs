//! A menu's rows with the plugins' changes: its built-in rows hidden,
//! relabelled or moved, and the rows plugins add after them.
//!
//! The place, person and message menus have their own row types; each gives
//! [`Editable`] so one pass (`edit_rows`) serves them all.

use icebreak_text::i18n::tr;
use std::borrow::Cow;

use icebreak_app_state::MenuChoice;
use icebreak_plugins_ui::ui::{self, Subject, Target, UiOverrides};

use super::Editable;
use icebreak_rune_kit::ui::menu::{Act, Row};

/// Splits what a plugin's added row keeps in its `key`: its id, what the
/// menu was about, and `emoji` when that is an emoji's markup.
pub(super) const SEPARATOR: char = '\u{1f}';

impl Editable for Row {
    fn name(&self) -> Option<&'static str> {
        row_name(&self.act)
    }

    fn relabel(&mut self, label: &str, credit: String) {
        self.label = Cow::Owned(label.to_owned());
        if self.subtitle.is_none() {
            self.subtitle = Some(credit);
        }
    }
}

/// The rows `target`'s menu gains, under a line, after its own.
pub(super) fn added_rows(
    overrides: &UiOverrides,
    target: Target,
    subject: &Subject<'_>,
    about: &str,
) -> Vec<Row> {
    // An emoji by its one id, `name:id` (or the character): a plugin hears
    // what it is, not only its markup.
    let (about, emoji) = match target {
        Target::Emoji => match icebreak_plugin_api::shapes::emoji(about) {
            Some(view) => (view.key, true),
            None => (about.to_owned(), false),
        },
        _ => (about.to_owned(), false),
    };
    overrides
        .added
        .iter()
        .filter(|(added, _)| added.target.covers(target) && added.when.matches(subject))
        .filter_map(|(added, index)| {
            let plugin = overrides.plugins.get(*index)?;
            let mut key = format!(
                "{}{SEPARATOR}{about}",
                UiOverrides::row_id(*index, &added.action)
            );
            if emoji {
                key.push(SEPARATOR);
                key.push_str("emoji");
            }
            Some(Row {
                separated: true,
                // Whose row it is, so no plugin's row passes for Icebreak's own.
                subtitle: Some(plugin.name.clone()),
                key,
                icon: added.icon.and_then(crate::kit_icons::kit_icon),
                ..Row::plain(Act::Plugin, added.label.clone())
            })
        })
        .collect()
}

/// Applies the plugins' changes to `target`'s built-in rows: a row hidden,
/// relabelled (its plugin named under it, so no row passes for Icebreak's own
/// words), or moved before or after another. Only the rows in
/// `ui::EDITABLE_ROWS` are touched.
pub fn edit_rows<R: Editable>(
    overrides: &UiOverrides,
    target: Target,
    subject: &Subject<'_>,
    rows: &mut Vec<R>,
) {
    for (change, plugin) in &overrides.rows {
        if !change.target.covers(target) || !change.when.matches(subject) {
            continue;
        }
        let Some(at) = rows
            .iter()
            .position(|row| row.name() == Some(change.row.as_str()))
        else {
            continue;
        };
        if change.hide {
            rows.remove(at);
            continue;
        }
        if let Some(label) = &change.label
            && let Some(name) = overrides.plugins.get(*plugin)
        {
            rows[at].relabel(
                label,
                icebreak_text::i18n::fill(tr("Renamed by the {} plugin"), &[&name.name]),
            );
        }
        if let Some(place) = &change.place {
            let (anchor, after) = match place {
                ui::Place::Before(anchor) => (anchor, false),
                ui::Place::After(anchor) => (anchor, true),
            };
            if !ui::EDITABLE_ROWS.contains(&anchor.as_str()) {
                continue;
            }
            let row = rows.remove(at);
            match rows
                .iter()
                .position(|other| other.name() == Some(anchor.as_str()))
            {
                Some(other) => rows.insert(if after { other + 1 } else { other }, row),
                // The anchor isn't in this menu: the row stays where it was.
                None => rows.insert(at, row),
            }
        }
    }
}

/// The id a manifest names a built-in row by (`ui::EDITABLE_ROWS`), when the
/// row is one a plugin may change.
fn row_name(act: &Act) -> Option<&'static str> {
    use MenuChoice as C;
    let name = match act {
        Act::Place(choice) | Act::Person(choice) => match choice {
            C::MarkRead => "mark-read",
            C::JoinVoice => "join-voice",
            C::OpenChat => "open-chat",
            C::Profile => "profile",
            C::Message => "message",
            C::Pin => "pin",
            C::Unpin => "unpin",
            C::Call => "call",
            C::AddNote => "add-note",
            C::AddNickname => "add-nickname",
            C::EditNickname => "edit-nickname",
            C::CloseDm => "close-dm",
            C::InviteToServer => "invite-to-server",
            C::Ignore => "ignore",
            C::Unignore => "unignore",
            C::Mute => "mute",
            C::Unmute => "unmute",
            C::CopyLink => "copy-link",
            C::CopyId => "copy-id",
            C::Mention => "mention",
            C::ServerNickname => "server-nickname",
            C::Roles => "roles",
            C::ChannelMute => "channel-mute",
            C::ChannelNotifications => "channel-notifications",
            C::MuteServer => "mute-server",
            C::UnmuteServer => "unmute-server",
            C::ServerNotifications => "server-notifications",
            C::HideMuted => "hide-muted",
            C::ShowAllChannels => "show-all-channels",
            C::Invite => "invite",
            C::PinChannel => "pin-channel",
            C::UnpinChannel => "unpin-channel",
            C::AddToChannelList => "add-to-channel-list",
            C::RemoveFromChannelList => "remove-from-channel-list",
            C::UnfollowCategory => "unfollow-category",
            C::JoinThread => "join-thread",
            C::LeaveThread => "leave-thread",
            C::EditThread => "edit-thread",
            C::EditThreadTags => "edit-thread-tags",
            C::CloseThread => "close-thread",
            C::ReopenThread => "reopen-thread",
            C::ExpandThread => "expand-thread",
            C::SearchThread => "search-thread",
            C::ThreadPins => "thread-pins",
            C::CreateChannel => "create-channel",
            C::CreateCategory => "create-category",
            C::EditChannel => "edit-channel",
            C::ServerSettings => "server-settings",
            _ => return None,
        },
        Act::ShowAll => "show-all-channels",
        _ => return None,
    };
    ui::EDITABLE_ROWS.contains(&name).then_some(name)
}
