//! Composer tools and modals: mention/channel autocomplete bar, Create Poll
//! dialog, New DM dialog, and the quick-insert composer tools strip.

use icebreak_core::application::prelude::*;
use icebreak_core::{
    application::{Action, POLL_HOURS, PollDraft, PollEdit, ThreadFrom},
    i18n::tr,
    mention::{self, Candidate},
};
use rune::{Align, El, ScrollSpec, TextEdit, Tx, col, el, row, text, text_input};

use super::kit::{Kind, button, line, small_button};
use crate::{
    look::{rgb, type_},
    plugins::look::Surface,
    window::Window,
};

const QUICK_EMOJI: &[&str] = &["👍", "❤️", "😂", "🔥", "🎉", "👀", "🙏", "✅"];

/// Window-local inputs for Create Poll, New DM, and composer tool state.
pub struct ComposerToolsUi {
    pub poll_question: TextEdit,
    pub poll_answers: Vec<(u32, TextEdit)>,
    poll_open: bool,
    told_poll_question: String,
    told_poll_answers: Vec<(u32, String)>,
    pub new_dm_query: TextEdit,
    new_dm_open: bool,
    told_new_dm_query: String,
    pub told_mention: Option<(char, String)>,
    pub tools_open: bool,
}

impl Default for ComposerToolsUi {
    fn default() -> Self {
        Self {
            poll_question: TextEdit::new(""),
            poll_answers: Vec::new(),
            poll_open: false,
            told_poll_question: String::new(),
            told_poll_answers: Vec::new(),
            new_dm_query: TextEdit::new(""),
            new_dm_open: false,
            told_new_dm_query: String::new(),
            told_mention: None,
            tools_open: false,
        }
    }
}

impl Window {
    pub(crate) fn sync_composer_tools(&mut self) {
        self.sync_poll_draft();
        self.sync_new_dm();
        self.sync_mention_query();
    }

    fn sync_poll_draft(&mut self) {
        let snap = self.client.state().poll_draft.as_ref().map(|d| {
            let answers: Vec<(u32, String)> =
                d.answers.iter().map(|a| (a.id, a.text.clone())).collect();
            (d.question.clone(), answers)
        });
        match snap {
            None => {
                if self.composer_tools.poll_open {
                    self.composer_tools.poll_open = false;
                    self.composer_tools.poll_question = TextEdit::new("");
                    self.composer_tools.poll_answers.clear();
                    self.composer_tools.told_poll_question.clear();
                    self.composer_tools.told_poll_answers.clear();
                }
            }
            Some((question, answers)) => {
                if !self.composer_tools.poll_open {
                    self.composer_tools.poll_open = true;
                    self.composer_tools.poll_question = TextEdit::new(question.clone());
                    self.composer_tools.told_poll_question = question;
                    self.composer_tools.poll_answers = answers
                        .iter()
                        .map(|(id, t)| (*id, TextEdit::new(t.clone())))
                        .collect();
                    self.composer_tools.told_poll_answers = answers;
                    return;
                }
                if self.composer_tools.poll_question.text != self.composer_tools.told_poll_question
                {
                    let q = self.composer_tools.poll_question.text.clone();
                    self.composer_tools.told_poll_question.clone_from(&q);
                    self.client
                        .dispatch(Action::EditPoll(PollEdit::Question(q)));
                }
                // Reconcile answer list shape if answers were added/removed in core.
                let same_ids = self.composer_tools.poll_answers.len() == answers.len()
                    && self
                        .composer_tools
                        .poll_answers
                        .iter()
                        .zip(&answers)
                        .all(|((a, _), (b, _))| a == b);
                if !same_ids {
                    self.composer_tools.poll_answers = answers
                        .iter()
                        .map(|(id, t)| (*id, TextEdit::new(t.clone())))
                        .collect();
                    self.composer_tools.told_poll_answers = answers;
                    return;
                }
                let mut edits = Vec::new();
                for (index, ((_, edit), (_, told))) in self
                    .composer_tools
                    .poll_answers
                    .iter()
                    .zip(self.composer_tools.told_poll_answers.iter_mut())
                    .enumerate()
                {
                    if edit.text != *told {
                        told.clone_from(&edit.text);
                        edits.push((index, edit.text.clone()));
                    }
                }
                for (index, text) in edits {
                    self.client
                        .dispatch(Action::EditPoll(PollEdit::Answer { index, text }));
                }
            }
        }
    }

