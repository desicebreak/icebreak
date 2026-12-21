use super::*;

#[test]
fn a_sticker_is_uploaded_and_edited_with_discords_form() {
    let mut app = discord_server_granting(permission::CREATE_GUILD_EXPRESSIONS);
    open(
        &mut app,
        SettingsSection::Stickers,
        ServerSettingsPage::Stickers {
            stickers: vec![sticker("5", "2"), sticker("6", "1")],
            settings: settings(0, &[]),
        },
    );
    app.dispatch(Action::Settings(SettingsAction::Stickers(
        StickerInput::Upload,
    )));
    let draft = || stickers(&app).draft.clone().unwrap();
    assert!(draft().editing.is_none() && !draft().ready());
    let pick = app.dispatch(Action::Settings(SettingsAction::PickServerPicture {
        kind: ServerPicture::Sticker,
        path: "wave.png".into(),
    }));
    assert_eq!(pick.len(), 1);
    app.apply(Event::Server(ServerEvent::ServerPicture {
        kind: ServerPicture::Sticker,
        path: "wave.png".into(),
        result: Ok(picked("image/png")),
    }));
    app.dispatch(Action::Settings(SettingsAction::Stickers(
        StickerInput::Name(" wave ".into()),
    )));
    app.dispatch(Action::Settings(SettingsAction::Stickers(
        StickerInput::Tags("👋".into()),
    )));
    app.dispatch(Action::Settings(SettingsAction::Stickers(
        StickerInput::Description("x".into()),
    )));
    assert!(
        !stickers(&app).draft.as_ref().unwrap().ready(),
        "a description of one"
    );
    app.dispatch(Action::Settings(SettingsAction::Stickers(
        StickerInput::Description("a".repeat(120)),
    )));
    assert_eq!(
        stickers(&app)
            .draft
            .as_ref()
            .unwrap()
            .form
            .description
            .len(),
        STICKER_DESCRIPTION_LIMIT
    );
    app.dispatch(Action::Settings(SettingsAction::Stickers(
        StickerInput::Description(String::new()),
    )));
    let Some(StickerAction::Upload { form, file }) = sticker_asked(app.dispatch(Action::Settings(
        SettingsAction::Stickers(StickerInput::Save),
    ))) else {
        panic!("no upload");
    };
    assert_eq!((form.name.as_str(), file.mime), ("wave", "image/png"));
    app.apply(Event::Server(ServerEvent::StickersChanged {
        server: SERVER.into(),
        form: true,
        result: Ok(()),
        stickers: Some(vec![
            sticker("5", "2"),
            sticker("6", "1"),
            sticker("9", "1"),
        ]),
    }));
    assert!(stickers(&app).draft.is_none());
    assert_eq!(stickers(&app).stickers.len(), 3);

    // Another's sticker isn't hers to edit or delete; her own is.
    app.dispatch(Action::Settings(SettingsAction::Stickers(
        StickerInput::Edit("5".into()),
    )));
    assert!(stickers(&app).draft.is_none());
    assert!(
        sticker_asked(app.dispatch(Action::Settings(SettingsAction::Stickers(
            StickerInput::Delete("5".into())
        ))))
        .is_none()
    );
    app.dispatch(Action::Settings(SettingsAction::Stickers(
        StickerInput::Edit("6".into()),
    )));
    assert_eq!(stickers(&app).draft.as_ref().unwrap().form.name, "sticker6");
    app.dispatch(Action::Settings(SettingsAction::Stickers(
        StickerInput::Name("renamed".into()),
    )));
    let renamed = StickerForm {
        name: "renamed".into(),
        tags: "smile".into(),
        description: String::new(),
    };
    assert!(matches!(
        sticker_asked(app.dispatch(Action::Settings(SettingsAction::Stickers(StickerInput::Save)))),
        Some(StickerAction::Edit { id, form }) if id == "6" && form == renamed
    ));
    app.apply(Event::Server(ServerEvent::StickersChanged {
        server: SERVER.into(),
        form: true,
        result: Err("Invalid Asset".into()),
        stickers: None,
    }));
    let draft = stickers(&app).draft.clone().unwrap();
    assert_eq!(draft.error.as_deref(), Some("Invalid Asset"));
    assert!(!draft.saving);
}

