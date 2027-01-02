//! AutoMod: the server's rules under the kinds Discord has, and the one
//! open in its form beside them, or in their place where there's no room.

mod form_view;
mod pick;

use icebreak_app_state::{
    Action, AutoModInput, AutoModPage, ServerSettings, SettingsAction, WORD_RULES, times_out,
};
use icebreak_protocol::chat::{AutoModRule, AutoModTrigger, SettingsSection};
use icebreak_rune_kit::{
    form, icons,
    look::{Look, type_},
    widgets::{Kind, button, small_button},
    window::Window,
};
use icebreak_text::i18n::{fill, later, tr};
use rune::{El, Icon, col, el, row, text};

use super::{columns, over};

fn send(input: AutoModInput) -> Action {
    Action::Settings(SettingsAction::AutoMod(input))
}

/// A kind of rule: what it looks for, its name, what it does and its icon.
type Sort = (AutoModTrigger, &'static str, &'static str, &'static Icon);

static KINDS: [Sort; 4] = [
    (
        AutoModTrigger::Mentions,
        later("Block Mention Spam"),
        later("Block messages with an excessive # of role and user mentions"),
        &icons::AT_SIGN,
    ),
    (
        AutoModTrigger::Spam,
        later("Block Suspected Spam Content"),
        later(
            "Monitor messages, Forum posts and threads for potentially spammy content or activity. (Support for English only)",
        ),
        &icons::TRIANGLE_ALERT,
    ),
    (
        AutoModTrigger::Flagged,
        later("Block Commonly Flagged Words"),
        later("Flag messages that contain profanity and more. (Support for English only)"),
        &icons::FLAG,
    ),
    (
        AutoModTrigger::Words,
        later("Block Custom Words"),
        later("Create your own filter to block specific language from your server."),
        &icons::TEXT_SELECT,
    ),
];

pub fn automod(w: &Window, core: &ServerSettings, page: &AutoModPage) -> El {
    let look = &w.look;
    let about = form::note(
        look,
        tr(
            "Give your mods a break while keeping your server safe! Set up filters to moderate content and automate a custom response when they're found and AutoMod will make it happen.",
        ),
    );
    let shown = match &page.open {
        Some(draft) if columns::beside(w) => columns::list_and_open(
            w,
            col().w_full().gap(24.0).children(kinds(w, core, page)),
            |room| form_view::rule(w, core, draft, room),
        ),
        Some(draft) => form_view::rule(w, core, draft, icebreak_rune_kit::sheet::wide_room(w)),
        None => columns::across(w, kinds(w, core, page)),
    };
    col().w_full().gap(24.0).child(about).child(shown)
}

/// Each kind with its rules under it, those of a kind this version has no
/// form for, and the way to the content filter.
fn kinds(w: &Window, core: &ServerSettings, page: &AutoModPage) -> Vec<El> {
    let look = &w.look;
    let mut parts: Vec<El> = KINDS
        .iter()
        .map(|kind| kind_part(w, core, page, kind))
        .collect();
    let others: Vec<&AutoModRule> = page
        .rules
        .iter()
        .filter(|rule| !KINDS.iter().any(|kind| kind.0 == rule.trigger))
        .collect();
    if !others.is_empty() {
        let mut part = col().w_full().gap(10.0).child(about_kind(
            look,
            &icons::USER,
            tr("Other rules"),
            tr("Rules for members' profiles and the like, which are changed in Discord."),
        ));
        for rule in others {
            part = part.child(rule_row(w, core, page, rule, false));
        }
        parts.push(part);
    }
    parts.push(form::group([
        form::heading(look, tr("Sensitive content filters")),
        form::note(
            look,
            tr("Whether members can share sensitive images is set in Safety Setup."),
        ),
        row().w_full().child(small_button(
            look,
            "server-settings/automod/safety",
            tr("Open Safety Setup"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
                    SettingsSection::Safety,
                )));
            },
        )),
    ]));
    parts
}

fn about_kind(look: &Look, icon: &'static Icon, title: &str, words: &str) -> El {
    row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(icons::draw(icon, 20.0, look.secondary))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    text(title.to_owned())
                        .font(type_::NAME)
                        .color(look.text)
                        .w_full()
                        .wrap(),
                )
                .child(
                    text(words.to_owned())
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .w_full()
                        .wrap(),
                ),
        )
}

