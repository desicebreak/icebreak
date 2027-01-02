//! The fields of Access, AutoMod and Community: what's typed goes to the
//! core, and the core's texts to the fields; and what closes their
//! dialogs.

use icebreak_app_state::{
    AccessInput, Action, AutoModInput, CommunityInput, RuleText, SettingsAction, SettingsPage,
};
use icebreak_rune_kit::ui::server_settings::{ManagingUi, Typed};

/// Follows an open page's fields.
pub fn follow(ui: &mut ManagingUi, page: &SettingsPage, actions: &mut Vec<Action>) {
    let mut send = |action| actions.push(Action::Settings(action));
    match page {
        SettingsPage::Access(page) => {
            ui.rules.resize_with(page.rules.len(), Typed::default);
            for (at, (field, rule)) in ui.rules.iter_mut().zip(&page.rules).enumerate() {
                if let Some(text) = field.follow(rule) {
                    send(SettingsAction::Access(AccessInput::WriteRule(at, text)));
                }
            }
        }
        SettingsPage::AutoMod(page) => {
            let Some(draft) = &page.open else {
                if !ui.rule_name.told.is_empty() {
                    *ui = ManagingUi::default();
                }
                return;
            };
            for (field, told, which) in [
                (&mut ui.rule_name, &draft.rule.name, RuleText::Name),
                (&mut ui.words, &draft.words, RuleText::Words),
                (&mut ui.patterns, &draft.patterns, RuleText::Patterns),
                (&mut ui.allowed, &draft.allowed, RuleText::Allowed),
                (&mut ui.mentions, &draft.mentions, RuleText::Mentions),
                (
                    &mut ui.block_message,
                    &draft.rule.block_message,
                    RuleText::BlockMessage,
                ),
            ] {
                if let Some(text) = field.follow(told) {
                    send(SettingsAction::AutoMod(AutoModInput::Write(which, text)));
                }
            }
        }
        SettingsPage::Community(page) => {
            if let Some(text) = ui.description.follow(&page.description) {
                send(SettingsAction::Community(CommunityInput::Description(text)));
            }
        }
        _ => {}
    }
}

/// What closes the question open over one of them.
pub fn cancel(page: &SettingsPage) -> Option<Action> {
    Some(Action::Settings(match page {
        SettingsPage::AutoMod(page) if page.confirm.is_some() => {
            SettingsAction::AutoMod(AutoModInput::Cancel)
        }
        SettingsPage::Community(page) if page.confirm => {
            SettingsAction::Community(CommunityInput::Cancel)
        }
        _ => return None,
    }))
}
