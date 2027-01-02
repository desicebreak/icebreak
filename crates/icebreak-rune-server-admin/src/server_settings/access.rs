//! Access: how people join the server and its age restriction, the rules
//! members agree to, and examples of them to start from, side by side.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    AccessInput, AccessPage, Action, JoinLock, RULES_LIMIT, ServerSettings, SettingsAction,
};
use icebreak_model::chat::Permission;
use icebreak_protocol::chat::{DiscoveryNeed, JoinWay};
use icebreak_rune_kit::{
    form::{self, Choice},
    icons,
    look::type_,
    ui::server_settings::Typed,
    widgets::Kind,
    window::Window,
};
use icebreak_text::i18n::{fill, later, tr};
use rune::{El, TextEdit, col, row, text, text_input};

use super::columns;

fn send(input: AccessInput) -> Action {
    Action::Settings(SettingsAction::Access(input))
}

/// Discord's example rules: each one's name, and the rule.
const EXAMPLES: [(&str, &str); 4] = [
    (
        later("Be civil and respectful"),
        later(
            "Treat everyone with respect. Absolutely no harassment, witch hunting, sexism, racism, or hate speech will be tolerated.",
        ),
    ),
    (
        later("No spam or self-promotion"),
        later(
            "No spam or self-promotion (server invites, advertisements, etc) without permission from a staff member. This includes DMing fellow members.",
        ),
    ),
    (
        later("No age-restricted or obscene content"),
        later(
            "No age-restricted or obscene content. This includes text, images, or links featuring nudity, sex, hard violence, or other graphically disturbing content.",
        ),
    ),
    (
        later("Help keep things safe"),
        later(
            "If you see something against the rules or something that makes you feel unsafe, let staff know. We want this server to be a welcoming space!",
        ),
    ),
];

const WAYS: [(JoinWay, &str, &str); 3] = [
    (
        JoinWay::Invite,
        later("Invite Only"),
        later("People can join your server directly with an invite"),
    ),
    (
        JoinWay::Apply,
        later("Apply to Join"),
        later("People must submit an application and be approved to join"),
    ),
    (
        JoinWay::Discoverable,
        later("Discoverable"),
        later("Anyone can join your server directly through Server Discovery"),
    ),
];

fn need(need: DiscoveryNeed) -> String {
    match need {
        DiscoveryNeed::Members(least) => fill(tr("At least {} members"), &[&least]),
        DiscoveryNeed::Age(days) => fill(tr("A server at least {} days old"), &[&days]),
        DiscoveryNeed::Mfa => tr("Two-factor authentication required of moderators").to_owned(),
        DiscoveryNeed::RulesChannel => tr("A rules channel").to_owned(),
        DiscoveryNeed::SafeEnvironment => tr("No flag from Discord's Trust & Safety").to_owned(),
        DiscoveryNeed::Words => {
            tr("No disallowed words in the server's name, description and channels").to_owned()
        }
        DiscoveryNeed::Activity => {
            tr("Enough activity, which Discord measures each week").to_owned()
        }
    }
}

pub fn access(w: &Window, core: &ServerSettings, page: &AccessPage) -> El {
    columns::across(
        w,
        vec![
            joining(w, core, page),
            rules(w, core, page),
            examples(w, core, page),
        ],
    )
}

fn joining(w: &Window, core: &ServerSettings, page: &AccessPage) -> El {
    let look = &w.look;
    let administrator = w.client.app.may(&core.server, Permission::Administrator);
    let choices = WAYS
        .iter()
        .map(|(way, title, meaning)| {
            let lock = page.lock(*way, administrator);
            Choice {
                title: tr(title).to_owned(),
                meaning: Some(
                    match lock {
                        None => tr(meaning),
                        Some(JoinLock::NeedsCommunity) => {
                            tr("Only a Community server can be in Server Discovery.")
                        }
                        Some(JoinLock::NeedsAdministrator) => {
                            tr("Changing this takes the Administrator permission.")
                        }
                        Some(JoinLock::NotReady) => {
                            tr("This server doesn't have all Server Discovery asks for yet.")
                        }
                    }
                    .to_owned(),
                ),
                colour: None,
                action: (!core.saving && lock.is_none())
                    .then(|| form::act(AccessInput::Join(*way), send)),
            }
        })
        .collect();
    let mut ways = form::group([
        form::heading(look, tr("How can people join your server?")),
        form::note(
            look,
            tr("Keep your server private or open it up for more people to join."),
        ),
        form::options(
            look,
            "server-settings/join",
            choices,
            WAYS.iter().position(|(way, _, _)| *way == page.join),
        ),
    ]);
    let unmet = page.original.unmet.as_deref().unwrap_or_default();
    if !unmet.is_empty() {
        ways = ways.child(form::note(look, tr("Server Discovery still asks for:")));
        for missing in unmet {
            ways = ways.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(icons::draw(&icons::X, 14.0, look.muted))
                    .child(
                        text(need(*missing))
                            .font(type_::SMALL)
                            .color(look.secondary)
                            .grow(1.0)
                            .wrap(),
                    ),
            );
        }
    }
    let restricted = page.age_restricted;
    col().w_full().gap(20.0).child(ways).child(form::switch(
        look,
        "server-settings/age-restricted",
        tr("Age-Restricted Server"),
        Some(tr(
            "Users will need to confirm that they are over the legal age to view the content in this server.",
        )),
        restricted,
        (!core.saving).then(|| form::act(AccessInput::AgeRestricted(!restricted), send)),
    ))
}

