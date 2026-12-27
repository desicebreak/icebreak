//! Headless tests for a server's settings and the person dialog: the
//! pages' fields following the core both ways, the bar and its nudge,
//! Escape's order, Members' rows and Bans' dialog.

use icebreak_app_state::{
    AuditKind, AuditLogPage, AuditRow, AuditWords, BansPage, InviteDialog, MembersPage, PersonAsk,
    PersonDialog, PictureEdit, ProfilePage, ServerSettings, SettingsPage,
};
use icebreak_protocol::chat::{Ban, ListedMember, RoleMember, ServerProfile, SettingsSection};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{mobile_nav::phone, press, preview};
use crate::window::Window;

const SERVER: &str = "1400000000000000100";

fn open(runtime: &mut Runtime<Window>, section: SettingsSection, page: SettingsPage) {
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
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
}

fn key(runtime: &mut Runtime<Window>, key: Key) {
    runtime.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(runtime);
}

fn profile() -> SettingsPage {
    let original = ServerProfile {
        name: "Rune Club".into(),
        description: "We draw windows.".into(),
        icon: None,
    };
    SettingsPage::Profile(ProfilePage {
        name: original.name.clone(),
        description: original.description.clone(),
        icon: PictureEdit::Keep,
        original,
    })
}

fn person(id: &str, name: &str) -> RoleMember {
    RoleMember {
        id: id.into(),
        name: name.into(),
        username: Some(name.to_lowercase()),
        avatar: String::new(),
    }
}

fn settings(runtime: &Runtime<Window>) -> &ServerSettings {
    runtime
        .state
        .client
        .state()
        .server_settings
        .as_ref()
        .expect("the settings are open")
}

fn profile_name(runtime: &Runtime<Window>) -> String {
    match &settings(runtime).page {
        Some(SettingsPage::Profile(page)) => page.name.clone(),
        _ => panic!("Server Profile is open"),
    }
}

#[test]
fn typing_a_name_shows_the_bar_and_reset_puts_the_field_back() {
    let mut runtime = preview();
    open(&mut runtime, SettingsSection::Profile, profile());
    assert!(runtime.find("server-settings").is_some());
    assert!(runtime.find("server-settings/bar").is_none());
    assert_eq!(runtime.state.server_settings_ui.name.edit.text, "Rune Club");

    press(&mut runtime, "server-settings/name");
    key(&mut runtime, Key::Text("!".into()));
    assert_eq!(profile_name(&runtime), "Rune Club!");
    assert!(
        runtime.find("server-settings/bar").is_some(),
        "the bar shows"
    );

    press(&mut runtime, "server-settings/reset");
    settle(&mut runtime);
    assert_eq!(profile_name(&runtime), "Rune Club");
    assert_eq!(
        runtime.state.server_settings_ui.name.edit.text, "Rune Club",
        "the field follows the core's reset"
    );
    assert!(runtime.find("server-settings/bar").is_none());
}

#[test]
fn escape_nudges_unsaved_changes_and_closes_saved_settings() {
    let mut runtime = preview();
    open(&mut runtime, SettingsSection::Profile, profile());
    press(&mut runtime, "server-settings/name");
    key(&mut runtime, Key::Text("?".into()));

    // The field lets go of the keys first.
    key(&mut runtime, Key::Escape);
    key(&mut runtime, Key::Escape);
    assert_eq!(settings(&runtime).nudge, 1, "leaving with changes nudges");

    press(&mut runtime, "server-settings/reset");
    assert!(!settings(&runtime).changed());
    // Reset's button went with the bar: the keys come back to the window
    // first.
    key(&mut runtime, Key::Escape);
    key(&mut runtime, Key::Escape);
    assert!(runtime.state.client.state().server_settings.is_none());
    assert!(runtime.find("server-settings").is_none());
    assert!(
        runtime.state.server_settings_ui.name.edit.text.is_empty(),
        "the fields go with the settings"
    );
}

#[test]
fn members_list_their_page_and_more_options_toggles_the_row() {
    let mut runtime = preview();
    let listed = |id: &str, name: &str| ListedMember {
        person: person(id, name),
        roles: Vec::new(),
        joined: 1_700_000_000_000,
        timed_out_until: 0,
        unusual_dms: false,
        spammer: true,
        quarantined: false,
        joined_by: Default::default(),
        bot: false,
    };
    let page = MembersPage::new(vec![listed("11", "Ada"), listed("12", "Brian")], Some(2));
    open(
        &mut runtime,
        SettingsSection::Members,
        SettingsPage::Members(Box::new(page)),
    );
    assert!(runtime.find("server-settings/member/11").is_some());
    assert!(runtime.find("server-settings/member/12").is_some());

    press(&mut runtime, "server-settings/member/12/more");
    assert_eq!(runtime.state.server_settings_ui.menu.as_deref(), Some("12"));
    press(&mut runtime, "server-settings/member/12/more");
    assert!(runtime.state.server_settings_ui.menu.is_none());
}

