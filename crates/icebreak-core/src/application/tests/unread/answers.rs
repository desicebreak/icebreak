use super::*;

const GENERAL: &str = "discord:10:21";

fn answer(app: &mut Application, text: &str) -> Vec<Effect> {
    app.dispatch(Action::AnswerNotified {
        room: GENERAL.into(),
        text: text.into(),
    })
}

fn answered(result: Result<(), String>) -> Event {
    Event::Room(RoomEvent::Answered {
        room: GENERAL.into(),
        body: "on my way".into(),
        result,
    })
}

#[test]
fn an_answer_goes_to_its_conversation_without_opening_it_and_reads_it() {
    let mut app = connected();
    app.apply(unread_channel(true, 103));
    let open = app.state.selected.clone();
    assert_ne!(open.as_deref(), Some(GENERAL));
    app.state.drafts.insert(GENERAL.into(), "half".into());

    assert!(answer(&mut app, "  ").is_empty());
    assert!(matches!(
        answer(&mut app, "on my way").as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Answer { room, body }))]
            if room == GENERAL && body == "on my way"
    ));
    assert!(matches!(
        app.apply(answered(Ok(()))).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. }))] if room == GENERAL
    ));
    assert_eq!(app.state.selected, open, "nothing opens");
    assert_eq!(app.state.drafts[GENERAL], "half");
}

#[test]
fn an_answer_that_failed_is_kept_in_the_composer_and_told_of() {
    let mut app = connected();
    app.apply(unread_channel(true, 103));
    app.state.drafts.insert(GENERAL.into(), "half".into());
    answer(&mut app, "on my way");
    assert!(matches!(
        app.apply(answered(Err("offline".into()))).as_slice(),
        [Effect::Notify(alert)] if alert.room == GENERAL && alert.title.contains("general")
    ));
    assert_eq!(app.state.drafts[GENERAL], "half\non my way");
}
