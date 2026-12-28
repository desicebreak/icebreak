//! A Discord server's settings, over the dimmed window: the pages this
//! account may change down the left under Discord's groups, headed by the
//! server's name, with Delete Server last for its owner; the open page on
//! the right, in the frame Settings has, and Discord's bar over its foot once its draft differs from
//! what Discord has. Leaving with changes nudges the bar instead.
//!
//! What each page holds, and what this account may do there, is the core's
//! (`ServerSettings`, opened by `SettingsAction::OpenServerSettings`); the window
//! keeps only the fields being typed in and which dropdown is open
//! ([`ServerSettingsUi`]), and lets go of them as the settings close.

mod audit;
mod expressions;
pub use icebreak_rune_kit::form;
mod general;
mod integrations;
mod invites;
mod moderation;
mod ownership;
mod people;
mod roles;
mod soundboard;
pub mod state;
mod stickers;
mod template;

pub use state::Drop;

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, AuditInput, OwnershipInput, ServerSettings, SettingsAction, SettingsPage,
};
use icebreak_protocol::chat::SettingsSection;
use icebreak_text::i18n::{self, tr};
use rune::{El, col, row, text};

use icebreak_rune_kit::widgets::{Kind, small_button};
use icebreak_rune_kit::{
    look::{rgb, type_},
    sheet,
    window::Window,
};

pub(crate) fn contains_lower(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let needle = needle_lower.as_bytes();
        return haystack
            .as_bytes()
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle));
    }
    haystack.char_indices().any(|(start, _)| {
        let mut hay_chars = haystack[start..].chars().flat_map(char::to_lowercase);
        needle_lower.chars().all(|nc| hay_chars.next() == Some(nc))
    })
}

/// A page's name in the column, and the group it's under.
fn section_look(section: SettingsSection) -> (&'static str, &'static str) {
    match section {
        SettingsSection::Profile => (tr("Server Profile"), ""),
        SettingsSection::Engagement => (tr("Engagement"), ""),
        SettingsSection::BoostPerks => (tr("Boost Perks"), ""),
        SettingsSection::Emoji => (tr("Emoji"), tr("Expression")),
        SettingsSection::Stickers => (tr("Stickers"), tr("Expression")),
        SettingsSection::Soundboard => (tr("Soundboard"), tr("Expression")),
        SettingsSection::Members => (tr("Members"), tr("People")),
        SettingsSection::Roles => (tr("Roles"), tr("People")),
        SettingsSection::Invites => (tr("Invites"), tr("People")),
        SettingsSection::Integrations => (tr("Integrations"), tr("Apps")),
        SettingsSection::Safety => (tr("Safety Setup"), tr("Moderation")),
        SettingsSection::AuditLog => (tr("Audit Log"), tr("Moderation")),
        SettingsSection::Bans => (tr("Bans"), tr("Moderation")),
        SettingsSection::Template => (tr("Server Template"), ""),
    }
}

fn section_key(section: SettingsSection) -> &'static str {
    match section {
        SettingsSection::Profile => "profile",
        SettingsSection::Engagement => "engagement",
        SettingsSection::BoostPerks => "boost",
        SettingsSection::Emoji => "emoji",
        SettingsSection::Stickers => "stickers",
        SettingsSection::Soundboard => "soundboard",
        SettingsSection::Members => "members",
        SettingsSection::Roles => "roles",
        SettingsSection::Invites => "invites",
        SettingsSection::Integrations => "integrations",
        SettingsSection::Safety => "safety",
        SettingsSection::AuditLog => "audit-log",
        SettingsSection::Bans => "bans",
        SettingsSection::Template => "template",
    }
}

/// The settings over the dimmed window, with what's open over them.
pub fn view(w: &Window, core: &ServerSettings) -> El {
    let look = &w.look;
    let mut page = col().w_full().gap(20.0);
    if core.loading() {
        page = page.child(form::note(look, tr("Loading...")));
    }
    if let Some(shown) = &core.page {
        page = page.child(match shown {
            SettingsPage::Profile(page) => general::profile(w, core, page),
            SettingsPage::Engagement(page) => general::engagement(w, core, page),
            SettingsPage::BoostPerks(page) => general::boost(w, core, page),
            SettingsPage::Members(page) => people::members(w, core, page),
            SettingsPage::Invites(page) => invites::invites(w, core, page),
            SettingsPage::Safety(page) => moderation::safety(w, core, page),
            SettingsPage::AuditLog(page) => audit::audit_log(w, page),
            SettingsPage::Bans(page) => moderation::bans(w, page),
            SettingsPage::Roles(page) => roles::roles(w, core, page),
            SettingsPage::Emoji(page) => expressions::emoji(w, core, page),
            SettingsPage::Stickers(page) => stickers::stickers(w, core, page),
            SettingsPage::Soundboard(page) => soundboard::soundboard(w, core, page),
            SettingsPage::Integrations(page) => integrations::integrations(w, core, page),
            SettingsPage::Template(page) => template::template(w, page),
        });
    }
    if let Some(problem) = core.problem() {
        page = page.child(form::error(look, &problem));
    }
    if let Some(error) = &core.error {
        page = page.child(form::error(look, error));
    }
    let mut right = sheet::right(look)
        .child(sheet::head(
            w,
            section_look(core.section).0,
            "server-settings/close",
            &i18n::fill(tr("Close {}"), &[&tr("Server settings")]),
            |w| w.dispatch(Action::Settings(SettingsAction::CloseServerSettings)),
        ))
        .child(sheet::section(
            sheet::page(w, "server-settings/body", page),
            section_look(core.section).0,
        ));
    if (core.changed() || core.saving) && !core.immediate() {
        right = right.child(icebreak_rune_kit::motion::bar(bar(w, core)));
    }
    let card = if w.compact() {
        icebreak_rune_kit::mobile::sections(
            w,
            "server-settings",
            tr("Server Settings"),
            nav(w, core),
            right,
            w.mobile.detail,
        )
    } else {
        sheet::card(w, "server-settings", nav(w, core), right)
    };
    let mut layers = rune::el()
        .key("server-settings/layers")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(sheet::backdrop(w, "server-settings/backdrop", card));
    match &core.page {
        Some(SettingsPage::Bans(page)) if page.open.is_some() => {
            layers = layers.child(moderation::ban_dialog(w, core, page));
        }
        Some(SettingsPage::Invites(page)) if page.security.is_some() => {
            layers = layers.child(invites::security_dialog(w, page));
        }
        Some(SettingsPage::Integrations(page)) if page.confirm.is_some() => {
            layers = layers.child(integrations::confirm_delete_dialog(w, page));
        }
        Some(SettingsPage::Template(page)) if page.confirm => {
            layers = layers.child(template::confirm_delete_dialog(w, page));
        }
        Some(SettingsPage::Emoji(page)) if page.upload.is_some() => {
            layers = layers.child(expressions::emoji_upload_dialog(w, page));
        }
        Some(SettingsPage::Stickers(page)) if page.draft.is_some() => {
            layers = layers.child(stickers::sticker_dialog(w, page));
        }
        Some(SettingsPage::Soundboard(page)) if page.draft.is_some() => {
            layers = layers.child(soundboard::sound_dialog(w, page));
        }
        Some(SettingsPage::Soundboard(page)) if page.confirm.is_some() => {
            layers = layers.child(soundboard::confirm_delete_dialog(w, page));
        }
        Some(SettingsPage::Roles(page)) if page.confirm.is_some() => {
            layers = layers.child(roles::confirm_dialog(w, page));
        }
        Some(SettingsPage::Roles(page)) if page.adding.is_some() => {
            layers = layers.child(roles::add_members_dialog(w, page));
        }
        _ => {}
    }
    if let Some(ownership) = &core.ownership {
        layers = layers.child(ownership::dialog(w, core, ownership));
    }
    layers
}