    fn sync_new_dm(&mut self) {
        let query = self.client.state().new_dm.as_ref().map(|d| d.query.clone());
        match query {
            None => {
                if self.composer_tools.new_dm_open {
                    self.composer_tools.new_dm_open = false;
                    self.composer_tools.new_dm_query = TextEdit::new("");
                    self.composer_tools.told_new_dm_query.clear();
                }
            }
            Some(q) => {
                if !self.composer_tools.new_dm_open {
                    self.composer_tools.new_dm_open = true;
                    self.composer_tools.new_dm_query = TextEdit::new(q.clone());
                    self.composer_tools.told_new_dm_query = q;
                } else if self.composer_tools.new_dm_query.text
                    != self.composer_tools.told_new_dm_query
                {
                    let next = self.composer_tools.new_dm_query.text.clone();
                    self.composer_tools.told_new_dm_query.clone_from(&next);
                    self.client.dispatch(Action::NewDmQuery(next));
                }
            }
        }
    }

    fn sync_mention_query(&mut self) {
        let cursor = self.composer.focus.min(self.composer.text.len());
        let active =
            mention::query(&self.composer.text, cursor).map(|(_, sigil, q)| (sigil, q.to_owned()));
        if active != self.composer_tools.told_mention {
            self.composer_tools.told_mention.clone_from(&active);
            self.client.dispatch(Action::MentionQuery(active));
        }
    }

    /// Replace the active `@` or `#` query in the composer with `candidate`.
    pub fn insert_mention(&mut self, candidate: &Candidate) {
        let cursor = self.composer.focus.min(self.composer.text.len());
        let Some((start, sigil, _)) = mention::query(&self.composer.text, cursor) else {
            return;
        };
        let mut next = String::with_capacity(self.composer.text.len() + candidate.name.len() + 2);
        next.push_str(&self.composer.text[..start]);
        next.push(sigil);
        next.push_str(&candidate.name);
        next.push(' ');
        let caret = next.len();
        next.push_str(&self.composer.text[cursor..]);
        self.composer.replace_text(next);
        self.composer.anchor = caret;
        self.composer.focus = caret;
        self.composer_tools.told_mention = None;
        self.client.dispatch(Action::MentionQuery(None));
    }
}

/// Autocomplete popup rendered directly above the composer when typing `@` or `#`.
pub fn mentions_bar(w: &Window) -> Option<El> {
    let suggestions = w.client.state().mention_suggestions();
    if suggestions.is_empty() {
        return None;
    }
    let look = &w.look;
    let mut rows = col().w_full().gap(2.0);
    let mut previous: Option<(bool, bool)> = None;
    for (idx, cand) in suggestions.into_iter().enumerate() {
        let label = format!("{}{}", cand.sigil(), cand.name);
        let detail = match cand.mention.as_str() {
            "@everyone" => tr("Everyone in this channel").to_owned(),
            "@here" => tr("Everyone online here").to_owned(),
            _ => cand.username.clone().unwrap_or_default(),
        };
        if previous != Some((cand.group, cand.channel)) {
            previous = Some((cand.group, cand.channel));
            rows = rows.child(
                row().px(10.0).child(
                    text(match (cand.group, cand.channel) {
                        (false, _) => tr("MEMBERS"),
                        (true, false) => tr("ROLES"),
                        (true, true) => tr("CHANNELS"),
                    })
                    .font(type_::SMALL)
                    .color(look.muted),
                ),
            );
        }
        let ink = cand.color.map_or(look.text, rgb);
        let picked = cand;
        let mut item = row()
            .key(format!("mention/item/{idx}"))
            .role("button")
            .label(&label)
            .focusable(true)
            .w_full()
            .h(30.0)
            .px(10.0)
            .gap(8.0)
            .items_center()
            .radius(6.0)
            .hover(look.hover)
            .on_press(move |w: &mut Window, tx: &mut Tx| {
                w.insert_mention(&picked);
                tx.focus_when_shown("composer", false);
            })
            .child(text(label).font(type_::NAME).color(ink).truncate());
        if !detail.is_empty() {
            item = item.child(text(detail).font(type_::SMALL).color(look.muted).truncate());
        }
        rows = rows.child(item);
    }
    Some(
        col()
            .key("composer/mentions")
            .w_full()
            .px(16.0)
            .pb(6.0)
            .child(
                col()
                    .w_full()
                    .padding(6.0)
                    .radius(8.0)
                    .fill(look.raised)
                    .child(rows),
            ),
    )
}

