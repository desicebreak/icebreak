//! Headless tests for Audit Log, Safety Setup and Bans: their panes on a
//! wide window, what they fold to on a narrow one, and what each asks for.

use std::sync::Arc;

use icebreak_app_state::{
    Action, AuditKind, AuditLine, AuditLogPage, AuditRow, AuditSides, AuditWords, BanInput,
    BansPage, SafetyPage, ServerSettings, SettingsAction, SettingsPage,
};
use icebreak_protocol::chat::{
    AuditUser, Ban, BanRecord, GuildSettings, RoleMember, SettingsSection,
};
use rune::Runtime;

use super::{mobile_nav::phone, press, preview};
use crate::window::Window;

const SERVER: &str = "1400000000000000100";
const ULTRAWIDE: (f32, f32) = (3440.0, 1440.0);
const LAPTOP: (f32, f32) = (1280.0, 800.0);

fn open(
    runtime: &mut Runtime<Window>,
    size: (f32, f32),
    section: SettingsSection,
    page: SettingsPage,
) {
    runtime.set_viewport(size, 1.0);
    runtime.state.client.app.state.server_settings = Some(ServerSettings {
        server: SERVER.into(),
        section,
        page: Some(page),
        reading: None,
        saving: false,
        error: None,
        nudge: 0,
        ownership: None,
    });
    runtime.invalidate();
    settle(runtime);
}

fn settle(runtime: &mut Runtime<Window>) {
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

fn says(runtime: &Runtime<Window>, words: &str) -> bool {
    let elements = runtime.elements();
    elements.iter().any(|e| e.text.as_deref() == Some(words))
}

fn built(runtime: &Runtime<Window>, prefix: &str) -> usize {
    let elements = runtime.elements();
    let keys = elements.iter().filter_map(|e| e.key.as_deref());
    keys.filter(|key| key.starts_with(prefix)).count()
}

/// Where the element `key` is drawn.
fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    let elements = runtime.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found.unwrap_or_else(|| panic!("no element {key}")).rect
}

/// `count` entries an hour apart, by Ada and Brian in turn, the newest's
/// name changed for a reason.
fn log(count: u64) -> AuditLogPage {
    let actors = [("11", "ada"), ("12", "brian")].map(|(id, name)| {
        let user = AuditUser {
            name: name.into(),
            avatar: String::new(),
        };
        (id.to_owned(), user)
    });
    let row = |n: u64| {
        let lines = if n == 0 {
            vec![
                AuditLine {
                    words: AuditWords("With reason \u{1}tidier\u{1}".into()),
                    reason: true,
                    ..AuditLine::default()
                },
                AuditLine {
                    words: AuditWords("Changed the name".into()),
                    sides: Some(Box::new(AuditSides {
                        was: "old-name".into(),
                        now: "new-name".into(),
                    })),
                    ..AuditLine::default()
                },
            ]
        } else {
            vec![]
        };
        Arc::new(AuditRow {
            id: 10_000 - n,
            actor: Some((n % 2) as u32),
            action: if n.is_multiple_of(2) { 11 } else { 20 },
            entries: 1,
            title: AuditWords(format!("entry {n}")),
            target: Some("77".into()),
            start: 1_790_000_000 - n * 3600,
            end: 1_790_000_000 - n * 3600,
            kind: AuditKind::Update,
            lines,
            ..AuditRow::default()
        })
    };
    let mut page = AuditLogPage {
        rows: (0..count).map(row).collect(),
        actors: actors.into(),
        ..AuditLogPage::default()
    };
    page.arrange();
    page
}

fn audit(runtime: &Runtime<Window>) -> &AuditLogPage {
    let settings = runtime.state.client.state().server_settings.as_ref();
    match settings.and_then(|settings| settings.page.as_ref()) {
        Some(SettingsPage::AuditLog(page)) => page,
        _ => panic!("Audit Log isn't open"),
    }
}

fn open_log(runtime: &mut Runtime<Window>, size: (f32, f32), page: AuditLogPage) {
    open(
        runtime,
        size,
        SettingsSection::AuditLog,
        SettingsPage::AuditLog(Box::new(page)),
    );
}

