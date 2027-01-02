//! Audit Log in a Discord server's settings.

use serde_json::{Value, json};

use super::*;
use icebreak_discord_proto::ready::permission;
use icebreak_protocol::chat::{
    AuditChange, AuditEntry, AuditLog, AuditQuery, AuditUser, ServerSettingsPage, SettingsSection,
};

const SERVER: &str = "discord:10";

/// A snowflake made `minutes` after a fixed time.
fn at(minutes: u64) -> String {
    ((1_790_000_000_000 + minutes * 60_000 - 1_420_070_400_000) << 22).to_string()
}

fn entry(minutes: u64, action: u16, target: Option<&str>, user: &str) -> AuditEntry {
    AuditEntry {
        id: at(minutes),
        action,
        target: target.map(str::to_owned),
        user: Some(user.to_owned()),
        reason: None,
        changes: vec![],
        options: Value::Null,
    }
}

fn changed(key: &str, old: Value, new: Value) -> AuditChange {
    AuditChange {
        key: key.into(),
        old,
        new,
    }
}

fn log(entries: Vec<AuditEntry>) -> AuditLog {
    let user = |name: &str| AuditUser {
        name: name.into(),
        avatar: format!("https://cdn/{name}.png"),
    };
    AuditLog {
        entries,
        users: [("1", user("alice")), ("5", user("mallory"))]
            .into_iter()
            .map(|(id, user)| (id.to_owned(), user))
            .collect(),
        names: Default::default(),
    }
}

/// Audit Log open, for Alice holding View Audit Log.
fn open() -> Application {
    let mut app = discord_server();
    change_server(&mut app, |server| {
        server.put_role(&json!({"id": "20", "name": "Mods", "position": 2,
                                "permissions": permission::VIEW_AUDIT_LOG.to_string()}));
    });
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        SERVER.into(),
    )));
    app
}

fn page(app: &Application) -> &AuditLogPage {
    match &app.state.server_settings.as_ref().unwrap().page {
        Some(SettingsPage::AuditLog(page)) => page,
        _ => panic!("Audit Log isn't open"),
    }
}

/// A sentence as plain text, bold in `**`.
fn words(words: &AuditWords) -> String {
    words
        .spans()
        .map(|span| match span {
            AuditSpan::Text(text) => text.to_owned(),
            AuditSpan::Bold(text) => format!("**{text}**"),
            AuditSpan::Time(seconds) => format!("**<{seconds}>**"),
        })
        .collect()
}

fn titles(app: &Application) -> Vec<String> {
    page(app).rows.iter().map(|row| words(&row.title)).collect()
}

fn lines(row: &AuditRow) -> Vec<String> {
    row.lines.iter().map(|line| words(&line.words)).collect()
}

fn asked(effects: &[Effect]) -> Option<&AuditQuery> {
    match effects {
        [Effect::Backend(Command::Server(ServerCommand::AuditLog { server, query }))]
            if server == SERVER =>
        {
            Some(query)
        }
        _ => None,
    }
}

#[test]
fn audit_log_opens_with_view_audit_log_before_bans() {
    let mut app = open();
    assert_eq!(
        app.settings_sections(SERVER),
        [SettingsSection::AuditLog, SettingsSection::Bans]
    );
    assert!(app.state.server_settings.as_ref().unwrap().immediate());
    // The first page comes as the section's.
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: SERVER.into(),
        section: SettingsSection::AuditLog,
        result: Ok(ServerSettingsPage::AuditLog(log(vec![]))),
    }));
    assert!(page(&app).rows.is_empty() && !page(&app).older && !page(&app).failed);
}

