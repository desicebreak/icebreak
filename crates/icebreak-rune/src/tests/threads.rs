//! Headless tests for Threads, Forum channels, Create Poll modal, New DM modal,
//! and composer mention autocomplete.
use icebreak_model::capability::Capability;

use std::sync::Arc;

use icebreak_app_state::{Action, ForumView, Navigation, NewDm, OverlayAction};
use icebreak_model::{
    chat::{ChatMessage, Contact, ListedThread, MentionGroup, ThreadLink},
    network::Network,
};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn type_into(runtime: &mut Runtime<Window>, text: &str) {
    for ch in text.chars() {
        runtime.key(KeyEvent {
            key: Key::Text(ch.to_string()),
            mods: Mods::default(),
        });
    }
    runtime.frame(1.0 / 60.0);
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

#[test]
fn thread_link_opens_aside_panel_syncs_draft_and_closes_on_escape() {
    let mut runtime = preview();
    let thread_id = "discord:10:thread-1".to_owned();
    {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().online = true;
        if let Some(selected) = state.selected.clone()
            && let Some(room) = state.rooms.iter_mut().find(|r| r.id == selected)
        {
            Arc::make_mut(room).network = Network::Discord;
        }
        let mut thread_room = (*state.rooms[0]).clone();
        thread_room.id = thread_id.clone();
        thread_room.name = "Design discussion".into();
        thread_room.network = Network::Discord;
        thread_room.direct = false;
        thread_room.voice = false;
        thread_room.forum = false;
        thread_room.read_only = false;
        thread_room.parent = state.selected.clone();
        thread_room.capabilities.insert(Capability::Threads);
        state.rooms.push(Arc::new(thread_room));
        let msgs = Arc::make_mut(&mut state.messages);
        if let Some(last) = msgs.last_mut() {
            Arc::make_mut(last).thread = Some(Box::new(ThreadLink {
                room: thread_id.clone(),
                name: "Design discussion".into(),
                messages: Some(2),
                archived: false,
                recent: None,
                active_ms: 0,
            }));
        }
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    let link_key = format!("thread/link/{thread_id}");
    assert!(
        runtime.find(&link_key).is_some(),
        "message thread card renders"
    );
    press(&mut runtime, &link_key);

    // Populate aside messages as the backend would after ThreadOpened.
    {
        let state = &mut runtime.state.client.app.state;
        let aside = state.aside.as_mut().expect("OpenAside opened aside panel");
        aside.ready = true;
        aside.history_start = true;
        aside.messages = Arc::new(vec![Arc::new(ChatMessage {
            item: "t-msg-1".into(),
            author: "Maya".into(),
            body: "First thread reply".into(),
            time: "12:00".into(),
            ..ChatMessage::default()
        })]);
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("aside/panel").is_some(), "aside panel shows");
    assert!(
        runtime.find("aside/msg/t-msg-1").is_some(),
        "aside thread message renders"
    );

    press(&mut runtime, "aside/composer");
    type_into(&mut runtime, "Looks great!");
    assert_eq!(runtime.state.client.state().aside_draft(), "Looks great!");

    // First Escape unfocuses the text input; second Escape dismisses the aside panel.
    escape(&mut runtime);
    if runtime.state.client.state().aside.is_some() {
        escape(&mut runtime);
    }
    assert!(
        runtime.state.client.state().aside.is_none(),
        "Escape closes aside thread panel"
    );
}

#[test]
fn forum_channel_renders_posts_and_new_post_form_discard_flow() {
    let mut runtime = preview();
    let forum_id = "discord:10:forum-1".to_owned();
    let post_id = "discord:10:post-1".to_owned();
    {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().online = true;
        let mut forum_room = (*state.rooms[0]).clone();
        forum_room.id = forum_id.clone();
        forum_room.name = "showcase".into();
        forum_room.network = Network::Discord;
        forum_room.direct = false;
        forum_room.voice = false;
        forum_room.forum = true;
        forum_room.read_only = false;
        forum_room.capabilities.insert(Capability::Threads);
        state.rooms.push(Arc::new(forum_room));
        state.selected = Some(forum_id.clone());
        let mut forum = ForumView::default();
        forum.list.room = forum_id;
        forum.list.archived.push(ListedThread {
            room: post_id.clone(),
            name: "Rune migration demo".into(),
            replies: 5,
            pinned: true,
            ..ListedThread::default()
        });
        state.forum = Some(forum);
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("forum/view").is_some(), "forum view opens");
    assert!(
        runtime.find(&format!("forum/post/{post_id}")).is_some(),
        "forum post card renders"
    );

    press(&mut runtime, "forum/sort");
    press(&mut runtime, "forum/sort/date");
    assert!(
        runtime
            .state
            .client
            .state()
            .forum()
            .is_some_and(|f| f.by_creation)
    );

    press(&mut runtime, "forum/new-post");
    assert!(runtime.find("forum/post-form").is_some());
    press(&mut runtime, "forum/post-title");
    type_into(&mut runtime, "My new post");
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .new_post()
            .map(|p| p.title.as_str()),
        Some("My new post")
    );
    press(&mut runtime, "forum/post-cancel");
    assert!(
        runtime.find("forum/post/leaving").is_some(),
        "closing with text prompts to discard"
    );
    press(&mut runtime, "forum/post/leave");
    assert!(runtime.state.client.state().new_post().is_none());
}

#[test]
fn create_poll_modal_edits_question_answers_and_closes_on_escape() {
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().online = true;
        if let Some(selected) = state.selected.clone()
            && let Some(room) = state.rooms.iter_mut().find(|r| r.id == selected)
        {
            let r = Arc::make_mut(room);
            r.network = Network::Discord;
            r.capabilities = Network::Discord.capabilities();
            r.direct = true;
        }
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    press(&mut runtime, "composer/tools-toggle");
    assert!(
        runtime.find("composer/create-poll").is_some(),
        "Create a Poll button shows in tools bar"
    );
    press(&mut runtime, "composer/create-poll");
    assert!(
        runtime.find("poll-draft/modal").is_some(),
        "Create a Poll modal opens"
    );

    press(&mut runtime, "poll-draft/question");
    type_into(&mut runtime, "Tabs or spaces?");
    press(&mut runtime, "poll-draft/answer/0");
    type_into(&mut runtime, "Spaces");
    press(&mut runtime, "poll-draft/add-answer");
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .poll_draft
            .as_ref()
            .map(|d| d.answers.len()),
        Some(3)
    );
    // The durations wrap onto a second line, which puts the switch below
    // the dialog's fold: scroll to it as a person would.
    let (x, y) = runtime.find("poll-draft/dur/6").expect("a duration");
    runtime.wheel(x, y, -400.0);
    for _ in 0..20 {
        runtime.frame(1.0 / 60.0);
    }
    press(&mut runtime, "poll-draft/multiselect");
    assert!(
        runtime
            .state
            .client
            .state()
            .poll_draft
            .as_ref()
            .is_some_and(|d| d.multiselect && d.can_post())
    );

    escape(&mut runtime);
    assert!(runtime.state.client.state().poll_draft.is_none());
}