/// Quick tools bar toggled by the composer's `+` button: Poll, Thread, Quick Emoji.
pub fn tools_bar(w: &Window) -> Option<El> {
    if !w.composer_tools.tools_open {
        return None;
    }
    let look = &w.look;
    let mut strip = row()
        .key("composer/tools-bar")
        .w_full()
        .px(16.0)
        .pb(6.0)
        .gap(6.0)
        .items_center()
        .wrap();
    if w.client.app.can_create_polls() {
        strip = strip.child(small_button(
            look,
            "composer/create-poll",
            tr("Create Poll"),
            Kind::Primary,
            |w| {
                w.composer_tools.tools_open = false;
                w.dispatch(Action::OpenPollDraft);
            },
        ));
    }
    if w.client.app.can_start_threads() {
        strip = strip.child(small_button(
            look,
            "composer/create-thread",
            tr("Create Thread"),
            Kind::Plain,
            |w| {
                w.composer_tools.tools_open = false;
                w.dispatch(Action::NewThread {
                    message: None,
                    from: ThreadFrom::PlusButton,
                });
            },
        ));
    }
    strip = strip.child(small_button(
        look,
        "composer/open-emoji",
        tr("Emoji"),
        Kind::Plain,
        |w| w.open_picker(super::picker::PickerTab::Emoji),
    ));
    if w.client.state().can_pick_gifs() {
        strip = strip.child(small_button(
            look,
            "composer/open-gifs",
            tr("GIFs"),
            Kind::Plain,
            |w| w.open_picker(super::picker::PickerTab::Gifs),
        ));
    }
    if w.client.state().can_pick_stickers() {
        strip = strip.child(small_button(
            look,
            "composer/open-stickers",
            tr("Stickers"),
            Kind::Plain,
            |w| w.open_picker(super::picker::PickerTab::Stickers),
        ));
    }
    // What plugins add to the attach menu, each named with its plugin.
    if let Some(room) = w.client.state().selected.clone() {
        for (at, added) in w
            .plugin_surface_rows(Surface::Attach, &room)
            .into_iter()
            .enumerate()
        {
            let key = added.key;
            let credit = added.subtitle.unwrap_or_default();
            strip = strip.child(small_button(
                look,
                format!("composer/plugin/{at}"),
                format!("{} \u{b7} {credit}", added.label),
                Kind::Plain,
                move |w| {
                    w.composer_tools.tools_open = false;
                    w.plugin_menu_row(&key);
                },
            ));
        }
    }
    for &emoji in QUICK_EMOJI {
        strip = strip.child(small_button(
            look,
            format!("composer/emoji/{emoji}"),
            emoji,
            Kind::Plain,
            move |w| {
                let mut next = w.composer.text.clone();
                next.push_str(emoji);
                let caret = next.len();
                w.composer.replace_text(next);
                w.composer.anchor = caret;
                w.composer.focus = caret;
                w.composer_tools.tools_open = false;
            },
        ));
    }
    Some(strip)
}