fn kind_part(w: &Window, core: &ServerSettings, page: &AutoModPage, kind: &'static Sort) -> El {
    let look = &w.look;
    let (trigger, title, words, icon) = *kind;
    let key = trigger.to_discord();
    let mut head = about_kind(look, icon, tr(title), tr(words));
    if page.room_for(trigger) {
        let label = if trigger == AutoModTrigger::Words {
            tr("Create")
        } else {
            tr("Set Up")
        };
        head = head.child(form::gated(
            !core.saving,
            look,
            format!("server-settings/automod/new/{key}"),
            label,
            Kind::Primary,
            move |w| w.dispatch(send(AutoModInput::New(trigger))),
        ));
    }
    let mut part = col()
        .key(format!("server-settings/automod/kind/{key}"))
        .w_full()
        .gap(10.0)
        .padding(14.0)
        .radius(10.0)
        .border(1.0, look.line)
        .child(head);
    let mut any = false;
    for rule in page.rules.iter().filter(|rule| rule.trigger == trigger) {
        any = true;
        part = part.child(rule_row(w, core, page, rule, true));
    }
    if !any {
        part = part.child(form::note(
            look,
            if times_out(trigger) {
                tr("It can block the message, send an alert and time the member out.")
            } else {
                tr("It can block the message and send an alert.")
            },
        ));
    } else if trigger == AutoModTrigger::Words && !page.room_for(trigger) {
        part = part.child(form::note(
            look,
            &fill(tr("A server has up to {} of these rules."), &[&WORD_RULES]),
        ));
    }
    part
}

/// What a rule does, in a few words.
fn responses(rule: &AutoModRule) -> String {
    let mut words = vec![];
    if rule.block {
        words.push(tr("block message"));
    }
    if rule.alert.is_some() {
        words.push(tr("send alert"));
    }
    if rule.timeout.is_some() {
        words.push(tr("time out member"));
    }
    words.join(" · ")
}

/// A rule: its name and what it does, which opens it, its switch and Delete.
fn rule_row(
    w: &Window,
    core: &ServerSettings,
    page: &AutoModPage,
    rule: &AutoModRule,
    opens: bool,
) -> El {
    let look = &w.look;
    let ready = !core.saving && !page.busy;
    let open = page
        .open
        .as_ref()
        .is_some_and(|draft| draft.rule.id == rule.id);
    let key = format!("server-settings/automod/rule/{}", rule.id);
    let (id, enabled) = (rule.id.clone(), rule.enabled);
    let mut name = col()
        .key(format!("{key}/open"))
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            text(rule.name.clone())
                .font(type_::ROW)
                .color(look.text)
                .truncate(),
        )
        .child(
            text(responses(rule))
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    if opens {
        name = name
            .role("button")
            .label(rule.name.as_str())
            .focusable(true)
            .on_press(move |w: &mut Window| w.dispatch(send(AutoModInput::Open(id.clone()))));
    }
    let id = rule.id.clone();
    let tip = if enabled {
        tr("Turn off")
    } else {
        tr("Turn on")
    };
    let mut switch = row()
        .key(format!("{key}/on"))
        .role("switch")
        .label(fill(tr("{} on"), &[&rule.name]))
        .help(tip)
        .focusable(ready)
        .child(form::track(look, enabled));
    if ready {
        switch = switch.on_press(move |w: &mut Window| {
            w.dispatch(send(AutoModInput::Enable(id.clone(), !enabled)));
        });
    }
    let id = rule.id.clone();
    row()
        .key(key.clone())
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .fill(if open { look.active } else { look.raised })
        .child(name)
        .child(switch)
        .child(icons::ghost_button(
            look,
            format!("{key}/delete"),
            &icons::TRASH,
            tr("Delete rule"),
            (30.0, 16.0),
            look.danger,
            ready.then_some(move |w: &mut Window| {
                w.dispatch(send(AutoModInput::Delete(id.clone())));
            }),
        ))
}

pub fn confirm_dialog(w: &Window, page: &AutoModPage) -> El {
    let look = &w.look;
    let name = page
        .confirm
        .as_deref()
        .and_then(|id| page.rule(id))
        .map(|rule| rule.name.as_str())
        .unwrap_or_default();
    let card = col()
        .key("server-settings/automod-dialog")
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(14.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, tr("Delete rule")))
        .child(form::note(
            look,
            &fill(
                tr("Are you sure you want to delete the rule \"{}\"? This action cannot be undone."),
                &[&name],
            ),
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(button(
                    look,
                    "server-settings/automod-dialog/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| w.dispatch(send(AutoModInput::Cancel))),
                ))
                .child(button(
                    look,
                    "server-settings/automod-dialog/confirm",
                    tr("Delete rule"),
                    Kind::Danger,
                    Some(|w| w.dispatch(send(AutoModInput::ConfirmDelete))),
                )),
        );
    over(look, card)
}