#[test]
fn new_dm_modal_and_mention_autocomplete_work() {
    let mut runtime = preview();

    {
        let state = &mut runtime.state.client.app.state;
        state.mention_groups.push(MentionGroup {
            name: "everyone".into(),
            mention: "@everyone".into(),
            color: None,
            channel: false,
            voice: false,
        });
    }
    press(&mut runtime, "composer");
    type_into(&mut runtime, "Hey @ever");
    assert!(
        runtime.find("composer/mentions").is_some(),
        "mention autocomplete bar appears"
    );
    press(&mut runtime, "mention/item/0");
    assert_eq!(runtime.state.composer.text, "Hey @everyone ");
    assert!(runtime.find("composer/mentions").is_none());

    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::DirectMessages,
        )));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    press(&mut runtime, "dm/new");
    {
        let state = &mut runtime.state.client.app.state;
        state.new_dm = Some(NewDm {
            query: String::new(),
            discord: vec![Contact {
                id: "u-99".into(),
                name: "Ada".into(),
                avatar: None,
                detail: "Discord friend".into(),
                discord: true,
            }],
            matrix: vec![],
            starting: false,
            error: None,
        });
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("new-dm/modal").is_some());
    assert!(runtime.find("new-dm/contact/u-99").is_some());

    escape(&mut runtime);
    assert!(runtime.state.client.state().new_dm.is_none());
}
