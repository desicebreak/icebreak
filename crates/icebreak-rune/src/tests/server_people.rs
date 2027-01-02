//! Headless tests for Server Settings' Members, Roles, Invites and
//! Integrations: the list that fetches ahead, what a wide window lays side by
//! side, and the questions over each page.

use icebreak_app_state::{
    IntegrationsPage, InvitesPage, MembersPage, RolesPage, ServerSettings, SettingsPage,
};
use icebreak_protocol::chat::{
    GuildSettings, ListedMember, MEMBERS_CHUNK, RoleDetail, RoleMember, ServerIntegration,
    ServerInvite, ServerRoles, ServerWebhook, SettingsSection,
};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

const SERVER: &str = "1400000000000000100";
/// The owner's monitor, and a laptop's window.
const WIDE: (f32, f32) = (3440.0, 1440.0);
const LAPTOP: (f32, f32) = (1280.0, 800.0);

fn open(runtime: &mut Runtime<Window>, section: SettingsSection, page: SettingsPage) {
    open_in(SERVER, runtime, section, page);
}

fn open_in(
    server: &str,
    runtime: &mut Runtime<Window>,
    section: SettingsSection,
    page: SettingsPage,
) {
    runtime.state.client.app.state.server_settings = Some(ServerSettings {
        server: server.into(),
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
    for _ in 0..8 {
        runtime.frame(1.0 / 60.0);
    }
}

fn sized(size: (f32, f32)) -> Runtime<Window> {
    let mut runtime = preview();
    runtime.set_viewport(size, 1.0);
    settle(&mut runtime);
    runtime
}

fn person(id: usize) -> RoleMember {
    RoleMember {
        id: id.to_string(),
        name: format!("Person {id}"),
        username: Some(format!("person_{id}")),
        avatar: String::new(),
    }
}

fn listed(id: usize) -> ListedMember {
    ListedMember {
        person: person(id),
        roles: Vec::new(),
        joined: 1_700_000_000_000 - id as u64,
        timed_out_until: 0,
        unusual_dms: false,
        spammer: id == 1,
        quarantined: false,
        joined_by: Default::default(),
        bot: false,
    }
}

fn members(runtime: &Runtime<Window>) -> &MembersPage {
    match &runtime
        .state
        .client
        .state()
        .server_settings
        .as_ref()
        .unwrap()
        .page
    {
        Some(SettingsPage::Members(page)) => page,
        _ => panic!("Members is open"),
    }
}

fn roles_page(runtime: &Runtime<Window>) -> &RolesPage {
    match &runtime
        .state
        .client
        .state()
        .server_settings
        .as_ref()
        .unwrap()
        .page
    {
        Some(SettingsPage::Roles(page)) => page,
        _ => panic!("Roles is open"),
    }
}

fn integrations(runtime: &Runtime<Window>) -> &IntegrationsPage {
    match &runtime
        .state
        .client
        .state()
        .server_settings
        .as_ref()
        .unwrap()
        .page
    {
        Some(SettingsPage::Integrations(page)) => page,
        _ => panic!("Integrations is open"),
    }
}

/// Where `key` is drawn.
fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element {key}"))
        .rect
}

fn says(runtime: &Runtime<Window>, words: &str) -> bool {
    runtime
        .elements()
        .iter()
        .any(|e| e.text.as_deref() == Some(words))
}

fn open_members(runtime: &mut Runtime<Window>, count: usize, total: u64) {
    let page = MembersPage::new((1..=count).map(listed).collect(), Some(total));
    open(
        runtime,
        SettingsSection::Members,
        SettingsPage::Members(Box::new(page)),
    );
}

#[test]
fn members_build_only_the_rows_in_view_and_fetch_before_the_end() {
    let mut runtime = sized(LAPTOP);
    open_members(&mut runtime, MEMBERS_CHUNK, 600);
    assert!(runtime.find("server-settings/member/1").is_some());
    assert!(runtime.find("server-settings/member/200").is_none());
    assert!(!members(&runtime).fetching(), "the end is far off");
    let built = runtime
        .elements()
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(|key| key.ends_with("/tick")))
        .count();
    assert!(built < 60, "{built} rows are built");

    let [x, y, w, h] = rect(&runtime, "server-settings/body");
    runtime.wheel(x + w / 2.0, y + h / 2.0, -6_000.0);
    for _ in 0..90 {
        runtime.frame(1.0 / 60.0);
    }
    let page = members(&runtime);
    assert!(page.view.start > 50, "{:?}", page.view);
    let query = page.asking.clone().expect("the next chunk is asked for");
    assert!(query.after.is_some());

    // The next members take the places kept for them: what's in view stays.
    let row = format!("server-settings/member/{}", page.view.start + 5);
    let before = rect(&runtime, &row);
    let next = (MEMBERS_CHUNK + 1..=2 * MEMBERS_CHUNK)
        .map(listed)
        .collect();
    match &mut runtime
        .state
        .client
        .app
        .state
        .server_settings
        .as_mut()
        .unwrap()
        .page
    {
        Some(SettingsPage::Members(page)) => page.take(&query, next, Some(600)),
        _ => unreachable!(),
    }
    runtime.invalidate();
    settle(&mut runtime);
    assert_eq!(rect(&runtime, &row), before);
    // The search and the headings stay over the rows.
    let [_, top, ..] = rect(&runtime, "server-settings/members-search");
    assert!(
        (top - y).abs() < 14.0,
        "the search is at {top}, the page {y}"
    );

    // A filter's search starts at the top again.
    press(&mut runtime, "server-settings/members-filter/joined");
    settle(&mut runtime);
    press(&mut runtime, "server-settings/members-filter/joined/7");
    settle(&mut runtime);
    let core = runtime.state.client.app.state.server_settings.as_mut();
    match &mut core.unwrap().page {
        Some(SettingsPage::Members(page)) => {
            let query = page.asking.clone().unwrap();
            page.take(&query, vec![listed(1), listed(2)], Some(2));
        }
        _ => unreachable!(),
    }
    runtime.invalidate();
    settle(&mut runtime);
    let [_, at, ..] = rect(&runtime, "server-settings/member/1");
    assert!(at > y && at < y + h, "the first is at {at}");
}