#[test]
fn stickers_changed_elsewhere_keep_who_uploaded_them() {
    let mut app = discord_server_granting(permission::MANAGE_GUILD_EXPRESSIONS);
    open(
        &mut app,
        SettingsSection::Stickers,
        ServerSettingsPage::Stickers {
            stickers: vec![sticker("5", "2")],
            settings: settings(0, &[]),
        },
    );
    // GUILD_STICKERS_UPDATE doesn't say who uploaded them.
    let bare = |id| ServerSticker {
        user: None,
        user_id: None,
        ..sticker(id, "2")
    };
    app.apply(Event::Server(ServerEvent::ServerStickers {
        server: SERVER.into(),
        stickers: vec![bare("5"), bare("6")],
    }));
    let page = stickers(&app);
    assert_eq!(page.stickers.len(), 2);
    assert_eq!(page.stickers[0].user_id.as_deref(), Some("2"));
    assert!(page.stickers[0].user.is_some() && page.stickers[1].user.is_none());
}

#[test]
fn a_stickers_card_says_where_it_is_from_as_discords_does() {
    use icebreak_app_conversation::emoji_card as card;
    use icebreak_model::chat::{Attachment, Placement, Sticker, StickerCollection};
    let mut app = discord_server();
    // The server's stickers come with the snapshot, whether or not the
    // picker was ever opened.
    change_server(&mut app, |server| {
        server.stickers = Arc::new(vec![icebreak_discord_proto::stickers::Sticker {
            id: "77".into(),
            name: "shockedfast".into(),
            format: 1,
            unavailable: false,
            ..Default::default()
        }]);
    });
    app.state.stickers.packs = vec![StickerCollection {
        id: "1".into(),
        name: "Wumpus Beyond".into(),
        cover: String::new(),
        stickers: vec![Sticker {
            id: "88".into(),
            name: "wave".into(),
            format: 1,
            picture: String::new(),
            usable: true,
            ..Default::default()
        }],
    }];
    let messages = ["77", "88", "99"]
        .iter()
        .map(|id| {
            Arc::new(ChatMessage {
                attachments: vec![Attachment {
                    name: format!("sticker{id}"),
                    size: None,
                    image: true,
                    dimensions: None,
                    preview: None,
                    preview_failed: false,
                    placement: Placement::Sticker,
                    from_embed: false,
                    spoiler: false,
                    video: false,
                    audio: false,
                    gif: None,
                    url: Some(
                        format!("https://media.discordapp.net/stickers/{id}.png?size=160").into(),
                    ),
                    description: None,
                }],
                ..message(&format!("d:{id}"), false)
            })
        })
        .collect();
    app.state.messages = Arc::new(messages);
    let says = |app: &Application, id: &str| {
        let card = card::sticker(app, &format!("d:{id}"), 0).unwrap();
        (card.description, card.server.map(|server| server.name))
    };
    app.state.selected = Some("discord:10:11".into());
    assert_eq!(
        says(&app, "77"),
        (
            icebreak_app_state::state::emoji_card::HERE_STICKER_NO_NITRO.into(),
            Some("Test".into())
        ),
        "the server it's from, not a default sticker"
    );
    app.state.selected = Some("discord:55:56".into());
    assert_eq!(
        says(&app, "77"),
        (
            icebreak_app_state::state::emoji_card::SERVER_STICKER_NO_NITRO.into(),
            Some("Test".into())
        )
    );
    assert_eq!(
        says(&app, "88"),
        ("This is a Wumpus Beyond sticker.".into(), None)
    );
    assert_eq!(
        says(&app, "99"),
        (
            icebreak_app_state::state::emoji_card::OTHER_STICKER.into(),
            None
        )
    );
}

