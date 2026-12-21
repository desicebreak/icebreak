use super::*;

#[test]
fn optional_single_select_can_clear_a_default_and_submit_empty() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 3, "custom_id": "pick", "required": false,
        "options": [{"label": "A", "value": "a", "default": true}]
    })));
    app.dispatch(Action::Overlay(OverlayAction::OpenModalSelect(0)));
    assert_eq!(app.state.select_menu.as_ref().unwrap().min, 0);
    app.dispatch(Action::Overlay(OverlayAction::ToggleSelect(0)));
    app.dispatch(Action::Overlay(OverlayAction::SubmitSelect));
    assert!(app.state.select_menu.is_none());
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert!(modal.fields[0].values.is_empty());
    assert!(modal.valid());
}

#[test]
fn required_single_select_keeps_its_selection() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 3, "custom_id": "pick",
        "options": [{"label": "A", "value": "a", "default": true}]
    })));
    app.dispatch(Action::Overlay(OverlayAction::OpenModalSelect(0)));
    app.dispatch(Action::Overlay(OverlayAction::ToggleSelect(0)));
    // Picking it again closes the menu, the pick unchanged.
    assert!(app.state.select_menu.is_none());
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert_eq!(modal.fields[0].values, ["a"]);
}

#[test]
fn failed_modal_submission_keeps_values_and_can_be_retried() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 4, "custom_id": "reason", "value": "Keep this answer"
    })));
    let effects = app.dispatch(Action::Overlay(OverlayAction::SubmitModal));
    assert!(matches!(
        effects.first(),
        Some(Effect::Backend(Command::Apps(AppsCommand::Interact(_))))
    ));
    assert!(app.state.interaction_modal.as_ref().unwrap().saving());
    assert!(
        app.dispatch(Action::Overlay(OverlayAction::SubmitModal))
            .is_empty()
    );
    app.dispatch(Action::Overlay(OverlayAction::CloseModal));
    assert!(app.state.interaction_modal.is_some());
    let nonce = only_pending(&app);
    app.apply(Event::Apps(AppsEvent::InteractionFailed {
        nonce,
        reason: "Offline".into(),
    }));
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert!(!modal.saving());
    assert_eq!(modal.fields[0].value, "Keep this answer");
    assert_eq!(modal.error.as_deref(), Some("Offline"));
    assert!(app.state.interactions.pending.is_empty());
    app.dispatch(Action::Overlay(OverlayAction::SubmitModal));
    let nonce = only_pending(&app);
    app.apply(Event::Apps(AppsEvent::InteractionSucceeded(nonce)));
    assert!(app.state.interaction_modal.is_none());
}

#[test]
fn unconfirmed_modal_submission_keeps_the_form() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 4, "custom_id": "reason", "value": "Keep this answer"
    })));
    app.dispatch(Action::Overlay(OverlayAction::SubmitModal));
    let nonce = only_pending(&app);
    app.apply(Event::Apps(AppsEvent::InteractionSettled(nonce)));
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert!(!modal.saving());
    assert_eq!(modal.error.as_deref(), Some(NO_ANSWER));
    assert_eq!(modal.fields[0].value, "Keep this answer");
}

#[test]
fn bot_forms_block_the_quick_switcher() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 3, "custom_id": "pick", "options": [{"label": "A", "value": "a"}]
    })));
    assert!(app.state.dialog_open());
    app.dispatch(Action::ToggleSwitcher);
    assert!(app.state.switcher.is_none());
    app.dispatch(Action::Overlay(OverlayAction::OpenModalSelect(0)));
    app.state.interaction_modal = None;
    assert!(app.state.dialog_open());
    app.dispatch(Action::ToggleSwitcher);
    assert!(app.state.switcher.is_none());
    app.dispatch(Action::Overlay(OverlayAction::CloseSelect));
    assert!(!app.state.dialog_open());
}