#[test]
fn entries_read_as_discords_sentences_and_lines() {
    let mut app = open();
    let mut kick = entry(60, 20, Some("5"), "1");
    kick.reason = Some("spam".into());
    let mut role = entry(50, 31, Some("30"), "1");
    role.changes = vec![
        changed("name", json!("Helpers"), json!("Helpers+")),
        changed(
            "permissions",
            json!("0"),
            json!((permission::KICK_MEMBERS | permission::VIEW_CHANNEL).to_string()),
        ),
    ];
    // Two nickname changes close together read as one row.
    let mut nick = entry(40, 24, Some("5"), "1");
    nick.changes = vec![changed("nick", Value::Null, json!("Mal"))];
    let mut nick_again = entry(45, 24, Some("5"), "1");
    nick_again.changes = vec![
        changed("nick", json!("Mal"), json!("Mallory")),
        changed(
            "communication_disabled_until",
            Value::Null,
            json!("2026-10-21T16:20:00+00:00"),
        ),
    ];
    let mut overwrite = entry(30, 13, Some("11"), "1");
    overwrite.options = json!({"id": "30", "type": "0", "role_name": "Helpers"});
    overwrite.changes = vec![
        changed(
            "allow",
            Value::Null,
            json!(permission::MANAGE_CHANNELS.to_string()),
        ),
        changed("type", Value::Null, json!(0)),
    ];
    // A channel deleted later is named by what the deletion recorded.
    let mut renamed = entry(10, 11, Some("77"), "1");
    renamed.changes = vec![changed("topic", Value::Null, json!("cats"))];
    let mut deleted = entry(20, 12, Some("77"), "1");
    deleted.changes = vec![
        changed("name", json!("old-chat"), Value::Null),
        changed("type", json!(0), Value::Null),
    ];
    let mut moved = entry(5, 26, None, "1");
    moved.options =
        json!({"channel_id": "14", "count": "3", "unique_count": "1", "member_id": "5"});
    let unknown = entry(1, 999, None, "9");
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: SERVER.into(),
        section: SettingsSection::AuditLog,
        result: Ok(ServerSettingsPage::AuditLog(log(vec![
            kick, role, nick_again, nick, overwrite, deleted, renamed, moved, unknown,
        ]))),
    }));
    assert_eq!(
        titles(&app),
        [
            "**alice** kicked **mallory**",
            "**alice** updated the role **Helpers**",
            "**alice** updated **mallory**",
            "**alice** created channel overrides for **#general**",
            "**alice** removed **#old-chat**",
            "**alice** made changes to **#old-chat**",
            "**alice** moved **mallory** to **Lounge** (**3 actions**)",
            "**Unknown User** made changes",
        ]
    );
    let rows = &page(&app).rows;
    assert_eq!(lines(&rows[0]), ["With reason **spam**"]);
    assert_eq!(rows[0].kind, AuditKind::Delete);
    let actor = rows[0]
        .actor
        .map(|index| &page(&app).actors[index as usize].1);
    assert_eq!(actor.unwrap().avatar, "https://cdn/alice.png");
    assert_eq!(
        lines(&rows[1]),
        [
            "Changed the name from **Helpers** to **Helpers+**",
            "**Granted** permissions",
        ]
    );
    assert_eq!(rows[1].lines[1].items, ["Kick Members", "View Channels"]);
    // The details have a field's two values, and where the row's things are.
    let sides = rows[1].lines[0].sides.as_deref().unwrap();
    assert_eq!(
        (sides.was.as_str(), sides.now.as_str()),
        ("Helpers", "Helpers+")
    );
    assert!(rows[0].lines[0].reason && rows[0].lines[0].sides.is_none());
    assert_eq!(
        (rows[0].target.as_deref(), &*rows[0].about),
        (Some("5"), "mallory")
    );
    assert_eq!((rows[2].action, rows[2].entries), (24, 2));
    // Grouped: the oldest's id, both times, every change in order.
    assert_eq!(
        (rows[2].id.to_string(), rows[2].start < rows[2].end),
        (at(40), true)
    );
    assert_eq!(
        lines(&rows[2]),
        [
            "Set their nickname to **Mal**",
            "Changed their nickname from **Mal** to **Mallory**",
            "Set timeout for user until **<1792599600>**",
        ]
    );
    assert_eq!(
        lines(&rows[3]),
        ["**Granted** a permission for **Helpers**"]
    );
    assert_eq!(rows[3].lines[0].items, ["Manage Channel"]);
    // A deletion shows only its reason.
    assert!(rows[4].lines.is_empty());
    assert_eq!(lines(&rows[5]), ["Set the topic to **cats**"]);
}

