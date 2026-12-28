//! The person dialog (`AppState::person_dialog`): a note or a nickname to
//! write, unfriending or blocking to confirm, and a server member's
//! moderation, a timeout's length or how much of a ban's messages go, with
//! the reason for the audit log. And the moderation a member's menu offers,
//! as the core lists it (`Application::person_choices`), which opens it.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{
    Action, AppState, BAN_HISTORY, MenuChoice, OwnershipInput, PersonAsk, PersonDialog, Relation,
    SettingsAction, TIMEOUT_TIMES,
};
use icebreak_protocol::chat::MemberChange;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, TextEdit, col, el, row, text, text_input};

pub use icebreak_rune_kit::ui::person_dialog::PersonText;
use icebreak_rune_kit::widgets::{Kind, button, small_button, typed_first};
use icebreak_rune_kit::{look::type_, window::Window};

pub trait WindowPersonDialog {
    /// A new dialog's field holds what the core has (the note, once it
    /// came), and goes as the dialog does.
    fn sync_person_dialog(&mut self);
    fn answer_person(&mut self);
}

impl WindowPersonDialog for Window {
    fn sync_person_dialog(&mut self) {
        let Some(dialog) = self.client.state().person_dialog.as_ref() else {
            if self.person_text.made_for.is_some() {
                self.person_text = PersonText::default();
            }
            return;
        };
        let made_for = (dialog.user.clone(), dialog.ask, dialog.text.is_some());
        if self.person_text.made_for.as_ref() != Some(&made_for) {
            self.person_text = PersonText {
                edit: TextEdit::new(dialog.text.as_deref().unwrap_or_default()),
                skip_ask: false,
                made_for: Some(made_for),
            };
        }
    }

    fn answer_person(&mut self) {
        let call = self
            .client
            .state()
            .person_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.ask == PersonAsk::Call);
        if call && self.person_text.skip_ask {
            self.dispatch(Action::SkipCallPrompt(true));
            self.prefs.set_skip_call_prompt(true);
        }
        let text = self.person_text.edit.text.clone();
        self.dispatch(Action::Settings(SettingsAction::AnswerPerson(text)));
    }
}

/// The moderation a member's menu offers this account: their nickname, a
/// timeout or its end, kicking, banning and, from Members, giving them the
/// server. Each closes the menus.
pub fn moderation(w: &Window, user: &str) -> Vec<El> {
    let look = &w.look;
    let app = &w.client.app;
    let Some(place) = app.member_place(user).map(str::to_owned) else {
        return Vec::new();
    };
    let mut buttons = Vec::new();
    for choice in app.person_choices(user) {
        let label = match choice {
            MenuChoice::ServerNickname => tr("Change Nickname"),
            MenuChoice::Timeout => tr("Timeout"),
            MenuChoice::RemoveTimeout => tr("Remove Timeout"),
            MenuChoice::Kick => tr("Kick"),
            MenuChoice::Ban => tr("Ban"),
            MenuChoice::TransferOwnership => tr("Transfer Ownership"),
            _ => continue,
        };
        let (place, user) = (place.clone(), user.to_owned());
        let key = format!(
            "member-moderation/{}",
            label.to_lowercase().replace(' ', "-")
        );
        buttons.push(small_button(look, key, label, Kind::Plain, move |w| {
            w.member_menu = None;
            w.server_settings_ui.menu = None;
            w.dispatch(chosen(&place, &user, choice));
        }));
    }
    buttons
}

/// What a moderation choice of a member's menu sends.
fn chosen(place: &str, user: &str, choice: MenuChoice) -> Action {
    let ask = |ask| {
        Action::Settings(SettingsAction::AskMember {
            place: place.to_owned(),
            user: user.to_owned(),
            ask,
        })
    };
    match choice {
        MenuChoice::Timeout => ask(PersonAsk::Timeout),
        MenuChoice::RemoveTimeout => Action::Settings(SettingsAction::ChangeMember {
            place: place.to_owned(),
            user: user.to_owned(),
            change: MemberChange::Timeout {
                until_ms: None,
                reason: String::new(),
            },
        }),
        MenuChoice::Kick => ask(PersonAsk::Kick),
        MenuChoice::Ban => ask(PersonAsk::Ban),
        MenuChoice::TransferOwnership => Action::Settings(SettingsAction::Ownership(
            OwnershipInput::Transfer(user.to_owned()),
        )),
        _ => ask(PersonAsk::ServerNickname),
    }
}

