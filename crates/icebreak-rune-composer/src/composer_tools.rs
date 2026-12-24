//! Composer tools and modals: mention/channel autocomplete bar, Create Poll
//! dialog, New DM dialog.

use icebreak_app_state::{Action, POLL_HOURS, PollDraft, PollEdit};
use icebreak_rune_kit::chrome::modal::backdrop;
use icebreak_rune_kit::icons;
use icebreak_text::{
    i18n::tr,
    mention::{self, Candidate},
};
use rune::{Align, El, ScrollSpec, TextEdit, Tx, col, row, text, text_input};

use icebreak_rune_kit::segments::{self, Segment};
use icebreak_rune_kit::widgets::{Kind, button, line, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

pub trait WindowComposerTools {
    fn sync_composer_tools(&mut self);
    fn sync_poll_draft(&mut self);
    fn sync_new_dm(&mut self);
    fn sync_mention_query(&mut self);
    /// Replace the active `@` or `#` query in the composer with `candidate`.
    fn insert_mention(&mut self, candidate: &Candidate);
}

impl WindowComposerTools for Window {
    fn sync_composer_tools(&mut self) {
        self.sync_poll_draft();
        self.sync_new_dm();
        self.sync_mention_query();
    }

    fn sync_poll_draft(&mut self) {
        enum DraftSync {
            Closed,
            Opened {
                question: String,
                answers: Vec<(u32, String)>,
            },
            Sync {
                question_edit: Option<String>,
                rebuilt_answers: Option<Vec<(u32, String)>>,
            },
        }
        let sync = match self.client.state().poll_draft.as_ref() {
            None => DraftSync::Closed,
            Some(draft) if !self.composer_tools.poll_open => DraftSync::Opened {
                question: draft.question.clone(),
                answers: draft
                    .answers
                    .iter()
                    .map(|a| (a.id, a.text.clone()))
                    .collect(),
            },
            Some(draft) => {
                let question_edit = (self.composer_tools.poll_question.text
                    != self.composer_tools.told_poll_question)
                    .then(|| {
                        let q = self.composer_tools.poll_question.text.clone();
                        self.composer_tools.told_poll_question.clone_from(&q);
                        q
                    });
                let same_ids = self.composer_tools.poll_answers.len() == draft.answers.len()
                    && self
                        .composer_tools
                        .poll_answers
                        .iter()
                        .zip(&draft.answers)
                        .all(|((a, _), b)| *a == b.id);
                let rebuilt_answers = (!same_ids).then(|| {
                    draft
                        .answers
                        .iter()
                        .map(|a| (a.id, a.text.clone()))
                        .collect()
                });
                DraftSync::Sync {
                    question_edit,
                    rebuilt_answers,
                }
            }
        };
        match sync {
            DraftSync::Closed => {
                if self.composer_tools.poll_open {
                    self.composer_tools.poll_open = false;
                    self.composer_tools.poll_question = TextEdit::new("");
                    self.composer_tools.poll_answers.clear();
                    self.composer_tools.told_poll_question.clear();
                    self.composer_tools.told_poll_answers.clear();
                }
            }
            DraftSync::Opened { question, answers } => {
                self.composer_tools.poll_open = true;
                self.composer_tools.poll_question = TextEdit::new(question.clone());
                self.composer_tools.told_poll_question = question;
                self.composer_tools.poll_answers = answers
                    .iter()
                    .map(|(id, t)| (*id, TextEdit::new(t.clone())))
                    .collect();
                self.composer_tools.told_poll_answers = answers;
            }
            DraftSync::Sync {
                question_edit,
                rebuilt_answers,
            } => {
                if let Some(q) = question_edit {
                    self.client
                        .dispatch(Action::EditPoll(PollEdit::Question(q)));
                }
                // Reconcile answer list shape if answers were added/removed in core.
                if let Some(answers) = rebuilt_answers {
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
        enum DmSync {
            Closed,
            Opened(String),
            Open,
        }
        let sync = match self.client.state().new_dm.as_ref() {
            None => DmSync::Closed,
            Some(d) if !self.composer_tools.new_dm_open => DmSync::Opened(d.query.clone()),
            Some(_) => DmSync::Open,
        };
        match sync {
            DmSync::Closed => {
                if self.composer_tools.new_dm_open {
                    self.composer_tools.new_dm_open = false;
                    self.composer_tools.new_dm_query = TextEdit::new("");
                    self.composer_tools.told_new_dm_query.clear();
                }
            }
            DmSync::Opened(q) => {
                self.composer_tools.new_dm_open = true;
                self.composer_tools.new_dm_query = TextEdit::new(q.clone());
                self.composer_tools.told_new_dm_query = q;
            }
            DmSync::Open => {
                if self.composer_tools.new_dm_query.text != self.composer_tools.told_new_dm_query {
                    let next = self.composer_tools.new_dm_query.text.clone();
                    self.composer_tools.told_new_dm_query.clone_from(&next);
                    self.client.dispatch(Action::NewDmQuery(next));
                }
            }
        }
    }

    fn sync_mention_query(&mut self) {
        let cursor = self.composer.focus.min(self.composer.text.len());
        let active = mention::query(&self.composer.text, cursor).map(|(_, sigil, q)| (sigil, q));
        let same = match (&active, &self.composer_tools.told_mention) {
            (None, None) => true,
            (Some((s1, q1)), Some((s2, q2))) => s1 == s2 && *q1 == q2.as_str(),
            _ => false,
        };
        if !same {
            let owned = active.map(|(sigil, q)| (sigil, q.to_owned()));
            self.composer_tools.told_mention.clone_from(&owned);
            self.client.dispatch(Action::MentionQuery(owned));
        }
    }

    fn insert_mention(&mut self, candidate: &Candidate) {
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
        let ink = cand
            .color
            .map_or(look.text, |color| look.name(color, look.raised));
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
        .child(icons::icon_button(
            look,
            "poll-draft/close",
            &icons::X,
            tr("Close"),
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
                icons::icon_button(
                    look,
                    format!("poll-draft/remove/{id}"),
                    &icons::X,
                    tr("Close"),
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

    let durations = POLL_HOURS.iter().enumerate().map(|(idx, &hours)| {
        let label = match hours {
            1 => tr("1 hour"),
            4 => tr("4 hours"),
            8 => tr("8 hours"),
            24 => tr("1 day"),
            72 => tr("3 days"),
            168 => tr("1 week"),
            _ => tr("2 weeks"),
        };
        Segment::new(
            format!("poll-draft/dur/{idx}"),
            label,
            draft.duration == idx,
        )
    });
    let durations = segments::bar(look, durations, |w, idx| {
        w.dispatch(Action::EditPoll(PollEdit::Duration(idx)));
    });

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

    let modal = icebreak_rune_kit::widgets::modal_card(w, "poll-draft/modal", 460.0, 520.0)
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

    backdrop("poll-draft", modal, |w| {
        w.dispatch(Action::ClosePollDraft);
    })
}