#[test]
fn a_ban_dialog_chooses_and_escape_closes_it_first() {
    let mut runtime = preview();
    runtime.state.client.app.state.person_dialog = Some(PersonDialog {
        user: "12".into(),
        name: "Brian".into(),
        ask: PersonAsk::Ban,
        location: "ContextMenu",
        text: Some(String::new()),
        saving: false,
        error: None,
        server: Some(SERVER.into()),
        choice: 0,
    });
    open(&mut runtime, SettingsSection::Profile, profile());
    assert!(runtime.find("person-dialog").is_some());
    assert!(
        runtime.find("person-dialog/option/6").is_some(),
        "seven choices"
    );

    press(&mut runtime, "person-dialog/option/2");
    let dialog = runtime.state.client.state().person_dialog.as_ref();
    assert_eq!(dialog.map(|dialog| dialog.choice), Some(2));

    press(&mut runtime, "person-dialog/field");
    key(&mut runtime, Key::Text("s".into()));
    assert_eq!(runtime.state.person_text.edit.text, "s");

    key(&mut runtime, Key::Escape);
    assert!(runtime.state.client.state().person_dialog.is_none());
    assert!(
        runtime.state.client.state().server_settings.is_some(),
        "the settings under it stay"
    );
}

#[test]
fn a_ban_opens_its_dialog_and_done_closes_it() {
    let mut runtime = preview();
    let mut page = BansPage::default();
    page.bans.push(Ban {
        user: person("21", "Mallory"),
        reason: Some("Spam".into()),
    });
    open(
        &mut runtime,
        SettingsSection::Bans,
        SettingsPage::Bans(Box::new(page)),
    );
    press(&mut runtime, "server-settings/ban/21");
    assert!(runtime.find("server-settings/ban-dialog").is_some());

    press(&mut runtime, "server-settings/ban-dialog/done");
    assert!(runtime.find("server-settings/ban-dialog").is_none());
    assert!(runtime.find("server-settings").is_some());
}

#[test]
fn the_invite_window_stands_over_the_settings_it_opens_from() {
    let mut runtime = preview();
    open(&mut runtime, SettingsSection::Profile, profile());
    runtime.state.client.app.state.invite = Some(InviteDialog {
        server: "Rune Club".into(),
        room: "c1".into(),
        channel: "general".into(),
        voice: false,
        max_age: 604_800,
        max_uses: 0,
        link: Some("https://discord.gg/rune".into()),
        making: false,
        invited: Vec::new(),
        error: None,
    });
    runtime.invalidate();
    settle(&mut runtime);
    // A press reaches it only where nothing covers it.
    press(&mut runtime, "invite/close");
    assert!(runtime.state.client.state().invite.is_none());
    assert!(runtime.state.client.state().server_settings.is_some());
}

/// Where the element `key`, or the one saying it, is drawn.
fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    let elements = runtime.elements();
    let found = elements
        .iter()
        .find(|e| e.key.as_deref() == Some(key) || e.text.as_deref() == Some(key));
    found.unwrap_or_else(|| panic!("no element {key}")).rect
}

#[test]
fn on_a_phone_an_audit_rows_words_wrap_inside_its_card_and_the_filters_fit() {
    let mut runtime = phone();
    let said = "somebody_with_a_name created a voice channel A room with a rather long name";
    let page = AuditLogPage {
        rows: vec![AuditRow {
            id: 1,
            actor: None,
            title: AuditWords(said.into()),
            start: 1_700_000_000,
            end: 1_700_000_000,
            kind: AuditKind::Create,
            lines: Vec::new(),
        }],
        ..Default::default()
    };
    runtime.state.mobile.detail = true;
    open(
        &mut runtime,
        SettingsSection::AuditLog,
        SettingsPage::AuditLog(Box::new(page)),
    );
    let ([_, top, _, high], [_, y, _, h]) = (
        rect(&runtime, "server-settings/audit/0"),
        rect(&runtime, said),
    );
    assert!(h > 30.0, "two lines or more: {h}");
    assert!(
        (y - top - 12.0).abs() < 1.0,
        "from the card's top: {y} {top}"
    );
    assert!(y + h < top + high - 12.0, "the time is under it");
    let [x, _, w, _] = rect(&runtime, "Filter by Action");
    assert!(x + w < 390.0, "the second filter ends at {}", x + w);
}

#[test]
fn a_phones_members_have_no_column_headings() {
    let listed = ListedMember {
        person: person("11", "Ada"),
        roles: Vec::new(),
        joined: 1_700_000_000_000,
        timed_out_until: 0,
        unusual_dms: false,
        spammer: false,
        quarantined: false,
        joined_by: Default::default(),
        bot: false,
    };
    let shown = |mut runtime: Runtime<Window>| {
        let page = MembersPage::new(vec![listed.clone()], Some(1));
        runtime.state.mobile.detail = true;
        let page = SettingsPage::Members(Box::new(page));
        open(&mut runtime, SettingsSection::Members, page);
        assert!(runtime.find("server-settings/member/11").is_some());
        let elements = runtime.elements();
        elements
            .iter()
            .any(|e| e.text.as_deref() == Some("JOINED DISCORD"))
    };
    assert!(shown(preview()));
    assert!(!shown(phone()));
}