/// The dialog over the dimmed window: its title and what it explains, a
/// timeout's or a ban's choices, the field, why it failed, Cancel and its
/// button.
pub fn modal(w: &Window, dialog: &PersonDialog) -> El {
    let look = &w.look;
    let prompt = prompt(w.client.state(), dialog);
    let mut body = col()
        .key("person-dialog")
        .w(w.card_width(440.0))
        .max_w_full()
        .padding(20.0)
        .gap(12.0)
        .radius(12.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(
            text(prompt.title)
                .font(type_::TITLE)
                .color(look.text)
                .w_full()
                .wrap(),
        );
    if !prompt.text.is_empty() {
        body = body.child(
            text(prompt.text)
                .font(type_::BODY)
                .color(look.secondary)
                .w_full()
                .wrap(),
        );
    }
    if !prompt.options.is_empty() {
        let mut options = col()
            .w_full()
            .gap(2.0)
            .child(text(prompt.heading).font(type_::HEAD).color(look.text));
        for (index, option) in prompt.options.into_iter().enumerate() {
            let chosen = index == dialog.choice;
            options = options.child(
                row()
                    .key(format!("person-dialog/option/{index}"))
                    .role("radio")
                    .label(option.as_str())
                    .focusable(true)
                    .w_full()
                    .h(32.0)
                    .px(10.0)
                    .gap(8.0)
                    .items_center()
                    .radius(6.0)
                    .fill(if chosen { look.active } else { look.sidebar })
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| {
                        w.dispatch(Action::Settings(SettingsAction::ChoosePersonOption(index)));
                    })
                    .child(
                        el().size(16.0, 16.0)
                            .children(
                                (chosen).then(|| icons::draw(&icons::CHECK, 16.0, look.accent)),
                            )
                            .w(14.0),
                    )
                    .child(text(option).font(type_::ROW).color(look.text).truncate()),
            );
        }
        body = body.child(options);
    }
    let loading = dialog.text.is_none();
    if !prompt.field.is_empty() {
        let field = typed_first(
            w,
            text_input(&w.person_text.edit, type_::BODY)
                .key("person-dialog/field")
                .label(prompt.field)
                .placeholder(
                    if loading {
                        tr("Loading...")
                    } else {
                        prompt.field
                    },
                    look.faint,
                )
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(40.0)
                .px(12.0)
                .radius(6.0)
                .fill(look.field),
        );
        body = body.child(if loading {
            field
        } else {
            field
                .on_edit(|w: &mut Window| &mut w.person_text.edit)
                .on_submit(|w: &mut Window, _| w.answer_person())
        });
    }
    if dialog.ask == PersonAsk::Call {
        let ticked = w.person_text.skip_ask;
        body = body.child(
            row()
                .key("person-dialog/skip")
                .role("checkbox")
                .label(tr("Don't ask again"))
                .focusable(true)
                .w_full()
                .h(32.0)
                .px(10.0)
                .gap(8.0)
                .items_center()
                .radius(6.0)
                .hover(look.hover)
                .on_press(|w: &mut Window| w.person_text.skip_ask = !w.person_text.skip_ask)
                .child(icons::checkbox(look, ticked))
                .child(
                    text(tr("Don't ask again"))
                        .font(type_::ROW)
                        .color(look.text),
                ),
        );
    }
    if let Some(error) = &dialog.error {
        body = body.child(icebreak_rune_kit::form::error(look, error).w_full().wrap());
    }
    let ready = !loading && !dialog.saving;
    let kind = if prompt.danger {
        Kind::Danger
    } else {
        Kind::Primary
    };
    body = body.child(
        row()
            .w_full()
            .gap(8.0)
            .justify_end()
            .child(button(
                look,
                "person-dialog/cancel",
                tr("Cancel"),
                Kind::Plain,
                Some(|w| w.dispatch(Action::Settings(SettingsAction::ClosePersonDialog))),
            ))
            .child(button(
                look,
                "person-dialog/confirm",
                prompt.confirm,
                kind,
                ready.then_some(|w: &mut Window| w.answer_person()),
            )),
    );
    icebreak_rune_kit::motion::layer(
        col()
            .key("person-dialog/backdrop")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(look.rail.alpha(0.75))
            .center()
            .child(icebreak_rune_kit::motion::dialog(body.modal(
                true,
                |w: &mut Window| {
                    w.dispatch(Action::Settings(SettingsAction::ClosePersonDialog));
                },
            ))),
    )
}

/// What the person dialog says.
struct Prompt {
    title: String,
    text: String,
    heading: &'static str,
    options: Vec<String>,
    field: &'static str,
    confirm: &'static str,
    danger: bool,
}

