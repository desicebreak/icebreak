//! A Discord server's settings, over the dimmed window: the pages this
//! account may change down the left under Discord's groups, headed by the
//! server's name, with Delete Server last for its owner; the open page on
//! the right, and Discord's bar over its foot once its draft differs from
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
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, row, text};

use icebreak_rune_kit::widgets::{Kind, line, small_button};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

/// A page's name in the column, and the group it's under.
fn section_look(section: SettingsSection) -> (&'static str, &'static str) {
    match section {
        SettingsSection::Profile => (tr("Server Profile"), ""),
        SettingsSection::Engagement => (tr("Engagement"), ""),
        SettingsSection::BoostPerks => (tr("Boost Perks"), ""),
        SettingsSection::Emoji => (tr("Emoji"), tr("EXPRESSION")),
        SettingsSection::Stickers => (tr("Stickers"), tr("EXPRESSION")),
        SettingsSection::Soundboard => (tr("Soundboard"), tr("EXPRESSION")),
        SettingsSection::Members => (tr("Members"), tr("PEOPLE")),
        SettingsSection::Roles => (tr("Roles"), tr("PEOPLE")),
        SettingsSection::Invites => (tr("Invites"), tr("PEOPLE")),
        SettingsSection::Integrations => (tr("Integrations"), tr("APPS")),
        SettingsSection::Safety => (tr("Safety Setup"), tr("MODERATION")),
        SettingsSection::AuditLog => (tr("Audit Log"), tr("MODERATION")),
        SettingsSection::Bans => (tr("Bans"), tr("MODERATION")),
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
    let mut page = col().w_full().padding(24.0).gap(20.0);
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
    let mut right = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
        .child(
            row()
                .w_full()
                .h(52.0)
                .px(20.0)
                .items_center()
                .child(el_grow())
                .child(icebreak_rune_kit::sheet::close(
                    w,
                    "server-settings/close",
                    tr("Server settings"),
                    |w| w.dispatch(Action::Settings(SettingsAction::CloseServerSettings)),
                )),
        )
        .child(
            col()
                .key("server-settings/body")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(page),
        );
    if (core.changed() || core.saving) && !core.immediate() {
        right = right.child(bar(w, core));
    }
    let card = if w.compact() {
        icebreak_rune_kit::mobile::sections(
            w,
            "server-settings",
            nav(w, core),
            right,
            w.mobile.detail,
        )
    } else {
        row()
            .key("server-settings")
            .w(900.0)
            .h(640.0)
            .max_w_full()
            .radius(12.0)
            .fill(look.chat)
            .child(nav(w, core))
            .child(right)
    };
    let mut layers = rune::el()
        .key("server-settings/layers")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(over(look, card).key("server-settings/backdrop"));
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

fn el_grow() -> El {
    rune::el().grow(1.0)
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
        .map(|known| known.name.to_uppercase())
        .unwrap_or_default();
    let mut column = col()
        .key("server-settings/nav")
        .w(w.side(220.0))
        .h_full()
        .padding(12.0)
        .gap(2.0)
        .fill(look.rail)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(nav_heading(look, &name));
    let mut group = "";
    for section in app.settings_sections(&core.server) {
        let (label, heading) = section_look(section);
        if section == SettingsSection::Template {
            column = column.child(line(look));
        } else if heading != group {
            group = heading;
            if !heading.is_empty() {
                column = column.child(nav_heading(look, heading));
            }
        }
        let active = core.section == section;
        column = column.child(nav_row(
            look,
            format!("server-settings/nav/{}", section_key(section)),
            label,
            active,
            false,
            move |w| {
                w.server_settings_ui.open = None;
                w.mobile.detail = true;
                w.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
                    section,
                )));
            },
        ));
    }
    if app.may_give_up(&core.server) {
        column = column.child(line(look)).child(nav_row(
            look,
            "server-settings/nav/delete".to_owned(),
            tr("Delete Server"),
            false,
            true,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::Ownership(
                    OwnershipInput::Delete,
                )));
            },
        ));
    }
    column
}

fn nav_heading(look: &icebreak_rune_kit::look::Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::HEADING)
        .color(look.muted)
        .w_full()
        .pt(12.0)
        .pb(4.0)
        .px(10.0)
        .truncate()
}

fn nav_row(
    look: &icebreak_rune_kit::look::Look,
    key: String,
    label: &str,
    active: bool,
    danger: bool,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .h(32.0)
        .px(10.0)
        .items_center()
        .radius(6.0)
        .fill(if active { look.active } else { look.rail })
        .hover(look.hover)
        .on_press(press)
        .child(
            text(label.to_owned())
                .font(if active { type_::NAME } else { type_::ROW })
                .color(if danger {
                    look.danger
                } else if active {
                    look.text
                } else {
                    look.secondary
                })
                .truncate(),
        )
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
    col()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(look.rail.alpha(0.75))
        .center()
        .child(card)
}