#[test]
fn a_forms_text_shows_and_goes_back_as_its_kind() {
    let raw = json!({
        "id": "42", "channel_id": "7", "custom_id": "edit",
        "application": {"id": "3"}, "title": "Edit",
        "components": [
            {"type": 10, "content": "Warning: this action is permanent."},
            {"type": 1, "components": [{
                "type": 4, "custom_id": "answer", "value": "Ready"
            }]}
        ]
    });
    let modal = InteractionModal::parse(raw).unwrap();
    assert!(modal.supported);
    assert_eq!(modal.fields[0].kind, TEXT_DISPLAY);
    assert_eq!(modal.fields[0].value, "Warning: this action is permanent.");
    assert!(modal.valid());
    assert_eq!(
        modal.submitted().0,
        json!([
            {"type": 10},
            {"type": 1, "components": [{"type": 4, "custom_id": "answer", "value": "Ready"}]}
        ])
    );
}

#[test]
fn a_form_with_a_part_icebreak_cant_fill_still_shows_the_rest() {
    let modal = InteractionModal::parse(json!({
        "id": "42", "channel_id": "7", "custom_id": "edit",
        "application": {"id": "3"}, "title": "Edit",
        "components": [
            {"type": 18, "label": "Name", "component": {"type": 4, "custom_id": "name"}},
            {"type": 18, "label": "Proof", "component": {"type": 99, "custom_id": "file"}},
            {"type": 1, "components": []},
            {"type": 99}
        ]
    }))
    .unwrap();
    assert!(!modal.supported);
    assert!(!modal.valid());
    let kinds: Vec<_> = modal.fields.iter().map(|field| field.kind).collect();
    assert_eq!(kinds, [TEXT_INPUT, UNSUPPORTED, UNSUPPORTED, UNSUPPORTED]);
    assert_eq!(modal.fields[1].label, "Proof");
}

#[test]
fn a_form_icebreak_cant_read_says_so() {
    let mut app = new_application();
    with_buttons(&mut app, "d:1", &["form"]);
    app.dispatch(Action::Overlay(OverlayAction::UseButton {
        item: "d:1".into(),
        custom_id: "form".into(),
    }));
    let nonce = only_pending(&app);
    app.apply(Event::Apps(AppsEvent::InteractionModal(
        json!({"nonce": nonce, "title": "No id"}),
    )));
    assert!(app.state.interaction_modal.is_none());
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Icebreak couldn't show this app's form.")
    );
    assert!(app.state.interactions.pending.is_empty());
}

#[test]
fn a_control_names_its_app_or_else_its_bot_author() {
    // Discord's client sends the message's application_id, or else its
    // author's id, which a bot's user shares with its app.
    let mut app = with_messages(vec![
        bot_message("d:1", None),
        bot_message("d:2", Some("8")),
    ]);
    let Some(Interaction::Component {
        guild,
        channel,
        message,
        message_flags,
        application,
        component_type,
        custom_id,
        values,
        ..
    }) = click(&mut app, "d:1")
    else {
        panic!("a click goes to Discord");
    };
    assert_eq!(application, "3");
    assert_eq!(guild.as_deref(), Some("10"));
    assert_eq!((channel.as_str(), message.as_str()), ("7", "1"));
    assert_eq!(message_flags, 1 << 15);
    assert_eq!((component_type, custom_id.as_str()), (2, "approve"));
    assert_eq!(values, None);
    let Some(Interaction::Component { application, .. }) = click(&mut app, "d:2") else {
        panic!("a click goes to Discord");
    };
    assert_eq!(application, "8");
}

#[test]
fn a_waiting_control_holds_back_only_its_own_message() {
    let mut app = with_messages(vec![bot_message("d:1", None), bot_message("d:2", None)]);
    let first = nonce_of(click(&mut app, "d:1"));
    assert!(click(&mut app, "d:1").is_none(), "one at a time a message");
    assert!(click(&mut app, "d:2").is_some());
    assert!(app.state.interactions.busy("d:1"));
    assert_eq!(app.state.interactions.newest_busy(), Some("d:2"));
    app.apply(Event::Apps(AppsEvent::InteractionSucceeded(first)));
    assert!(!app.state.interactions.busy("d:1"));
    assert!(app.state.interactions.busy("d:2"));
    assert!(click(&mut app, "d:1").is_some());
}