#[test]
fn a_members_menu_names_them_and_escape_closes_it_before_the_page() {
    let mut runtime = sized(LAPTOP);
    open_members(&mut runtime, 3, 3);
    press(&mut runtime, "server-settings/member/2/more");
    settle(&mut runtime);
    let state = &runtime.state;
    assert!(state.areas.menus.menu.is_some());
    // The open channel doesn't know them; the list does.
    let named = state.client.state().person("2").map(|person| person.name);
    assert_eq!(named.as_deref(), Some("Person 2"));

    runtime.key(KeyEvent::from(Key::Escape));
    settle(&mut runtime);
    assert!(runtime.state.areas.menus.menu.is_none());
    assert!(runtime.state.client.state().server_settings.is_some());
    runtime.key(KeyEvent::from(Key::Escape));
    settle(&mut runtime);
    assert!(runtime.state.client.state().server_settings.is_none());
}

#[test]
fn members_say_when_they_end_and_when_discord_sent_none() {
    let mut runtime = sized(LAPTOP);
    open_members(&mut runtime, 3, 3);
    assert!(runtime.find("server-settings/members-end").is_some());

    let mut page = MembersPage::new(Vec::new(), None);
    let query = page.again();
    page.asking = None;
    page.failed = Some((query, "Discord didn't send the members".into()));
    open(
        &mut runtime,
        SettingsSection::Members,
        SettingsPage::Members(Box::new(page)),
    );
    assert!(runtime.find("server-settings/members-failed").is_some());
    press(&mut runtime, "server-settings/members-retry");
    settle(&mut runtime);
    assert!(members(&runtime).fetching() && members(&runtime).failed.is_none());
}