#[test]
fn filters_and_older_pages_ask_discord_and_drop_what_came_too_late() {
    let mut app = open();
    let full: Vec<AuditEntry> = (0..AUDIT_PAGE as u64)
        .rev()
        .map(|n| entry(n * 60, 22, Some("5"), "1"))
        .collect();
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: SERVER.into(),
        section: SettingsSection::AuditLog,
        result: Ok(ServerSettingsPage::AuditLog(log(full))),
    }));
    assert!(page(&app).older);
    assert_eq!(page(&app).actors.len(), 1);

    // Older entries start from the last row.
    let more = app.dispatch(Action::Settings(SettingsAction::AuditLog(AuditInput::More)));
    let older = asked(&more).cloned().unwrap();
    assert_eq!(older.before.as_deref(), Some(at(0).as_str()));
    assert!(
        app.dispatch(Action::Settings(SettingsAction::AuditLog(AuditInput::More)))
            .is_empty(),
        "one at a time"
    );
    app.apply(Event::Server(ServerEvent::AuditLogLoaded {
        server: SERVER.into(),
        query: older,
        result: Ok(log(vec![entry(0, 20, Some("5"), "5")])),
    }));
    assert_eq!(page(&app).rows.len(), AUDIT_PAGE + 1);
    assert!(!page(&app).older);
    assert_eq!(page(&app).actors.len(), 2);

    // A filter starts again from the newest.
    let filtered = app.dispatch(Action::Settings(SettingsAction::AuditLog(
        AuditInput::User(Some("5".into())),
    )));
    let query = asked(&filtered).cloned().unwrap();
    assert_eq!(
        query,
        AuditQuery {
            before: None,
            user: Some("5".into()),
            action: None
        }
    );
    // Those fetched that match show meanwhile.
    assert_eq!(page(&app).rows.len(), 1);
    assert!(page(&app).fetching());
    assert_eq!(page(&app).summary.entries, AUDIT_PAGE as u32 + 1);
    // An answer to another query is dropped.
    app.apply(Event::Server(ServerEvent::AuditLogLoaded {
        server: SERVER.into(),
        query: AuditQuery::default(),
        result: Ok(log(vec![entry(0, 20, Some("5"), "1")])),
    }));
    assert!(page(&app).fetching());
    app.apply(Event::Server(ServerEvent::AuditLogLoaded {
        server: SERVER.into(),
        query,
        result: Err("no".into()),
    }));
    assert!(page(&app).failed && !page(&app).fetching());
    assert_eq!(page(&app).rows.len(), 1);
    // With no filter everything fetched is back, and nothing is asked.
    let all = app.dispatch(Action::Settings(SettingsAction::AuditLog(
        AuditInput::User(None),
    )));
    assert!(all.is_empty());
    assert_eq!(page(&app).rows.len(), AUDIT_PAGE + 1);

    // Another filter while Discord answers takes its place.
    let filter = |app: &mut Application, action| {
        let effects = app.dispatch(Action::Settings(SettingsAction::AuditLog(
            AuditInput::Action(action),
        )));
        asked(&effects).cloned()
    };
    assert_eq!(filter(&mut app, Some(20)).unwrap().action, Some(20));
    assert_eq!(filter(&mut app, Some(22)).unwrap().action, Some(22));
    assert_eq!(page(&app).rows.len(), AUDIT_PAGE);
}

#[test]
fn a_row_opens_its_lines_one_at_a_time() {
    let mut app = open();
    let mut first = entry(10, 20, Some("5"), "1");
    first.reason = Some("spam".into());
    let mut second = entry(5, 22, Some("5"), "1");
    second.reason = Some("more spam".into());
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: SERVER.into(),
        section: SettingsSection::AuditLog,
        result: Ok(ServerSettingsPage::AuditLog(log(vec![
            first,
            second,
            entry(1, 23, Some("5"), "1"),
        ]))),
    }));
    let toggle = |app: &mut Application, row| {
        app.dispatch(Action::Settings(SettingsAction::AuditLog(
            AuditInput::Toggle(row),
        )));
    };
    let ids: Vec<u64> = page(&app).rows.iter().map(|row| row.id).collect();
    assert_eq!(page(&app).chosen().map(|row| row.id), Some(ids[0]));
    toggle(&mut app, ids[0]);
    assert_eq!(page(&app).open, Some(ids[0]));
    toggle(&mut app, ids[1]);
    assert_eq!(page(&app).open, Some(ids[1]));
    // A row with nothing to show doesn't open, but its details show beside
    // the list.
    toggle(&mut app, ids[2]);
    assert_eq!(page(&app).open, Some(ids[1]));
    toggle(&mut app, ids[1]);
    assert_eq!(page(&app).open, None);
    app.dispatch(Action::Settings(SettingsAction::AuditLog(
        AuditInput::Choose(ids[2]),
    )));
    assert_eq!(page(&app).chosen().map(|row| row.id), Some(ids[2]));
}
