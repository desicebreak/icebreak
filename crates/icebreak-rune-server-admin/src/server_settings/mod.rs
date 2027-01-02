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

mod access;
mod audit;
mod automod;
mod badges;
pub(crate) mod ban_record;
mod bans;
mod boost;
mod chips;
mod columns;
mod community;
mod engagement;
mod expressions;
pub use icebreak_rune_kit::form;
mod grid;
mod integrations;
mod invites;
pub mod live;
mod managing;
mod moderation;
mod ownership;
mod panes;
mod people;
mod profile;
mod roles;
mod soundboard;
pub mod state;
mod stickers;
mod tag;
mod template;

pub use state::Drop;
use state::WindowServerSettingsState;

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, AuditInput, OwnershipInput, ServerSettings, SettingsAction, SettingsPage,
};
use icebreak_model::chat::Permission;
use icebreak_protocol::chat::SettingsSection;
use icebreak_text::i18n::{self, tr};
use rune::{El, Icon, col, row, text};

use icebreak_rune_kit::widgets::{Kind, small_button};
use icebreak_rune_kit::{
    icons,
    look::{rgb, type_},
    sheet,
    window::Window,
};

/// Discord's directory of apps to add to a server.
const APP_DIRECTORY: &str = "https://discord.com/application-directory";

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
        SettingsSection::Tag => (tr("Server Tag"), ""),
        SettingsSection::Engagement => (tr("Engagement"), ""),
        SettingsSection::BoostPerks => (tr("Boost Perks"), ""),
        SettingsSection::Emoji => (tr("Emoji"), tr("Expression")),
        SettingsSection::Stickers => (tr("Stickers"), tr("Expression")),
        SettingsSection::Soundboard => (tr("Soundboard"), tr("Expression")),
        SettingsSection::Members => (tr("Members"), tr("People")),
        SettingsSection::Roles => (tr("Roles"), tr("People")),
        SettingsSection::Invites => (tr("Invites"), tr("People")),
        SettingsSection::Access => (tr("Access"), tr("People")),
        SettingsSection::Integrations => (tr("Integrations"), tr("Apps")),
        SettingsSection::Safety => (tr("Safety Setup"), tr("Moderation")),
        SettingsSection::AuditLog => (tr("Audit Log"), tr("Moderation")),
        SettingsSection::Bans => (tr("Bans"), tr("Moderation")),
        SettingsSection::AutoMod => (tr("AutoMod"), tr("Moderation")),
        SettingsSection::Community => (tr("Enable Community"), ""),
        SettingsSection::Template => (tr("Server Template"), ""),
    }
}

/// A page's title: Community's says to enable it until it is.
fn section_title(w: &Window, server: &str, section: SettingsSection) -> &'static str {
    let community = section == SettingsSection::Community
        && (w.client.state().directory_of(server).server_info(server))
            .is_some_and(|info| info.community);
    if community {
        tr("Community")
    } else {
        section_look(section).0
    }
}

/// A page's icon in the column.
fn section_icon(section: SettingsSection) -> Option<&'static Icon> {
    Some(match section {
        SettingsSection::Profile => &icons::USER,
        SettingsSection::Tag => &icons::FLAG,
        SettingsSection::Engagement => &icons::HAND,
        SettingsSection::BoostPerks => &icons::GEM,
        SettingsSection::Emoji => &icons::SMILE,
        SettingsSection::Stickers => &icons::STICKER,
        SettingsSection::Soundboard => &icons::SOUNDBOARD,
        SettingsSection::Members => &icons::USERS,
        SettingsSection::Roles => &icons::ID,
        SettingsSection::Invites => &icons::USER_PLUS,
        SettingsSection::Integrations => &icons::PLUGINS,
        SettingsSection::Safety => &icons::SHIELD,
        SettingsSection::AuditLog => &icons::RULES,
        SettingsSection::Bans => &icons::BAN,
        SettingsSection::Access => &icons::MAIL,
        SettingsSection::AutoMod => &icons::GAVEL,
        SettingsSection::Community => &icons::GLOBE,
        SettingsSection::Template => &icons::COPY_PLUS,
    })
}