/// Modal dialog for creating a Discord poll (`AppState::poll_draft`).
pub fn poll_modal(w: &Window, draft: &PollDraft) -> El {
    let look = &w.look;
    let header = row()
        .w_full()
        .items_center()
        .child(
            text(tr("Create a Poll"))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0),
        )
        .child(small_button(
            look,
            "poll-draft/close",
            "×",
            Kind::Plain,
            |w| {
                w.dispatch(Action::ClosePollDraft);
            },
        ));

    let mut answers_col = col().w_full().gap(6.0);
    for (index, (id, edit)) in w.composer_tools.poll_answers.iter().enumerate() {
        let mut r = row().w_full().gap(6.0).items_center().child(
            text_input(edit, type_::ROW)
                .key(format!("poll-draft/answer/{id}"))
                .label(tr("Type your answer"))
                .placeholder(tr("Type your answer"), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .grow(1.0)
                .h(34.0)
                .px(10.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(move |w: &mut Window| &mut w.composer_tools.poll_answers[index].1),
        );
        if draft.answers.len() > 1 {
            r = r.child(
                small_button(
                    look,
                    format!("poll-draft/remove/{id}"),
                    "×",
                    Kind::Plain,
                    move |w| w.dispatch(Action::EditPoll(PollEdit::RemoveAnswer(index))),
                )
                .help(tr("Remove answer")),
            );
        }
        answers_col = answers_col.child(r);
    }
    if draft.can_add() {
        answers_col = answers_col.child(small_button(
            look,
            "poll-draft/add-answer",
            tr("Add another answer"),
            Kind::Plain,
            |w| w.dispatch(Action::EditPoll(PollEdit::AddAnswer)),
        ));
    }

    let mut durations = row().w_full().gap(6.0).wrap();
    for (idx, &hours) in POLL_HOURS.iter().enumerate() {
        let label = match hours {
            1 => tr("1 hour"),
            4 => tr("4 hours"),
            8 => tr("8 hours"),
            24 => tr("1 day"),
            72 => tr("3 days"),
            168 => tr("1 week"),
            _ => tr("2 weeks"),
        };
        durations = durations.child(small_button(
            look,
            format!("poll-draft/dur/{idx}"),
            label,
            if draft.duration == idx {
                Kind::Primary
            } else {
                Kind::Plain
            },
            move |w| w.dispatch(Action::EditPoll(PollEdit::Duration(idx))),
        ));
    }

    let multi = draft.multiselect;
    let mut body = col()
        .w_full()
        .gap(10.0)
        .child(text(tr("QUESTION")).font(type_::HEADING).color(look.muted))
        .child(
            text_input(&w.composer_tools.poll_question, type_::ROW)
                .key("poll-draft/question")
                .label(tr("QUESTION"))
                .placeholder(tr("What question do you want to ask?"), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(36.0)
                .px(10.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.composer_tools.poll_question),
        )
        .child(text(tr("ANSWERS")).font(type_::HEADING).color(look.muted))
        .child(answers_col)
        .child(text("DURATION").font(type_::HEADING).color(look.muted))
        .child(durations)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    text(tr("Allow Multiple Answers"))
                        .font(type_::ROW)
                        .color(look.text)
                        .grow(1.0),
                )
                .child(small_button(
                    look,
                    "poll-draft/multiselect",
                    if multi { "On" } else { "Off" },
                    if multi { Kind::Primary } else { Kind::Plain },
                    move |w| w.dispatch(Action::EditPoll(PollEdit::Multiselect(!multi))),
                )),
        );

    if let Some(msg) = draft.error.as_deref().or_else(|| draft.problem()) {
        body = body.child(text(msg.to_owned()).font(type_::SMALL).color(look.danger));
    }

    let modal = super::kit::modal_card(w, "poll-draft/modal", 460.0, 520.0)
        .gap(12.0)
        .child(header)
        .child(line(look))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
        .child(line(look))
        .child(
            row()
                .w_full()
                .justify_end()
                .gap(8.0)
                .child(button(
                    look,
                    "poll-draft/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| w.dispatch(Action::ClosePollDraft)),
                ))
                .child(button(
                    look,
                    "poll-draft/post",
                    tr("Post"),
                    Kind::Primary,
                    draft.can_post().then_some(|w: &mut Window| {
                        w.sync_composer_tools();
                        w.dispatch(Action::PostPoll);
                    }),
                )),
        );

    backdrop("poll-draft/backdrop", modal, |w| {
        w.dispatch(Action::ClosePollDraft);
    })
}

fn backdrop(key: &str, modal: El, dismiss: fn(&mut Window)) -> El {
    el().w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .child(
            el().key(key)
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .fill(rgb(0x000000).alpha(0.55))
                .on_press(dismiss),
        )
        .child(el().w_full().h_full().center().child(modal))
}