#[test]
fn ticks_take_the_toolbars_place_and_a_filter_searches() {
    let mut runtime = sized(LAPTOP);
    open_members(&mut runtime, 3, 3);
    press(&mut runtime, "server-settings/member/2/tick");
    settle(&mut runtime);
    assert!(members(&runtime).selected.contains("2"));
    assert!(runtime.find("server-settings/members-ticked").is_some());
    press(&mut runtime, "server-settings/members-tick-all");
    settle(&mut runtime);
    assert!(members(&runtime).all_selected());
    press(&mut runtime, "server-settings/members-ticked/clear");
    settle(&mut runtime);
    assert!(runtime.find("server-settings/members-search").is_some());

    press(&mut runtime, "server-settings/members-filter/joined");
    settle(&mut runtime);
    press(&mut runtime, "server-settings/members-filter/joined/7");
    settle(&mut runtime);
    assert_eq!(members(&runtime).filter.joined_days, Some(7));
    assert!(members(&runtime).fetching());
    // Escape closes the filter before the settings.
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(&mut runtime);
    if runtime.state.server_settings_ui.filter.is_some() {
        // The button let go of the keys first.
        runtime.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut runtime);
    }
    assert!(runtime.state.server_settings_ui.filter.is_none());
    assert!(runtime.state.client.state().server_settings.is_some());
}

