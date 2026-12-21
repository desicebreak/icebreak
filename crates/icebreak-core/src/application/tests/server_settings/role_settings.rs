use super::*;

#[test]
fn roles_lock_what_ranks_at_or_above_her_highest() {
    use icebreak_discord_proto::ready::permission;
    let mut app = roles_page();
    let rules = app.role_rules("discord:10");
    assert_eq!(rules.lock("40", 3), Some(RoleLock::Higher));
    assert_eq!(rules.lock("20", 2), Some(RoleLock::Highest));
    assert_eq!(rules.lock("30", 1), None);
    assert_eq!(
        rules.permission_lock("30", permission::ADMINISTRATOR, false),
        Some(PermissionLock::NotHeld)
    );

    // Her own highest role can't change, nor can it move.
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
        Some("20".into()),
    ))));
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Name(
        "Mine".into(),
    ))));
    assert!(!app.state.server_settings.as_ref().unwrap().changed());
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Move {
        role: "30".into(),
        to: 0,
    })));
    assert_eq!(roles_of(&app).order, ["40", "20", "30"]);

    // Helpers takes what she holds, not what she doesn't.
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
        Some("30".into()),
    ))));
    app.dispatch(Action::Settings(SettingsAction::Roles(
        RoleInput::Permission(permission::KICK_MEMBERS),
    )));
    app.dispatch(Action::Settings(SettingsAction::Roles(
        RoleInput::Permission(permission::ADMINISTRATOR),
    )));
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Name(
        "Helpers+".into(),
    ))));
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Color(
        DEFAULT_ROLE_COLOR,
    ))));
    let Some(ServerSettingsChange::Roles { positions, role }) =
        app.state.server_settings.as_ref().unwrap().change()
    else {
        panic!("a roles change");
    };
    assert!(positions.is_empty());
    let role = role.unwrap();
    assert_eq!(
        (role.name.as_str(), role.permissions, role.color),
        ("Helpers+", permission::KICK_MEMBERS, 0)
    );

    // Another role waits for the bar.
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
        Some("10".into()),
    ))));
    let settings = app.state.server_settings.as_ref().unwrap();
    assert_eq!(settings.nudge, 1);
    assert_eq!(roles_of(&app).open.as_ref().unwrap().id, "30");
}

#[test]
fn a_role_takes_any_colour_and_an_emoji_in_its_pictures_place() {
    let mut boosted = roles();
    boosted.role_icons = true;
    boosted.roles[2].icon = Some("abc".into());
    let mut app = roles_page_with(boosted);
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
        Some("30".into()),
    ))));
    let role = |app: &Application| match app.state.server_settings.as_ref().unwrap().change() {
        Some(ServerSettingsChange::Roles { role, .. }) => role,
        _ => None,
    };
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Color(
        0x123456,
    ))));
    assert_eq!(role(&app).unwrap().color, 0x123456);
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Color(
        DEFAULT_ROLE_COLOR,
    ))));
    assert!(role(&app).is_none());

    // Only an emoji, which takes the picture's place.
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Emoji(
        "abc".into(),
    ))));
    assert!(role(&app).is_none());
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Emoji(
        " 🔥 ".into(),
    ))));
    let change = role(&app).unwrap();
    assert_eq!(change.unicode_emoji.as_deref(), Some("🔥"));
    assert!(matches!(change.icon, Some(None)), "the picture goes");
    // Remove Icon takes both.
    app.dispatch(Action::Settings(SettingsAction::RemoveServerPicture(
        ServerPicture::RoleIcon,
    )));
    let change = role(&app).unwrap();
    assert!(change.unicode_emoji.is_none() && matches!(change.icon, Some(None)));
}

#[test]
fn the_owner_reorders_roles_and_saves_the_order_first() {
    let mut app = roles_page();
    change_server(&mut app, |server| server.owner_id = Some("1".into()));
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Move {
        role: "30".into(),
        to: 0,
    })));
    assert_eq!(roles_of(&app).order, ["30", "40", "20"]);
    let ServerSettingsChange::Roles { positions, role } =
        saved(app.dispatch(Action::Settings(SettingsAction::SaveServerSettings)))
    else {
        panic!("a roles change");
    };
    assert_eq!(
        positions,
        [
            ("30".to_owned(), 3),
            ("40".to_owned(), 2),
            ("20".to_owned(), 1)
        ]
    );
    assert!(role.is_none());

    // Discord's answer replaces the page.
    let mut moved = roles();
    moved.roles[2].position = 3;
    moved.roles[0].position = 2;
    moved.roles[1].position = 1;
    moved.roles.sort_by_key(|role| -role.position);
    app.apply(Event::Server(ServerEvent::ServerSettingsSaved {
        server: "discord:10".into(),
        result: Ok(ServerSettingsPage::Roles(moved)),
    }));
    assert!(!app.state.server_settings.as_ref().unwrap().changed());
    assert_eq!(roles_of(&app).order, ["30", "40", "20"]);
}