fn section_key(section: SettingsSection) -> &'static str {
    match section {
        SettingsSection::Profile => "profile",
        SettingsSection::Tag => "tag",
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
        SettingsSection::Access => "access",
        SettingsSection::AutoMod => "automod",
        SettingsSection::Community => "community",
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
            SettingsPage::Profile(page) => profile::profile(w, core, page),
            SettingsPage::Engagement(page) => engagement::engagement(w, core, page),
            SettingsPage::BoostPerks(page) => boost::boost(w, core, page),
            SettingsPage::Tag(page) => tag::tag(w, core, page),
            SettingsPage::Members(page) => people::members(w, core, page),
            SettingsPage::Invites(page) => invites::invites(w, core, page),
            SettingsPage::Safety(page) => moderation::safety(w, core, page),
            SettingsPage::AuditLog(page) => audit::audit_log(w, page),
            SettingsPage::Bans(page) => bans::bans(w, core, page),
            SettingsPage::Roles(page) => roles::roles(w, core, page),
            SettingsPage::Emoji(page) => expressions::emoji(w, core, page),
            SettingsPage::Stickers(page) => stickers::stickers(w, core, page),
            SettingsPage::Soundboard(page) => soundboard::soundboard(w, core, page),
            SettingsPage::Integrations(page) => integrations::integrations(w, core, page),
            SettingsPage::Access(page) => access::access(w, core, page),
            SettingsPage::AutoMod(page) => automod::automod(w, core, page),
            SettingsPage::Community(page) => community::community(w, core, page),
            SettingsPage::Template(page) => template::template(w, page),
        });
    }
    if let Some(problem) = core.problem() {
        page = page.child(form::error(look, &problem));
    }
    if let Some(error) = &core.error {
        page = page.child(form::error(look, error));
    }
    let short = !w.compact() && short(core.section);
    let mut right = sheet::right(look)
        .child(sheet::head(
            w,
            section_title(w, &core.server, core.section),
            "server-settings/close",
            &i18n::fill(tr("Close {}"), &[&tr("Server settings")]),
            |w| w.dispatch(Action::Settings(SettingsAction::CloseServerSettings)),
        ))
        .child(sheet::section(
            if short {
                sheet::short_page(w, "server-settings/body", page)
            } else {
                sheet::wide_page(w, "server-settings/body", page)
            },
            section_look(core.section).0,
        ));
    if short {
        // The sidebar may be the taller: the bar stays at the foot.
        right = right.child(rune::el().grow(1.0));
    }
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
    } else if short {
        sheet::short_card(w, "server-settings", nav(w, core), right)
    } else {
        sheet::wide_card(w, "server-settings", nav(w, core), right)
    };
    let mut layers = rune::el()
        .key("server-settings/layers")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        // Files dropped here are the page's, never the conversation's behind.
        .on_drop_hover(|w: &mut Window, over, _| w.server_settings_ui.dropping = over)
        .on_drop_files(|w: &mut Window, paths, _| w.drop_on_server_settings(paths))
        .child(sheet::backdrop(w, "server-settings/backdrop", card));
    match &core.page {
        Some(SettingsPage::Bans(page)) if page.open.is_some() => {
            layers = layers.child(bans::ban_dialog(w, core, page));
        }
        Some(SettingsPage::Invites(page)) if page.security.is_some() => {
            layers = layers.child(invites::security_dialog(w, page));
        }
        Some(SettingsPage::Members(page)) => {
            layers = layers.children(
                page.dialog
                    .as_ref()
                    .map(|dialog| people::dialogs::view(w, core, page, dialog)),
            );
        }
        Some(SettingsPage::Integrations(page)) if page.confirm.is_some() || page.removing => {
            layers = layers.child(integrations::confirm_delete_dialog(w, page));
        }
        Some(SettingsPage::Template(page)) if page.confirm => {
            layers = layers.child(template::confirm_delete_dialog(w, page));
        }
        Some(SettingsPage::AutoMod(page)) if page.confirm.is_some() => {
            layers = layers.child(automod::confirm_dialog(w, page));
        }
        Some(SettingsPage::Community(page)) if page.confirm => {
            layers = layers.child(community::confirm_dialog(w));
        }
        Some(SettingsPage::Emoji(page)) if page.upload.is_some() => {
            layers = layers.child(expressions::emoji_upload_dialog(w, page));
        }
        Some(SettingsPage::Emoji(page)) if page.confirm.is_some() => {
            layers = layers.child(expressions::confirm_delete_dialog(w, page));
        }
        Some(SettingsPage::Stickers(page)) if page.confirm.is_some() => {
            layers = layers.child(stickers::confirm_delete_dialog(w, page));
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

/// Whether a page has so little on it that the card is only as tall as it is.
/// The others fill the card with lists that scroll by themselves.
fn short(section: SettingsSection) -> bool {
    use SettingsSection as S;
    matches!(
        section,
        S::Tag
            | S::Engagement
            | S::BoostPerks
            | S::Access
            | S::Integrations
            | S::Safety
            | S::AutoMod
            | S::Community
            | S::Template
    )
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
        let heading = section_look(section).1;
        let label = section_title(w, &core.server, section);
        if matches!(
            section,
            SettingsSection::Community | SettingsSection::Template
        ) {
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
        list = list.child(
            sheet::nav_row(w, key, label, section_icon(section), active, false).on_press(
                move |w: &mut Window| {
                    w.server_settings_ui.open = None;
                    w.server_settings_ui.trait_emoji = None;
                    w.mobile.detail = true;
                    w.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
                        section,
                    )));
                },
            ),
        );
        if section == SettingsSection::Integrations
            && app.may(&core.server, Permission::ManageServer)
        {
            list = list.child(app_directory(w));
        }
    }
    if app.may_give_up(&core.server) {
        let key = "server-settings/nav/delete".to_owned();
        list = list.child(sheet::nav_divider(look)).child(
            sheet::nav_row(
                w,
                key,
                tr("Delete Server"),
                Some(&icons::TRASH),
                false,
                true,
            )
            .on_press(|w: &mut Window| {
                w.dispatch(Action::Settings(SettingsAction::Ownership(
                    OwnershipInput::Delete,
                )));
            }),
        );
    }
    const LIST: &str = "server-settings/nav";
    sheet::sidebar(w).child(if !w.compact() && short(core.section) {
        icebreak_rune_kit::mobile::section_list_short(LIST, list)
    } else {
        icebreak_rune_kit::mobile::section_list(LIST, list)
    })
}

/// The row that opens Discord's App Directory in the browser.
fn app_directory(w: &Window) -> El {
    let key = "server-settings/nav/app-directory".to_owned();
    sheet::nav_row(
        w,
        key,
        tr("App Directory"),
        Some(&icons::APPS),
        false,
        false,
    )
    .help(tr("Opens in your browser"))
    .child(rune::el().grow(1.0))
    .child(icons::draw(&icons::LINK, 16.0, w.look.muted))
    .on_press(|w: &mut Window| w.client.queue_open_url(APP_DIRECTORY))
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

/// Something done on Audit Log.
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