#[test]
fn a_failed_control_says_why_under_its_message() {
    let mut app = with_messages(vec![bot_message("d:1", None)]);
    let nonce = nonce_of(click(&mut app, "d:1"));
    app.apply(Event::Apps(AppsEvent::InteractionFailed {
        nonce: nonce.clone(),
        reason: "This interaction failed".into(),
    }));
    assert_eq!(
        app.state.interaction_failed,
        Some(("d:1".into(), "This interaction failed".into()))
    );
    assert!(app.state.notice.is_none());
    // What comes after for the same nonce changes nothing.
    app.apply(Event::Apps(AppsEvent::InteractionSettled(nonce)));
    assert_eq!(
        app.state
            .interaction_failed
            .as_ref()
            .map(|(_, why)| why.as_str()),
        Some("This interaction failed")
    );
    // Trying again takes the line away.
    let nonce = nonce_of(click(&mut app, "d:1"));
    assert!(app.state.interaction_failed.is_none());
    // A bot that never answers: Discord's client says so.
    app.apply(Event::Apps(AppsEvent::InteractionSettled(nonce)));
    assert_eq!(
        app.state.interaction_failed,
        Some(("d:1".into(), NO_ANSWER.into()))
    );
}

#[test]
fn a_form_takes_the_server_of_the_control_that_asked_for_it() {
    let mut app = with_messages(vec![bot_message("d:1", None)]);
    let nonce = nonce_of(click(&mut app, "d:1"));
    // Discord's INTERACTION_MODAL_CREATE names no server.
    let form = |nonce: &str| {
        json!({
            "id": "42", "channel_id": "7", "custom_id": "rollback", "nonce": nonce,
            "application": {"id": "3"}, "title": "Roll back",
            "components": [{"type": 18, "label": "Why", "component": {"type": 4, "custom_id": "why", "style": 2}}]
        })
    };
    app.apply(Event::Apps(AppsEvent::InteractionModal(form(&nonce))));
    assert!(!app.state.interactions.busy("d:1"));
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert_eq!(modal.guild_id.as_deref(), Some("10"));
    assert_eq!(modal.title, "Roll back");
    // Submitting it incomplete says so in the form, until it's filled.
    assert!(
        app.dispatch(Action::Overlay(OverlayAction::SubmitModal))
            .is_empty()
    );
    assert!(
        app.state
            .interaction_modal
            .as_ref()
            .unwrap()
            .error
            .is_some()
    );
    app.dispatch(Action::Overlay(OverlayAction::SetModalField {
        index: 0,
        value: "Broke the login".into(),
    }));
    assert!(
        app.state
            .interaction_modal
            .as_ref()
            .unwrap()
            .error
            .is_none()
    );
    let sent = app.dispatch(Action::Overlay(OverlayAction::SubmitModal));
    let [Effect::Backend(Command::Apps(AppsCommand::Interact(interaction)))] = sent.as_slice()
    else {
        panic!("the form is sent");
    };
    let Interaction::Modal {
        nonce,
        guild,
        application,
        components,
        ..
    } = interaction.as_ref()
    else {
        panic!("a form's interaction");
    };
    assert_eq!(guild.as_deref(), Some("10"));
    assert_eq!(application, "3");
    assert_eq!(
        *components,
        json!([{"type": 18, "component": {"type": 4, "custom_id": "why", "value": "Broke the login"}}])
    );
    assert!(app.state.interaction_modal.as_ref().unwrap().saving());
    app.apply(Event::Apps(AppsEvent::InteractionSucceeded(nonce.clone())));
    assert!(app.state.interaction_modal.is_none());
    // One that comes after its control stopped waiting still opens,
    // in the server of its channel.
    app.state.rooms = vec![Arc::new(preview_room("discord:10:7", "general", false, 0))];
    app.apply(Event::Apps(AppsEvent::InteractionModal(form("long gone"))));
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert_eq!(modal.guild_id.as_deref(), Some("10"));
}