#[test]
fn an_ultrawides_log_has_the_details_and_the_summary_beside_it_and_filters_at_once() {
    let mut runtime = preview();
    open_log(&mut runtime, ULTRAWIDE, log(400));
    // The newest entry's details show until another is chosen.
    assert!(says(&runtime, "old-name") && says(&runtime, "new-name"));
    assert!(says(&runtime, "tidier"));
    let rows = built(&runtime, "server-settings/audit/");
    assert!(
        (20..250).contains(&rows),
        "only those near the view: {rows}"
    );
    let (list, details, side) = (
        rect(&runtime, "server-settings/audit-list"),
        rect(&runtime, "server-settings/audit-details"),
        rect(&runtime, "server-settings/audit-side"),
    );
    assert!(list[0] + list[2] <= details[0] && details[0] + details[2] <= side[0]);
    let card = rect(&runtime, "server-settings");
    for pane in [list, details, side] {
        assert!(pane[1] + pane[3] < card[1] + card[3], "ends in the card");
        assert!(pane[1] + pane[3] > card[1] + card[3] - 60.0, "fills it");
    }
    let end = side[0] + side[2];
    assert!(end < card[0] + card[2] && end > card[0] + card[2] - 60.0);

    press(&mut runtime, "server-settings/audit/9999");
    settle(&mut runtime);
    assert_eq!(audit(&runtime).open, Some(9999));
    assert!(!says(&runtime, "old-name"));

    // A person filters those loaded before Discord answers, and a second
    // press has them all back.
    press(&mut runtime, "server-settings/audit-by/12");
    settle(&mut runtime);
    assert_eq!(audit(&runtime).rows.len(), 200);
    assert!(audit(&runtime).fetching());
    assert_eq!(audit(&runtime).summary.entries, 400);
    press(&mut runtime, "server-settings/audit-by/12");
    settle(&mut runtime);
    assert_eq!(audit(&runtime).rows.len(), 400);
    press(&mut runtime, "server-settings/audit-of/20");
    assert_eq!(audit(&runtime).action, Some(20));
}

#[test]
fn a_laptops_log_keeps_the_details_and_puts_the_filters_over_it() {
    let mut runtime = preview();
    open_log(&mut runtime, LAPTOP, log(60));
    assert!(says(&runtime, "old-name"));
    assert!(runtime.find("server-settings/audit-side").is_none());
    assert!(runtime.find("server-settings/audit-user").is_some());
    let (pane, card) = (
        rect(&runtime, "server-settings/audit-details"),
        rect(&runtime, "server-settings"),
    );
    assert!(pane[1] + pane[3] < card[1] + card[3]);
    assert!(pane[0] + pane[2] < card[0] + card[2]);
}

#[test]
fn a_phones_log_opens_its_rows_and_older_entries_come_as_the_end_nears() {
    let mut runtime = phone();
    runtime.state.mobile.detail = true;
    let mut page = log(3);
    page.older = true;
    page.oldest = Some("9998".into());
    open_log(&mut runtime, (390.0, 844.0), page);
    let asked = audit(&runtime).asking.as_ref();
    assert_eq!(
        asked.and_then(|query| query.before.as_deref()),
        Some("9998")
    );
    assert!(!says(&runtime, "With reason tidier"));
    press(&mut runtime, "server-settings/audit/10000");
    settle(&mut runtime);
    assert!(says(&runtime, "With reason tidier"));
    press(&mut runtime, "server-settings/audit/10000");
    assert_eq!(audit(&runtime).open, None);
}

fn banned(count: usize) -> BansPage {
    BansPage::new(
        (0..count)
            .map(|n| Ban {
                user: RoleMember {
                    id: (1_500_000_000_000_000_000 + n as u64).to_string(),
                    name: format!("Banned {n}"),
                    username: None,
                    avatar: String::new(),
                },
                reason: (n % 2 == 0).then(|| format!("Reason {n}")),
            })
            .collect(),
    )
}

fn bans(runtime: &Runtime<Window>) -> &BansPage {
    let settings = runtime.state.client.state().server_settings.as_ref();
    match settings.and_then(|settings| settings.page.as_ref()) {
        Some(SettingsPage::Bans(page)) => page,
        _ => panic!("Bans isn't open"),
    }
}