#[test]
fn a_role_changed_elsewhere_reaches_the_open_role_but_not_its_draft() {
    let mut app = roles_page();
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
        Some("30".into()),
    ))));
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Name(
        "Mine".into(),
    ))));
    app.apply(Event::Server(ServerEvent::ServerRoleChanged {
        server: "discord:10".into(),
        role: Box::new(RoleDetail {
            hoist: true,
            ..detail("30", "Theirs", 1, 0)
        }),
    }));
    let page = roles_of(&app);
    let draft = page.open.as_ref().unwrap();
    assert_eq!((draft.name.as_str(), draft.hoist), ("Mine", true));
    assert_eq!(page.role("30").unwrap().members, 1, "the count stays");
    app.apply(Event::Server(ServerEvent::ServerRoleDeleted {
        server: "discord:10".into(),
        role: "30".into(),
    }));
    assert!(roles_of(&app).open.is_none());
}

#[test]
fn making_copying_and_deleting_go_at_once_and_open_what_they_made() {
    let mut app = roles_page();
    assert!(matches!(
        role_action(app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Create)))),
        RoleAction::Create
    ));
    assert!(app.state.server_settings.as_ref().unwrap().saving);
    let mut made = roles();
    made.roles.insert(3, detail("50", "new role", 1, 0));
    for role in &mut made.roles {
        role.members = 0;
    }
    made.open = Some("50".into());
    app.apply(Event::Server(ServerEvent::ServerSettingsSaved {
        server: "discord:10".into(),
        result: Ok(ServerSettingsPage::Roles(made)),
    }));
    assert_eq!(roles_of(&app).open.as_ref().unwrap().id, "50");
    assert!(!app.state.server_settings.as_ref().unwrap().saving);
    assert_eq!(roles_of(&app).role("30").unwrap().members, 1);
    assert_eq!(roles_of(&app).role("50").unwrap().members, 0);

    // A copy is named as Discord names it; Bot, managed, has none.
    let RoleAction::Duplicate { role, name } = role_action(app.dispatch(Action::Settings(
        SettingsAction::Roles(RoleInput::Duplicate("30".into())),
    ))) else {
        panic!("a copy");
    };
    assert_eq!((role.id.as_str(), name.as_str()), ("30", "Helpers copy"));
    app.apply(Event::Server(ServerEvent::ServerSettingsSaved {
        server: "discord:10".into(),
        result: Err("no".into()),
    }));
    assert!(
        app.dispatch(Action::Settings(SettingsAction::Roles(
            RoleInput::Duplicate("40".into())
        )))
        .is_empty()
    );

    // Deleting asks first.
    assert!(
        app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Delete(
            "30".into()
        ))))
        .is_empty()
    );
    assert_eq!(
        roles_of(&app).confirm,
        Some(RoleConfirm::Delete("30".into()))
    );
    assert!(matches!(
        role_action(app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Confirm)))),
        RoleAction::Delete(role) if role == "30"
    ));
}

#[test]
fn manage_members_lists_adds_and_removes_members() {
    let mut app = roles_page();
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
        Some("30".into()),
    ))));
    assert!(matches!(
        role_action(app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Tab(RoleTab::Members))))),
        RoleAction::Members(role) if role == "30"
    ));
    let member = |id: &str, name: &str| RoleMember {
        id: id.into(),
        name: name.into(),
        username: Some(name.to_lowercase()),
        avatar: format!("https://cdn/{id}.png"),
    };
    app.apply(Event::Server(ServerEvent::RoleHolders {
        server: "discord:10".into(),
        role: "30".into(),
        result: Ok(vec![member("2", "Bob"), member("3", "Carol")]),
    }));
    app.dispatch(Action::Settings(SettingsAction::Roles(
        RoleInput::MemberSearch("car".into()),
    )));
    assert_eq!(roles_of(&app).shown_members().len(), 1);

    // Remove member asks first.
    app.dispatch(Action::Settings(SettingsAction::Roles(
        RoleInput::RemoveMember("3".into()),
    )));
    assert!(matches!(
        role_action(app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Confirm)))),
        RoleAction::RemoveMember { role, member } if role == "30" && member == "3"
    ));
    app.apply(Event::Server(ServerEvent::RoleHolders {
        server: "discord:10".into(),
        role: "30".into(),
        result: Ok(vec![member("2", "Bob")]),
    }));
    app.apply(Event::Server(ServerEvent::RoleCount {
        server: "discord:10".into(),
        role: "30".into(),
        count: 1,
    }));

    // Add Members finds those without the role.
    assert!(matches!(
        role_action(app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::AddMembers)))),
        RoleAction::FindMembers(query) if query.is_empty()
    ));
    app.apply(Event::Server(ServerEvent::RoleCandidates {
        server: "discord:10".into(),
        query: String::new(),
        members: vec![member("2", "Bob"), member("4", "Dave")],
    }));
    let found: Vec<String> = roles_of(&app)
        .adding
        .as_ref()
        .unwrap()
        .found
        .iter()
        .map(|member| member.id.clone())
        .collect();
    assert_eq!(found, ["4"]);
    app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Pick(
        "4".into(),
    ))));
    assert!(matches!(
        role_action(app.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::AddPicked)))),
        RoleAction::AddMembers { role, members } if role == "30" && members == ["4"]
    ));
}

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
    };
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: "discord:10".into(),
        section: SettingsSection::Integrations,
        result: Ok(ServerSettingsPage::Integrations {
            webhooks: Some(vec![hook.clone()]),
            integrations: None,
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