/// The pages' column: the server's name over the pages this account may
/// change, under Discord's groups, then Delete Server for its owner. A
/// heading with nothing under it goes.
fn nav(w: &Window, core: &ServerSettings) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let name = app
        .state
        .servers
        .iter()
        .find(|known| known.id == core.server)
        .map(|known| known.name.as_str())
        .unwrap_or_default();
    let mut list = col()
        .w_full()
        .gap(4.0)
        .child(sheet::nav_heading(look, name));
    let mut group = "";
    for section in app.settings_sections(&core.server) {
        let (label, heading) = section_look(section);
        if section == SettingsSection::Template {
            list = list.child(sheet::nav_divider(look));
        } else if heading != group {
            group = heading;
            if !heading.is_empty() {
                list = list
                    .child(sheet::nav_divider(look))
                    .child(sheet::nav_heading(look, heading));
            }
        }
        let active = core.section == section;
        let key = format!("server-settings/nav/{}", section_key(section));
        list = list.child(sheet::nav_row(w, key, label, None, active, false).on_press(
            move |w: &mut Window| {
                w.server_settings_ui.open = None;
                w.mobile.detail = true;
                w.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
                    section,
                )));
            },
        ));
    }
    if app.may_give_up(&core.server) {
        let key = "server-settings/nav/delete".to_owned();
        list = list.child(sheet::nav_divider(look)).child(
            sheet::nav_row(w, key, tr("Delete Server"), None, false, true).on_press(
                |w: &mut Window| {
                    w.dispatch(Action::Settings(SettingsAction::Ownership(
                        OwnershipInput::Delete,
                    )));
                },
            ),
        );
    }
    sheet::sidebar(w).child(icebreak_rune_kit::mobile::section_list(
        "server-settings/nav",
        list,
    ))
}

/// Discord's bar: Reset and Save Changes, redder each time leaving was
/// refused.
fn bar(w: &Window, core: &ServerSettings) -> El {
    let look = &w.look;
    let ground = if core.nudge > 0 {
        rgb(0xda373c)
    } else {
        look.rail
    };
    let save = if core.saving {
        tr("Saving...")
    } else {
        tr("Save Changes")
    };
    let mut save_button = row()
        .key("server-settings/save")
        .role("button")
        .label(save)
        .focusable(core.ready())
        .h(34.0)
        .px(16.0)
        .center()
        .radius(6.0)
        .fill(rgb(0x248046).alpha(if core.ready() { 1.0 } else { 0.5 }))
        .child(text(save.to_owned()).font(type_::ROW).color(rgb(0xffffff)));
    if core.ready() {
        save_button = save_button.on_press(|w: &mut Window| {
            w.dispatch(Action::Settings(SettingsAction::SaveServerSettings));
        });
    }
    row()
        .key("server-settings/bar")
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .items_center()
        .fill(ground)
        .child(
            text(tr("Careful — you have unsaved changes!").to_owned())
                .font(type_::NAME)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(small_button(
            look,
            "server-settings/reset",
            tr("Reset"),
            Kind::Plain,
            |w| w.dispatch(Action::Settings(SettingsAction::UndoServerSettings)),
        ))
        .child(save_button)
}

/// The audit log's filters and the ban dialog share these.
pub(super) fn audit(input: AuditInput) -> Action {
    Action::Settings(SettingsAction::AuditLog(input))
}

/// Something over the dimmed window, in its middle.
pub fn over(look: &icebreak_rune_kit::look::Look, card: El) -> El {
    icebreak_rune_kit::motion::layer(
        col()
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(look.rail.alpha(0.75))
            .center()
            .child(icebreak_rune_kit::motion::dialog(card)),
    )
}
