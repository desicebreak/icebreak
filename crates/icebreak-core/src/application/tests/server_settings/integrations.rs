//! Integrations and Server Template.

use super::*;

#[test]
fn integrations_asks_only_for_what_this_account_may_see() {
    // Manage Webhooks alone: Integrations, with the webhooks only.
    let mut hooks_only = discord_server();
    change_server(&mut hooks_only, |server| {
        server.put_role(&serde_json::json!({
            "id": "20",
            "name": "Mods",
            "position": 2,
            "permissions": icebreak_discord_proto::ready::permission::MANAGE_WEBHOOKS.to_string(),
        }));
    });
    assert_eq!(
        hooks_only.settings_sections("discord:10"),
        [SettingsSection::Integrations]
    );
    hooks_only.state.discord_mut().online = true;
    assert!(matches!(
        hooks_only
            .dispatch(Action::Settings(SettingsAction::OpenServerSettings(
                "discord:10".into()
            )))
            .as_slice(),
        [Effect::Backend(Command::Server(
            ServerCommand::ServerIntegrations {
                webhooks: true,
                integrations: false,
                ..
            }
        ))]
    ));

    // Manage Server alone: the bots and apps only.
    let mut app = managing();
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
            SettingsSection::Integrations
        )))
        .as_slice(),
        [Effect::Backend(Command::Server(
            ServerCommand::ServerIntegrations {
                webhooks: false,
                integrations: true,
                ..
            }
        ))]
    ));
}

#[test]
fn integrations_makes_webhooks_and_asks_before_deleting_one() {
    use icebreak_protocol::chat::{
        ServerSettingsExtraAction, ServerSettingsExtraOutcome, ServerWebhook,
    };

    let mut app = managing();
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
        SettingsSection::Integrations,
    )));
    let hook = ServerWebhook {
        id: "wh1".into(),
        kind: 1,
        channel_id: Some("100".into()),
        name: "Deploy Bot".into(),
        token: Some("tok".into()),
        ..Default::default()
    };
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section: SettingsSection::Integrations,
        result: Ok(ServerSettingsPage::Integrations {
            webhooks: Some(vec![hook.clone()]),
            integrations: None,
            accounts: vec![],
        }),
    }));

    // No name typed: Discord's client names it itself.
    let effects = app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::CreateWebhook,
    )));
    assert!(matches!(
        extra_action(&effects),
        Some(ServerSettingsExtraAction::CreateWebhook { name, .. }) if name == "Captain Hook"
    ));
    app.apply(Event::Server(ServerEvent::ServerSettingsExtraDone {
        server: "discord:10".into(),
        result: Ok(ServerSettingsExtraOutcome::WebhookCreated(ServerWebhook {
            id: "wh2".into(),
            name: "Captain Hook".into(),
            ..hook
        })),
    }));

    // Delete asks first; Cancel keeps it, Delete in the question sends.
    let effects = app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::DeleteWebhook("wh1".into()),
    )));
    assert!(effects.is_empty());
    app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::Cancel,
    )));
    assert!(
        app.dispatch(Action::Settings(SettingsAction::ServerExtra(
            ServerExtraInput::ConfirmDelete
        )))
        .is_empty()
    );
    app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::DeleteWebhook("wh1".into()),
    )));
    let effects = app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::ConfirmDelete,
    )));
    assert!(matches!(
        extra_action(&effects),
        Some(ServerSettingsExtraAction::DeleteWebhook { id }) if id == "wh1"
    ));
    app.apply(Event::Server(ServerEvent::ServerSettingsExtraDone {
        server: "discord:10".into(),
        result: Ok(ServerSettingsExtraOutcome::WebhookDeleted("wh1".into())),
    }));
    let Some(SettingsPage::Integrations(page)) = &app.state.server_settings.as_ref().unwrap().page
    else {
        panic!("expected Integrations");
    };
    let left: Vec<_> = page
        .webhooks
        .iter()
        .flatten()
        .map(|w| w.id.as_str())
        .collect();
    assert_eq!(left, ["wh2"]);
    assert!(page.confirm.is_none());
}