#[test]
#[cfg(feature = "discord")]
fn soundboard_settings_uploads_edits_and_deletes_respecting_permissions() {
    use icebreak_protocol::chat::{PickedSound, ServerSound, SoundAction, SoundForm};

    let sound = |id: &str, name: &str, owner: &str| ServerSound {
        id: id.into(),
        form: SoundForm {
            name: name.into(),
            volume_pct: 80,
            emoji_name: Some("🔔".into()),
        },
        emoji_id: None,
        emoji_picture: None,
        available: true,
        user_id: Some(owner.into()),
        user: None,
    };

    // Create Expressions lets Alice upload and edit/delete only her own sounds.
    let mut app = discord_server_granting(permission::CREATE_GUILD_EXPRESSIONS);
    open(
        &mut app,
        SettingsSection::Soundboard,
        ServerSettingsPage::Soundboard {
            sounds: vec![sound("10", "Mine", "1"), sound("11", "Theirs", "2")],
            settings: settings(0, &[]),
        },
    );
    assert!(app.state.server_settings.as_ref().unwrap().immediate());

    // Cannot edit or delete someone else's sound without Manage Expressions.
    let page = |app: &Application| match app.state.server_settings.as_ref().unwrap().page.as_ref() {
        Some(SettingsPage::Soundboard(page)) => page.clone(),
        _ => panic!("Soundboard is open"),
    };
    assert!(
        app.dispatch(Action::Settings(SettingsAction::Soundboard(
            SoundInput::Edit("11".into())
        )))
        .is_empty()
    );
    app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::Delete("11".into()),
    )));
    assert_eq!(page(&app).confirm, None, "not hers to delete");

    // Can edit her own sound.
    app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::Edit("10".into()),
    )));
    app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::Name("Chime".into()),
    )));
    app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::Volume(65),
    )));
    let effects = app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::Save,
    )));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::SoundboardAdmin {
            server,
            action,
        }))] if server == SERVER
            && matches!(
                action.as_ref(),
                SoundAction::Edit { id, form, .. }
                    if id == "10" && form.name == "Chime" && form.volume_pct == 65
            )
    ));
    app.apply(Event::Server(ServerEvent::SoundboardChanged {
        server: SERVER.into(),
        form: true,
        result: Ok(()),
        sounds: Some(vec![sound("10", "Chime", "1"), sound("11", "Theirs", "2")]),
    }));

    // Uploading a new sound requires a validated audio file and 2-32 char name.
    app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::Upload,
    )));
    let path = std::path::PathBuf::from("airhorn.mp3");
    let effects = app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::PickFile(path.clone()),
    )));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ServerSoundFile { path: p }))]
            if *p == path
    ));
    app.apply(Event::Server(ServerEvent::ServerSoundFile {
        path,
        result: Ok(PickedSound {
            data_uri: "data:audio/mpeg;base64,SUQz".into(),
            size: 3,
        }),
    }));
    let effects = app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::Save,
    )));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::SoundboardAdmin {
            server,
            action,
        }))] if server == SERVER
            && matches!(
                action.as_ref(),
                SoundAction::Upload { form, .. } if form.name == "airhorn" && form.volume_pct == 100
            )
    ));
    app.apply(Event::Server(ServerEvent::SoundboardChanged {
        server: SERVER.into(),
        form: true,
        result: Ok(()),
        sounds: Some(vec![sound("10", "Chime", "1"), sound("11", "Theirs", "2")]),
    }));

    // Deleting her own sound asks first, as Discord's client does; Cancel
    // keeps it.
    assert!(
        app.dispatch(Action::Settings(SettingsAction::Soundboard(
            SoundInput::Delete("10".into())
        )))
        .is_empty()
    );
    assert_eq!(page(&app).confirm.as_deref(), Some("10"));
    app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::Cancel,
    )));
    assert_eq!(page(&app).confirm, None);
    assert_eq!(page(&app).sounds.len(), 2);
    // Delete in the question removes it at once and sends Delete.
    app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::Delete("10".into()),
    )));
    let effects = app.dispatch(Action::Settings(SettingsAction::Soundboard(
        SoundInput::ConfirmDelete,
    )));
    assert_eq!(page(&app).sounds.len(), 1);
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::SoundboardAdmin {
            server,
            action,
        }))] if server == SERVER && matches!(action.as_ref(), SoundAction::Delete(id) if id == "10")
    ));
}