fn rules(w: &Window, core: &ServerSettings, page: &AccessPage) -> El {
    let look = &w.look;
    let on = page.rules_on;
    let mut part = col().w_full().gap(10.0).child(form::switch(
        look,
        "server-settings/rules-on",
        tr("Server Rules"),
        Some(tr(
            "Members must agree to rules before they can chat or interact in the server.",
        )),
        on,
        (!core.saving).then(|| form::act(AccessInput::Rules(!on), send)),
    ));
    if page.original.rules_on && !on && page.original.join == JoinWay::Apply {
        part = part.child(form::note(
            look,
            tr("Turning the rules off approves everyone waiting to join."),
        ));
    }
    let fields = &w.server_settings_ui.managing.rules;
    for (at, field) in fields.iter().enumerate().take(page.rules.len()) {
        part = part.child(rule(w, at, field, page.rules.len()));
    }
    if page.rules.len() < RULES_LIMIT {
        part = part.child(
            row()
                .key("server-settings/rule-add")
                .role("button")
                .label(tr("Add a rule"))
                .focusable(true)
                .w_full()
                .h(w.tap(40.0))
                .gap(8.0)
                .center()
                .radius(8.0)
                .border(1.0, look.line)
                .hover(look.hover)
                .on_press(|w: &mut Window| w.dispatch(send(AccessInput::AddRule(String::new()))))
                .child(icons::draw(&icons::ADD, 16.0, look.secondary))
                .child(text(tr("Add a rule")).font(type_::ROW).color(look.text)),
        );
    }
    part
}

/// A rule: its number, its text, and Move Up, Move Down and Remove.
fn rule(w: &Window, at: usize, field: &Typed, count: usize) -> El {
    let look = &w.look;
    let act = |name: &str, icon, label: &str, input: Option<AccessInput>| {
        icons::ghost_button(
            look,
            format!("server-settings/rule/{at}/{name}"),
            icon,
            label,
            (30.0, 16.0),
            look.secondary,
            input.map(|input| move |w: &mut Window| w.dispatch(send(input.clone()))),
        )
    };
    row()
        .key(format!("server-settings/rule/{at}"))
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text(format!("{}.", at + 1))
                .font(type_::NAME)
                .color(look.muted)
                .w(24.0),
        )
        .child(
            text_input(&field.edit, type_::BODY)
                .key(format!("server-settings/rule/{at}/text"))
                .label(fill(tr("Rule {}"), &[&(at + 1)]))
                .placeholder(tr("Enter a rule"), look.faint)
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
                .min_h(40.0)
                .px(12.0)
                .py(10.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(move |w: &mut Window| rule_edit(w, at)),
        )
        .child(act(
            "up",
            &icons::ARROW_UP,
            tr("Move Up"),
            (at > 0).then_some(AccessInput::MoveRule(at, true)),
        ))
        .child(act(
            "down",
            &icons::ARROW_DOWN,
            tr("Move Down"),
            (at + 1 < count).then_some(AccessInput::MoveRule(at, false)),
        ))
        .child(act(
            "remove",
            &icons::TRASH,
            tr("Remove rule"),
            Some(AccessInput::RemoveRule(at)),
        ))
}

/// A rule's field; one just removed gets its key a last time.
fn rule_edit(w: &mut Window, at: usize) -> &mut TextEdit {
    let rules = &mut w.server_settings_ui.managing.rules;
    if rules.len() <= at {
        rules.resize_with(at + 1, Typed::default);
    }
    &mut rules[at].edit
}

fn examples(w: &Window, core: &ServerSettings, page: &AccessPage) -> El {
    let look = &w.look;
    let mut part = form::group([
        form::heading(look, tr("Example rules")),
        form::note(look, tr("Add one as it is, or change it once it's added.")),
    ]);
    for (at, (name, rule)) in EXAMPLES.iter().enumerate() {
        let rule = tr(rule);
        let used = page.rules.iter().any(|known| known == rule);
        let mut card = row()
            .w_full()
            .padding(12.0)
            .gap(12.0)
            .items_center()
            .radius(8.0)
            .fill(look.raised)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(
                        text(tr(name))
                            .font(type_::NAME)
                            .color(look.text)
                            .w_full()
                            .wrap(),
                    )
                    .child(
                        text(rule.to_owned())
                            .font(type_::SMALL)
                            .color(look.secondary)
                            .w_full()
                            .wrap(),
                    ),
            );
        card = card.child(if used {
            icons::draw(&icons::CHECK, 18.0, look.muted).help(tr("Added"))
        } else {
            form::gated(
                !core.saving,
                look,
                format!("server-settings/rule-example/{at}"),
                tr("Add"),
                Kind::Plain,
                move |w| w.dispatch(send(AccessInput::AddRule(rule.to_owned()))),
            )
        });
        part = part.child(card);
    }
    part
}