#[test]
fn typing_in_members_searches_once_it_settles() {
    let mut runtime = sized(LAPTOP);
    open_members(&mut runtime, 3, 3);
    press(&mut runtime, "server-settings/members-search");
    for letter in ["a", "d", "a"] {
        runtime.key(KeyEvent {
            key: Key::Text(letter.into()),
            mods: Mods::default(),
        });
        settle(&mut runtime);
    }
    assert_eq!(members(&runtime).text, "", "still typing");
    for _ in 0..40 {
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(members(&runtime).text, "ada");
}

#[test]
fn a_wide_window_gives_members_more_columns_in_place_of_gaps() {
    let mut runtime = sized(WIDE);
    open_members(&mut runtime, 3, 3);
    assert!(says(&runtime, "User ID"));
    assert!(says(&runtime, "Suspected spam"), "signals are in words");
    let [first, second] =
        ["1", "2"].map(|id| rect(&runtime, &format!("server-settings/member/{id}")));
    assert!((first[1] - second[1]).abs() < 1.0, "two to a line");
    assert!(first[0] + first[2] < second[0]);
    assert!(second[0] + second[2] <= WIDE.0 - 40.0);
    runtime.set_viewport(LAPTOP, 1.0);
    settle(&mut runtime);
    assert!(!says(&runtime, "User ID"));
    let [x, _, w, _] = rect(&runtime, "server-settings/member/1/more");
    assert!(x + w < LAPTOP.0 - 40.0, "More ends at {}", x + w);
}

fn role(id: &str, name: &str, position: i64) -> RoleDetail {
    RoleDetail {
        id: id.into(),
        name: name.into(),
        position,
        members: 3,
        ..Default::default()
    }
}

fn open_roles(runtime: &mut Runtime<Window>) {
    let page = RolesPage::new(ServerRoles {
        roles: vec![
            role("r2", "Admins", 2),
            role("r1", "Moderators", 1),
            role(SERVER, "@everyone", 0),
        ],
        ..Default::default()
    });
    open(
        runtime,
        SettingsSection::Roles,
        SettingsPage::Roles(Box::new(page)),
    );
}

#[test]
fn a_wide_window_has_the_open_role_in_columns_beside_the_list() {
    let mut runtime = sized(WIDE);
    open_roles(&mut runtime);
    let open = roles_page(&runtime).open.as_ref().expect("a role is open");
    assert_eq!(open.id, "r2");
    // The list, then Display, Permissions and Members, none under another.
    let parts = [
        "server-settings/roles/list",
        "server-settings/role-editor/display",
        "server-settings/role-editor/permissions",
        "server-settings/role-editor/members",
    ]
    .map(|key| rect(&runtime, key));
    for pair in parts.windows(2) {
        assert!(pair[0][0] + pair[0][2] <= pair[1][0], "{parts:?}");
        assert!((pair[0][1] - pair[1][1]).abs() < 1.0, "{parts:?}");
    }
    let [x, _, w, _] = parts[3];
    assert!(x + w <= WIDE.0 - 40.0, "{parts:?}");
    assert!(runtime.find("server-settings/role-editor/back").is_none());

    press(&mut runtime, "server-settings/role/r1");
    settle(&mut runtime);
    assert_eq!(roles_page(&runtime).open.as_ref().unwrap().id, "r1");
    press(&mut runtime, &format!("server-settings/role/{SERVER}"));
    settle(&mut runtime);
    assert!(
        runtime
            .find("server-settings/role-editor/members")
            .is_none(),
        "@everyone has only permissions"
    );
}

#[test]
fn a_narrow_window_has_the_open_role_in_the_lists_place() {
    let mut runtime = sized(LAPTOP);
    open_roles(&mut runtime);
    assert!(roles_page(&runtime).open.is_none());
    press(&mut runtime, "server-settings/role/r1");
    settle(&mut runtime);
    assert!(runtime.find("server-settings/roles/search").is_none());
    press(&mut runtime, "server-settings/role-editor/back");
    settle(&mut runtime);
    assert!(runtime.find("server-settings/roles/search").is_some());
}

#[test]
fn invites_copy_and_revoke_from_their_rows_side_by_side_when_wide() {
    let invites = |count: usize| {
        let invites = (0..count)
            .map(|at| ServerInvite {
                code: format!("code{at}"),
                inviter: Some(person(at)),
                channel: "#general".into(),
                ..Default::default()
            })
            .collect();
        SettingsPage::Invites(Box::new(InvitesPage::new(
            invites,
            GuildSettings::default(),
        )))
    };
    let mut runtime = sized(WIDE);
    open(&mut runtime, SettingsSection::Invites, invites(3));
    let [first, second] =
        ["code0", "code1"].map(|code| rect(&runtime, &format!("server-settings/invite/{code}")));
    assert!((first[1] - second[1]).abs() < 1.0 && first[0] + first[2] < second[0]);
    for button in ["copy", "revoke"] {
        let key = format!("server-settings/invite/code0/{button}");
        let [x, _, w, _] = rect(&runtime, &key);
        assert!(
            x + w <= first[0] + first[2] + 0.5,
            "{key} ends at {}",
            x + w
        );
    }
    let mut runtime = sized(LAPTOP);
    open(&mut runtime, SettingsSection::Invites, invites(2));
    let [first, second] =
        ["code0", "code1"].map(|code| rect(&runtime, &format!("server-settings/invite/{code}")));
    assert!(first[1] < second[1]);
}

#[test]
fn integrations_stand_in_columns_and_each_card_does_its_own() {
    let mut runtime = sized(WIDE);
    let hook = |id: &str, kind: u8| ServerWebhook {
        id: id.into(),
        kind,
        channel_id: Some("c1".into()),
        name: format!("Hook {id}"),
        token: (kind == 1).then(|| "tok".into()),
        ..Default::default()
    };
    let page = IntegrationsPage::new(
        Some(vec![hook("1", 1), hook("2", 2)]),
        Some(vec![ServerIntegration {
            id: "3".into(),
            name: "Free Stuff".into(),
            kind: "discord".into(),
            enabled: true,
            bot: Some("9".into()),
            verified: true,
            scopes: vec!["bot".into(), "applications.commands".into()],
            ..Default::default()
        }]),
    );
    open(
        &mut runtime,
        SettingsSection::Integrations,
        SettingsPage::Integrations(Box::new(page)),
    );
    let [hooks, followed, apps] = [
        "server-settings/webhook/1",
        "server-settings/webhook/2",
        "server-settings/integration/3",
    ]
    .map(|key| rect(&runtime, key)[0]);
    assert!(hooks < followed && followed < apps);
    assert!(says(&runtime, "Verified Bot") && says(&runtime, "Commands"));
    // A followed channel has no address to copy.
    assert!(runtime.find("server-settings/webhook/1/copy").is_some());
    assert!(runtime.find("server-settings/webhook/2/copy").is_none());

    press(&mut runtime, "server-settings/webhook/1/edit");
    settle(&mut runtime);
    press(&mut runtime, "server-settings/integrations/webhook-rename");
    runtime.key(KeyEvent {
        key: Key::Text("!".into()),
        mods: Mods::default(),
    });
    settle(&mut runtime);
    let draft = integrations(&runtime).editing.as_ref().unwrap();
    assert_eq!(draft.name, "Hook 1!");

    press(&mut runtime, "server-settings/integration/3/manage");
    settle(&mut runtime);
    press(&mut runtime, "server-settings/integration/3/remove");
    settle(&mut runtime);
    assert!(
        runtime
            .find("server-settings/webhook-delete-dialog")
            .is_some()
    );
    press(&mut runtime, "server-settings/webhook-delete/cancel");
    settle(&mut runtime);
    assert!(!integrations(&runtime).removing);
}

#[test]
fn manage_shows_an_apps_command_rules_and_a_services_own() {
    use icebreak_protocol::chat::{
        AppCommand, CommandOverwrite, CommandRules, CommandScope, LinkedAccount, ServiceRules,
    };
    let mut runtime = sized(LAPTOP);
    // A server this account owns, so it may manage roles.
    super::arrange::add_server(&mut runtime);
    let app = ServerIntegration {
        id: "3".into(),
        name: "Status Bot".into(),
        kind: "discord".into(),
        account: "500".into(),
        scopes: vec!["applications.commands".into()],
        ..Default::default()
    };
    let twitch = ServerIntegration {
        id: "4".into(),
        name: "bob_streams".into(),
        kind: "twitch".into(),
        account: "77".into(),
        rules: Some(ServiceRules {
            kick: false,
            grace_days: 7,
            emoticons: Some(true),
        }),
        ..Default::default()
    };
    let mut page = IntegrationsPage::new(None, Some(vec![app, twitch]));
    page.accounts = vec![LinkedAccount {
        id: "78".into(),
        kind: "twitch".into(),
        name: "alice_live".into(),
        ..Default::default()
    }];
    page.managing = Some("3".into());
    page.commands = Some(Ok(CommandRules {
        commands: vec![AppCommand {
            id: "600".into(),
            name: "/ping".into(),
        }],
        overwrites: [(
            "500".to_owned(),
            vec![CommandOverwrite {
                id: "20".into(),
                scope: CommandScope::Role,
                allow: false,
            }],
        )]
        .into(),
    }));
    open_in(
        "discord:10",
        &mut runtime,
        SettingsSection::Integrations,
        SettingsPage::Integrations(Box::new(page.clone())),
    );
    let connect = "server-settings/connect/twitch/78/connect";
    assert!(runtime.find(connect).is_some());
    // Everyone, all channels and the role with a rule each have a switch.
    assert!(says(&runtime, "All commands") && says(&runtime, "Mods"));
    for id in ["10", "9", "20"] {
        let key = format!("server-settings/command-rule/{id}");
        assert!(runtime.find(&key).is_some(), "{key}");
    }

    page.managing = Some("4".into());
    open_in(
        "discord:10",
        &mut runtime,
        SettingsSection::Integrations,
        SettingsPage::Integrations(Box::new(page)),
    );
    let key = "server-settings/integration/4";
    for part in ["expired/1", "emoticons", "sync"] {
        assert!(runtime.find(&format!("{key}/{part}")).is_some(), "{part}");
    }
}