#[test]
fn a_webhook_is_renamed_and_moved_and_an_app_removed_after_asking() {
    use icebreak_protocol::chat::{
        ServerIntegration, ServerSettingsExtraAction, ServerSettingsExtraOutcome, ServerWebhook,
    };

    let mut app = managing();
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
        SettingsSection::Integrations,
    )));
    let hook = ServerWebhook {
        id: "wh1".into(),
        kind: 1,
        channel_id: Some("100".into()),
        name: "Deploys".into(),
        ..Default::default()
    };
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section: SettingsSection::Integrations,
        result: Ok(ServerSettingsPage::Integrations {
            webhooks: Some(vec![hook.clone()]),
            integrations: Some(vec![ServerIntegration {
                id: "i1".into(),
                name: "Free Stuff".into(),
                ..Default::default()
            }]),
            accounts: vec![],
        }),
    }));
    let mut send = |input| app.dispatch(Action::Settings(SettingsAction::ServerExtra(input)));
    send(ServerExtraInput::EditWebhook(Some("wh1".into())));
    assert!(send(ServerExtraInput::SaveWebhook).is_empty(), "no change");
    send(ServerExtraInput::WebhookRename("  ".into()));
    assert!(send(ServerExtraInput::SaveWebhook).is_empty(), "no name");
    send(ServerExtraInput::WebhookRename(" Builds ".into()));
    send(ServerExtraInput::WebhookMove("101".into()));
    let effects = send(ServerExtraInput::SaveWebhook);
    assert_eq!(
        extra_action(&effects),
        Some(&ServerSettingsExtraAction::ModifyWebhook {
            id: "wh1".into(),
            name: "Builds".into(),
            channel_id: "101".into(),
            picture: None,
        })
    );
    app.apply(Event::Server(ServerEvent::ServerSettingsExtraDone {
        server: "discord:10".into(),
        result: Ok(ServerSettingsExtraOutcome::WebhookChanged(ServerWebhook {
            name: "Builds".into(),
            ..hook
        })),
    }));

    // Remove asks first, whichever app Manage shows.
    let mut send = |input| app.dispatch(Action::Settings(SettingsAction::ServerExtra(input)));
    assert!(send(ServerExtraInput::ConfirmDelete).is_empty());
    send(ServerExtraInput::Manage(Some("i1".into())));
    assert!(send(ServerExtraInput::RemoveIntegration).is_empty());
    let effects = send(ServerExtraInput::ConfirmDelete);
    assert_eq!(
        extra_action(&effects),
        Some(&ServerSettingsExtraAction::DeleteIntegration { id: "i1".into() })
    );
    app.apply(Event::Server(ServerEvent::ServerSettingsExtraDone {
        server: "discord:10".into(),
        result: Ok(ServerSettingsExtraOutcome::IntegrationDeleted("i1".into())),
    }));
    let Some(SettingsPage::Integrations(page)) = &app.state.server_settings.as_ref().unwrap().page
    else {
        panic!("expected Integrations");
    };
    assert_eq!(page.webhook("wh1").unwrap().name, "Builds");
    assert!(page.editing.is_none() && page.managing.is_none());
    assert!(page.integrations.as_ref().unwrap().is_empty());
}

#[test]
fn manage_changes_a_services_rules_and_who_may_use_commands() {
    use icebreak_protocol::chat::{
        AppCommand, CommandOverwrite, CommandRules, CommandScope, LinkedAccount, ServerIntegration,
        ServerSettingsExtraAction as Ask, ServerSettingsExtraOutcome as Done, ServiceRules,
    };

    let mut app = managing();
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
        SettingsSection::Integrations,
    )));
    let rules = ServiceRules {
        kick: false,
        grace_days: 7,
        emoticons: Some(true),
    };
    let twitch = ServerIntegration {
        id: "i1".into(),
        kind: "twitch".into(),
        account: "77".into(),
        rules: Some(rules),
        ..Default::default()
    };
    let bot = ServerIntegration {
        id: "i2".into(),
        kind: "discord".into(),
        account: "500".into(),
        scopes: vec!["applications.commands".into()],
        ..Default::default()
    };
    let account = |id: &str| LinkedAccount {
        id: id.into(),
        kind: "twitch".into(),
        ..Default::default()
    };
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section: SettingsSection::Integrations,
        result: Ok(ServerSettingsPage::Integrations {
            webhooks: None,
            integrations: Some(vec![twitch.clone(), bot.clone()]),
            accounts: vec![account("77"), account("78")],
        }),
    }));
    fn send(app: &mut Application, input: ServerExtraInput) -> Option<Ask> {
        let effects = app.dispatch(Action::Settings(SettingsAction::ServerExtra(input)));
        extra_action(&effects).cloned()
    }
    fn done(app: &mut Application, done: Done) {
        app.apply(Event::Server(ServerEvent::ServerSettingsExtraDone {
            server: "discord:10".into(),
            result: Ok(done),
        }));
    }
    let connect = |id: &str| ServerExtraInput::ConnectService {
        kind: "twitch".into(),
        id: id.into(),
    };
    assert_eq!(send(&mut app, connect("77")), None, "connected already");
    assert!(matches!(
        send(&mut app, connect("78")),
        Some(Ask::ConnectService { id, .. }) if id == "78"
    ));
    done(&mut app, Done::Integrations(vec![twitch, bot]));

    assert_eq!(
        send(&mut app, ServerExtraInput::Manage(Some("i1".into()))),
        None
    );
    assert_eq!(send(&mut app, ServerExtraInput::ServiceRules(rules)), None);
    let kick = ServiceRules {
        kick: true,
        ..rules
    };
    assert_eq!(
        send(&mut app, ServerExtraInput::ServiceRules(kick)),
        Some(Ask::ModifyService {
            id: "i1".into(),
            rules: kick
        })
    );
    // One change at a time.
    assert_eq!(send(&mut app, ServerExtraInput::SyncService), None);
    app.apply(Event::Server(ServerEvent::ServerSettingsExtraDone {
        server: "discord:10".into(),
        result: Err("no".into()),
    }));

    // An app's commands come with its Manage.
    assert_eq!(
        send(&mut app, ServerExtraInput::Manage(Some("i2".into()))),
        Some(Ask::LoadCommands { app: "500".into() })
    );
    let everyone = |allow| CommandOverwrite {
        id: "10".into(),
        scope: CommandScope::Role,
        allow,
    };
    let set = |allow| ServerExtraInput::Overwrite {
        id: "10".into(),
        scope: CommandScope::Role,
        allow,
    };
    assert_eq!(send(&mut app, set(Some(false))), None, "before they came");
    done(
        &mut app,
        Done::Commands {
            app: "500".into(),
            result: Ok(CommandRules {
                commands: vec![AppCommand {
                    id: "600".into(),
                    name: "/ping".into(),
                }],
                overwrites: Default::default(),
            }),
        },
    );
    // For all of them, under the app's own id, then for one.
    assert!(matches!(
        send(&mut app, set(Some(false))),
        Some(Ask::SetCommand { command, overwrites, .. })
            if command == "500" && overwrites == [everyone(false)]
    ));
    done(
        &mut app,
        Done::CommandSet {
            app: "500".into(),
            command: "500".into(),
            overwrites: vec![everyone(false)],
        },
    );
    assert_eq!(send(&mut app, set(Some(false))), None, "no change");
    send(&mut app, ServerExtraInput::Command(Some("600".into())));
    assert!(matches!(
        send(&mut app, set(Some(true))),
        Some(Ask::SetCommand { command, overwrites, .. })
            if command == "600" && overwrites == [everyone(true)]
    ));
}

