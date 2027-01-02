//! Headless tests for Server Settings' Access, AutoMod and Community pages,
//! and the App Directory's row.

use icebreak_app_state::{AccessPage, AutoModPage, CommunityPage, ServerSettings, SettingsPage};
use icebreak_protocol::chat::{
    AutoModRule, AutoModTrigger, ServerAccess, ServerCommunity, SettingsSection,
};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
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

fn type_text(runtime: &mut Runtime<Window>, text: &str) {
    for ch in text.chars() {
        runtime.key(KeyEvent {
            key: Key::Text(ch.to_string()),
            mods: Mods::default(),
        });
    }
    settle(runtime);
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(runtime);
}

fn shown(runtime: &Runtime<Window>) -> &SettingsPage {
    let settings = runtime.state.client.state().server_settings.as_ref();
    settings
        .and_then(|open| open.page.as_ref())
        .expect("a page")
}

fn rules() -> AutoModPage {
    AutoModPage::new(vec![
        AutoModRule {
            id: "5".into(),
            name: "No spoilers".into(),
            words: vec!["finale*".into()],
            block: true,
            ..AutoModRule::default()
        },
        AutoModRule {
            id: "6".into(),
            name: "Names".into(),
            trigger: AutoModTrigger::Profile,
            ..AutoModRule::default()
        },
    ])
}

#[test]
fn automod_opens_a_rule_beside_the_list_and_in_its_place_when_narrow() {
    for (width, beside) in [(3440.0, true), (1100.0, false)] {
        let mut runtime = preview();
        runtime.set_viewport((width, 1000.0), 1.0);
        open(
            &mut runtime,
            SettingsSection::AutoMod,
            SettingsPage::AutoMod(Box::new(rules())),
        );
        assert!(
            runtime.find("server-settings/automod/rule/6/on").is_some(),
            "a rule without a form still shows its switch"
        );
        assert!(runtime.find("server-settings/automod/form").is_none());
        press(&mut runtime, "server-settings/automod/rule/5/open");
        settle(&mut runtime);
        assert!(runtime.find("server-settings/automod/form").is_some());
        assert_eq!(
            runtime
                .find("server-settings/automod/rule/5/open")
                .is_some(),
            beside
        );
        press(&mut runtime, "server-settings/automod/words");
        type_text(&mut runtime, ", ending");
        let SettingsPage::AutoMod(page) = shown(&runtime) else {
            panic!("AutoMod");
        };
        assert!(page.open.as_ref().unwrap().words.contains("ending"));
        assert!(runtime.find("server-settings/save").is_some());
        press(&mut runtime, "server-settings/reset");
        settle(&mut runtime);
        press(&mut runtime, "server-settings/automod/close");
        settle(&mut runtime);
        assert!(runtime.find("server-settings/automod/form").is_none());
    }
}

#[test]
fn automod_asks_before_deleting_and_escape_keeps_the_rule() {
    let mut runtime = preview();
    open(
        &mut runtime,
        SettingsSection::AutoMod,
        SettingsPage::AutoMod(Box::new(rules())),
    );
    press(&mut runtime, "server-settings/automod/rule/5/delete");
    settle(&mut runtime);
    assert!(runtime.find("server-settings/automod-dialog").is_some());
    escape(&mut runtime);
    assert!(runtime.find("server-settings/automod-dialog").is_none());
    let SettingsPage::AutoMod(page) = shown(&runtime) else {
        panic!("AutoMod");
    };
    assert_eq!(page.rules.len(), 2);
}

#[test]
fn access_writes_reorders_and_removes_rules() {
    let mut runtime = preview();
    runtime.set_viewport((3440.0, 1200.0), 1.0);
    open(
        &mut runtime,
        SettingsSection::Access,
        SettingsPage::Access(Box::new(AccessPage::new(ServerAccess {
            rules_on: true,
            rules: vec!["One".into(), "Two".into()],
            ..ServerAccess::default()
        }))),
    );
    press(&mut runtime, "server-settings/rule-add");
    settle(&mut runtime);
    press(&mut runtime, "server-settings/rule/2/text");
    type_text(&mut runtime, "Three");
    press(&mut runtime, "server-settings/rule/2/up");
    settle(&mut runtime);
    press(&mut runtime, "server-settings/rule/0/remove");
    settle(&mut runtime);
    press(&mut runtime, "server-settings/rule-example/1");
    settle(&mut runtime);
    let SettingsPage::Access(page) = shown(&runtime) else {
        panic!("Access");
    };
    assert_eq!(page.rules[..2], ["Three", "Two"]);
    assert_eq!(page.rules.len(), 3);
    let fields = &runtime.state.server_settings_ui.managing.rules;
    assert_eq!(fields[0].edit.text, "Three");
    assert_eq!(fields.len(), 3);
}

#[test]
fn community_shows_what_enabling_takes_or_its_settings() {
    let mut runtime = preview();
    runtime.set_viewport((3440.0, 1200.0), 1.0);
    let page = |on| {
        SettingsPage::Community(Box::new(CommunityPage::new(ServerCommunity {
            on,
            locale: "en-US".into(),
            ..ServerCommunity::default()
        })))
    };
    open(&mut runtime, SettingsSection::Community, page(false));
    assert!(runtime.find("server-settings/community-enable").is_some());
    press(&mut runtime, "server-settings/community-agree");
    let SettingsPage::Community(shown) = shown(&runtime) else {
        panic!("Community");
    };
    assert!(shown.agreed);
    open(&mut runtime, SettingsSection::Community, page(true));
    assert!(runtime.find("server-settings/community-enable").is_none());
    press(&mut runtime, "server-settings/community-description");
    type_text(&mut runtime, "Hi");
    assert!(runtime.find("server-settings/save").is_some());
}