#[test]
fn wide_bans_stand_in_columns_with_their_reasons_and_the_chosen_ones_details() {
    let mut runtime = preview();
    let page = SettingsPage::Bans(Box::new(banned(1000)));
    open(&mut runtime, ULTRAWIDE, SettingsSection::Bans, page);
    let at = |n: u64| format!("server-settings/ban/{}", 1_500_000_000_000_000_000 + n);
    let (first, second) = (rect(&runtime, &at(0)), rect(&runtime, &at(1)));
    assert_eq!(first[1], second[1], "side by side");
    assert!(says(&runtime, "Reason 2"));
    let cards = built(&runtime, "server-settings/ban/");
    assert!(cards < 700, "only those near the view: {cards}");
    assert!(bans(&runtime).seen.end > 0 && !bans(&runtime).fetching);

    press(&mut runtime, &at(3));
    settle(&mut runtime);
    assert_eq!(
        bans(&runtime)
            .chosen_ban()
            .map(|ban| ban.user.name.as_str()),
        Some("Banned 3")
    );
    assert!(bans(&runtime).open.is_none());

    // What's typed narrows them as it's typed.
    press(&mut runtime, "server-settings/bans-search");
    runtime.paste("banned 99");
    settle(&mut runtime);
    assert_eq!(bans(&runtime).matches.len(), 11);
    assert!(runtime.find("server-settings/bans-search-go").is_some());
}

#[test]
fn safety_setup_spreads_its_parts_and_says_why_a_switch_is_locked() {
    let mut runtime = preview();
    let page = || SettingsPage::Safety(SafetyPage::new(GuildSettings::default()));
    open(&mut runtime, ULTRAWIDE, SettingsSection::Safety, page());
    let top = |runtime: &Runtime<Window>, key: &str| rect(runtime, key)[0];
    let across = [
        "server-settings/verification/0",
        "server-settings/content-filter/0",
        "server-settings/show-members",
        "server-settings/alerts",
    ]
    .map(|key| top(&runtime, key));
    assert!(
        across.is_sorted_by(|a, b| a < b),
        "a column each: {across:?}"
    );
    assert!(says(
        &runtime,
        "Only the server owner can change this setting."
    ));
    assert!(says(
        &runtime,
        "Select a channel to turn on Activity Alerts."
    ));

    press(&mut runtime, "server-settings/show-members");
    settle(&mut runtime);
    let settings = runtime.state.client.state().server_settings.as_ref();
    assert!(settings.is_some_and(|settings| settings.saving));

    open(&mut runtime, LAPTOP, SettingsSection::Safety, page());
    assert_eq!(
        top(&runtime, "server-settings/verification/0"),
        top(&runtime, "server-settings/verification/1")
    );
}

/// Has the open settings' server be one of Discord's where this account may
/// View Audit Log.
fn see_the_log(runtime: &mut Runtime<Window>) {
    use icebreak_model::{chat::Permission, network::Network};
    let state = &mut runtime.state.client.app.state;
    let server = Arc::make_mut(&mut state.servers[0]);
    server.id = "discord:10".into();
    server.allowed = Permission::ViewAuditLog.into();
    server.capabilities = Network::Discord.info().servers;
    let settings = state.server_settings.as_mut();
    settings.expect("the settings are open").server = server.id.clone();
}

#[test]
fn a_ban_is_looked_up_once_it_has_been_shown_a_moment_and_says_who_made_it() {
    let mut runtime = preview();
    let page = SettingsPage::Bans(Box::new(banned(40)));
    open(&mut runtime, ULTRAWIDE, SettingsSection::Bans, page);
    let id = |n: u64| (1_500_000_000_000_000_000 + n).to_string();
    let wait = |runtime: &mut Runtime<Window>| {
        for _ in 0..30 {
            runtime.frame(1.0 / 60.0);
        }
    };
    assert!(
        bans(&runtime).records.is_empty()
            && runtime.state.server_settings_ui.ban_settling.is_none(),
        "not without View Audit Log"
    );
    see_the_log(&mut runtime);
    // Chosen one after the other, only the last is asked about.
    for n in [3, 4, 5] {
        let chosen = BanInput::Choose(id(n));
        let action = Action::Settings(SettingsAction::Bans(chosen));
        runtime.state.client.dispatch(action);
        runtime.invalidate();
        settle(&mut runtime);
    }
    wait(&mut runtime);
    let asked: Vec<bool> = [3, 4, 5]
        .map(|n| bans(&runtime).records.contains_key(&id(n)))
        .into();
    assert_eq!(asked, [false, false, true]);
    assert!(!says(&runtime, "Banned by"));

    let Some(settings) = runtime.state.client.app.state.server_settings.as_mut() else {
        panic!("the settings are open");
    };
    let Some(SettingsPage::Bans(page)) = settings.page.as_mut() else {
        panic!("Bans is open");
    };
    let record = BanRecord {
        by: Some("bob".into()),
        at: 1_790_000_000,
    };
    page.records.insert(id(5), Some(record));
    runtime.invalidate();
    settle(&mut runtime);
    assert!(says(&runtime, "Banned by") && says(&runtime, "bob"));
    assert!(says(&runtime, "Banned on"));
}