#[test]
fn server_template_makes_syncs_and_asks_before_deleting() {
    use icebreak_protocol::chat::{
        ServerSettingsExtraAction, ServerSettingsExtraOutcome, ServerTemplate,
    };

    let mut app = managing();
    app.state.discord_mut().online = true;
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        "discord:10".into(),
    )));
    app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
        SettingsSection::Template,
    )));
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section: SettingsSection::Template,
        result: Ok(ServerSettingsPage::Template(None)),
    }));

    // A title takes 2 characters, as in Discord's client.
    app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::TemplateName("S".into()),
    )));
    assert!(
        app.dispatch(Action::Settings(SettingsAction::ServerExtra(
            ServerExtraInput::CreateTemplate
        )))
        .is_empty()
    );
    app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::TemplateName("Starter".into()),
    )));
    let effects = app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::CreateTemplate,
    )));
    assert!(matches!(
        extra_action(&effects),
        Some(ServerSettingsExtraAction::CreateTemplate { name, .. }) if name == "Starter"
    ));
    let template = ServerTemplate {
        code: "tpl123".into(),
        name: "Starter".into(),
        description: String::new(),
        usage_count: 0,
        creator_name: "Alice".into(),
        is_dirty: false,
    };
    app.apply(Event::Server(ServerEvent::ServerSettingsExtraDone {
        server: "discord:10".into(),
        result: Ok(ServerSettingsExtraOutcome::TemplateChanged(Some(
            template.clone(),
        ))),
    }));

    // Sync only while the template is behind the server.
    assert!(
        app.dispatch(Action::Settings(SettingsAction::ServerExtra(
            ServerExtraInput::SyncTemplate
        )))
        .is_empty()
    );
    app.apply(Event::Server(ServerEvent::ServerSettingsExtraDone {
        server: "discord:10".into(),
        result: Ok(ServerSettingsExtraOutcome::TemplateChanged(Some(
            ServerTemplate {
                is_dirty: true,
                ..template
            },
        ))),
    }));
    let effects = app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::SyncTemplate,
    )));
    assert!(matches!(
        extra_action(&effects),
        Some(ServerSettingsExtraAction::SyncTemplate { code }) if code == "tpl123"
    ));
    app.apply(Event::Server(ServerEvent::ServerSettingsExtraDone {
        server: "discord:10".into(),
        result: Err("Discord refused the change".into()),
    }));

    // Delete asks first.
    assert!(
        app.dispatch(Action::Settings(SettingsAction::ServerExtra(
            ServerExtraInput::DeleteTemplate
        )))
        .is_empty()
    );
    let effects = app.dispatch(Action::Settings(SettingsAction::ServerExtra(
        ServerExtraInput::ConfirmDelete,
    )));
    assert!(matches!(
        extra_action(&effects),
        Some(ServerSettingsExtraAction::DeleteTemplate { code }) if code == "tpl123"
    ));
}
