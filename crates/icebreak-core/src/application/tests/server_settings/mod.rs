//! A Discord server's settings, and the two-factor prompt Discord's
//! held-back requests open.

use super::*;
use icebreak_discord_proto::ready::permission;
use icebreak_protocol::chat::{
    GuildSettings, MfaMethod, PickedPicture, RoleAction, RoleDetail, RoleManager, RoleMember,
    ServerPicture, ServerProfile, ServerRoles, ServerSettingsChange, ServerSettingsPage,
    SettingsSection,
};

/// `discord_server`, with Alice's Mods role managing the server as well.
fn managing() -> Application {
    let mut app = discord_server();
    grant_mods(
        &mut app,
        icebreak_discord_proto::ready::permission::MANAGE_GUILD,
    );
    app
}

/// Gives the Mods role `extra` besides Kick Members and Manage Roles.
fn grant_mods(app: &mut Application, extra: u64) {
    change_server(app, |server| {
        let bits = permission::KICK_MEMBERS | permission::MANAGE_ROLES | extra;
        server.put_role(
            &serde_json::json!({"id": "20", "name": "Mods", "position": 2,
                                            "color": 0x3498db, "permissions": bits.to_string()}),
        );
    });
}

fn profile(name: &str) -> ServerProfile {
    ServerProfile {
        name: name.into(),
        ..Default::default()
    }
}

/// The page Discord sends as Server Profile opens.
fn loaded(app: &mut Application, name: &str) {
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section: SettingsSection::Profile,
        result: Ok(ServerSettingsPage::Profile(profile(name))),
    }));
}

fn saved(effects: Vec<Effect>) -> ServerSettingsChange {
    match effects.as_slice() {
        [
            Effect::Backend(Command::Server(ServerCommand::SaveServerSettings { server, change })),
        ] => {
            assert_eq!(server, "discord:10");
            (**change).clone()
        }
        other => panic!("{} effects", other.len()),
    }
}

/// `managing`'s settings open at `section`, with `settings` from Discord.
fn guild_page(section: SettingsSection, settings: GuildSettings) -> Application {
    let mut app = managing();
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    loaded(&mut app, "Test");
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(section))).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ServerSettings { section: asked, .. }))]
            if *asked == section
    ));
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section,
        result: Ok(ServerSettingsPage::Guild(settings)),
    }));
    app
}

/// Engagement's fields of a save.
type Engagement = (
    Option<Option<String>>,
    Option<u64>,
    Option<Option<String>>,
    Option<u32>,
);

fn engagement(effects: Vec<Effect>) -> Engagement {
    match saved(effects) {
        ServerSettingsChange::Guild {
            system_channel,
            system_flags,
            afk_channel,
            afk_timeout,
            ..
        } => (system_channel, system_flags, afk_channel, afk_timeout),
        ServerSettingsChange::Profile { .. }
        | ServerSettingsChange::Safety { .. }
        | ServerSettingsChange::Tag(_)
        | ServerSettingsChange::Vanity { .. }
        | ServerSettingsChange::Roles { .. }
        | ServerSettingsChange::MfaLevel(_)
        | ServerSettingsChange::Access(_)
        | ServerSettingsChange::AutoMod(_)
        | ServerSettingsChange::Community(_) => panic!("a guild change"),
    }
}

fn prompt_answer(app: &Application) -> String {
    app.mfa_prompt().unwrap().answer()
}

/// A role as Discord sends it to Roles.
fn detail(id: &str, name: &str, position: i64, permissions: u64) -> RoleDetail {
    RoleDetail {
        id: id.into(),
        name: name.into(),
        position,
        permissions,
        members: 1,
        ..Default::default()
    }
}

/// The fixture's roles, as Roles shows them: Bot, Mods (hers), Helpers and
/// @everyone.
fn roles() -> ServerRoles {
    let mods = permission::KICK_MEMBERS | permission::MANAGE_ROLES;
    ServerRoles {
        roles: vec![
            RoleDetail {
                managed: Some(RoleManager::Bot),
                ..detail("40", "Bot", 3, 0)
            },
            detail("20", "Mods", 2, mods),
            detail("30", "Helpers", 1, 0),
            detail("10", "@everyone", 0, permission::VIEW_CHANNEL),
        ],
        ..Default::default()
    }
}

/// `managing`'s settings open on Roles, as Discord sent them.
fn roles_page() -> Application {
    roles_page_with(roles())
}

fn roles_page_with(roles: ServerRoles) -> Application {
    let mut app = managing();
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    loaded(&mut app, "Test");
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
            SettingsSection::Roles
        )))
        .as_slice(),
        [Effect::Backend(Command::Server(
            ServerCommand::ServerSettings {
                section: SettingsSection::Roles,
                ..
            }
        ))]
    ));
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section: SettingsSection::Roles,
        result: Ok(ServerSettingsPage::Roles(roles)),
    }));
    app
}

fn roles_of(app: &Application) -> &RolesPage {
    match &app.state.server_settings.as_ref().unwrap().page {
        Some(SettingsPage::Roles(page)) => page,
        _ => panic!("Roles"),
    }
}

fn role_action(effects: Vec<Effect>) -> RoleAction {
    match effects.as_slice() {
        [Effect::Backend(Command::Server(ServerCommand::RoleAction { server, action }))] => {
            assert_eq!(server, "discord:10");
            action.clone()
        }
        other => panic!("{} effects", other.len()),
    }
}

/// The one Server Settings action an effect list holds.
fn extra_action(effects: &[Effect]) -> Option<&icebreak_protocol::chat::ServerSettingsExtraAction> {
    match effects {
        [Effect::Backend(Command::Server(ServerCommand::ServerSettingsExtra { action, .. }))] => {
            Some(action)
        }
        _ => None,
    }
}

mod integrations;
mod managing;
mod page_settings;
mod profile_settings;
mod role_settings;
mod tag_settings;