fn prompt(state: &AppState, dialog: &PersonDialog) -> Prompt {
    let name = &dialog.name;
    let me = state.relation(&dialog.user) == Relation::Me;
    let (title, text, field, confirm, danger) = match dialog.ask {
        PersonAsk::Note => (
            i18n::fill(tr("Note on {}"), &[&name]),
            tr("Only you see your note, in Discord too.").to_owned(),
            tr("Note"),
            tr("Save"),
            false,
        ),
        PersonAsk::Call => (
            tr("Ready to start a call?").to_owned(),
            tr("Enjoy this moment. Then jump in when you're ready.").to_owned(),
            "",
            tr("Start Call"),
            false,
        ),
        PersonAsk::Nickname => (
            i18n::fill(tr("Nickname for {}"), &[&name]),
            tr("Only you see the nickname you give a friend. Leave it empty to remove it.")
                .to_owned(),
            tr("Nickname"),
            tr("Save"),
            false,
        ),
        PersonAsk::Unfriend => (
            i18n::fill(tr("Remove {} as a friend?"), &[&name]),
            i18n::fill(
                tr("You'll need to send {} a friend request to be friends again."),
                &[&name],
            ),
            "",
            tr("Remove friend"),
            true,
        ),
        PersonAsk::Block => (
            i18n::fill(tr("Block {}?"), &[&name]),
            i18n::fill(
                tr(
                    "Blocking {} also removes them as a friend. Their messages show collapsed, and they can't message you.",
                ),
                &[&name],
            ),
            "",
            tr("Block"),
            true,
        ),
        PersonAsk::TransferGroupOwnership => (
            tr("Transfer Group Ownership").to_owned(),
            i18n::fill(tr("Transfer ownership of this group to {}?"), &[&name]),
            "",
            tr("Confirm"),
            true,
        ),
        PersonAsk::ServerNickname if me => (
            tr("Change your nickname").to_owned(),
            tr("Everyone in this server sees it. Leave it empty to go by your name.").to_owned(),
            tr("Nickname"),
            tr("Save"),
            false,
        ),
        PersonAsk::ServerNickname => (
            i18n::fill(tr("Change {}'s nickname"), &[&name]),
            tr("Everyone in this server sees it. Leave it empty to reset it to their name.")
                .to_owned(),
            tr("Nickname"),
            tr("Save"),
            false,
        ),
        PersonAsk::Timeout => (
            i18n::fill(tr("Time out {}"), &[&name]),
            i18n::fill(
                tr(
                    "Until it ends, {} can read the server but can't send messages, react, or join voice. The reason goes in the server's audit log.",
                ),
                &[&name],
            ),
            tr("Reason (optional)"),
            tr("Time out"),
            true,
        ),
        PersonAsk::Kick => (
            i18n::fill(tr("Kick {}?"), &[&name]),
            i18n::fill(
                tr(
                    "{} can join again with a new invite. The reason goes in the server's audit log.",
                ),
                &[&name],
            ),
            tr("Reason (optional)"),
            tr("Kick"),
            true,
        ),
        PersonAsk::Ban => (
            i18n::fill(tr("Ban {}?"), &[&name]),
            i18n::fill(
                tr(
                    "{} can't join again until unbanned. The reason goes in the server's audit log.",
                ),
                &[&name],
            ),
            tr("Reason (optional)"),
            tr("Ban"),
            true,
        ),
    };
    let (heading, options) = match dialog.ask {
        PersonAsk::Timeout => (tr("Duration"), TIMEOUT_TIMES.map(span).to_vec()),
        PersonAsk::Ban => (
            tr("Delete their messages from"),
            // As Discord's: hours up to a day, then days.
            BAN_HISTORY
                .map(|seconds| match seconds / 3600 {
                    0 => tr("Don't delete any").to_owned(),
                    1 => tr("The last hour").to_owned(),
                    hours if hours <= 24 => i18n::fill(tr("The last {} hours"), &[&hours]),
                    hours => i18n::fill(tr("The last {} days"), &[&(hours / 24)]),
                })
                .to_vec(),
        ),
        _ => ("", Vec::new()),
    };
    Prompt {
        title,
        text,
        heading,
        options,
        field,
        confirm,
        danger,
    }
}

/// A timeout's length in words: "60 seconds", "1 hour", "1 week".
pub fn span(seconds: u32) -> String {
    let count = |per: u32| (seconds / per) as usize;
    match seconds {
        seconds if seconds % (7 * 86400) == 0 => {
            i18n::trn("{n} week", "{n} weeks", count(7 * 86400))
        }
        seconds if seconds % 86400 == 0 => i18n::trn("{n} day", "{n} days", count(86400)),
        seconds if seconds % 3600 == 0 => i18n::trn("{n} hour", "{n} hours", count(3600)),
        seconds if seconds % 60 == 0 && seconds > 60 => {
            i18n::trn("{n} minute", "{n} minutes", count(60))
        }
        seconds => i18n::trn("{n} second", "{n} seconds", seconds as usize),
    }
}
