//! Discord polls on messages, shown after Discord's client: the question
//! and its answers to pick, and once this account voted, the poll closed or
//! "Show results" was pressed, each answer's share of the votes, and a
//! press on an answer, or on the votes so far, shows who voted. What this
//! window alone knows of a poll (the answers picked before voting, whether
//! "Show results" was pressed) is kept among `revealed`, as
//! `{item}/pick{id}` and `{item}/results`.

use crate::icons;
use icebreak_app_state::Action;
use icebreak_model::chat::{ChatMessage, Poll};
use icebreak_text::i18n::{self, tr};
use rune::{El, col, el, row, text};

use crate::widgets::{Kind, small_button};
use crate::{look::type_, window::Window};

fn results_key(item: &str) -> String {
    format!("{item}/results")
}

fn pick_key(item: &str, answer: u64) -> String {
    format!("{item}/pick{answer}")
}

/// "1 vote", "3 votes".
fn votes_text(votes: usize) -> String {
    i18n::trn("{n} vote", "{n} votes", votes)
}

/// How long a poll has left, as Discord's client says it. Part of a minute
/// counts as one, so a poll of a day starts at "1d left".
fn time_left(seconds: u64) -> String {
    let seconds = if seconds < 60 {
        seconds
    } else {
        seconds.div_ceil(60) * 60
    };
    match seconds {
        86_400.. => i18n::fill(tr("{}d left"), &[&(seconds / 86_400)]),
        3_600.. => i18n::fill(tr("{}h left"), &[&(seconds / 3_600)]),
        60.. => i18n::fill(tr("{}m left"), &[&(seconds / 60)]),
        _ => tr("< 1m left").to_owned(),
    }
}

/// A message's poll's card.
pub fn view(w: &Window, message: &ChatMessage, poll: &Poll) -> El {
    card(w, message, poll, true)
}

/// A found message's poll's card (a pinned message's, a search's result's),
/// which nothing is done in: the votes show only once this account voted
/// or the poll closed, and it sends people to the message to vote.
pub fn found_view(w: &Window, message: &ChatMessage, poll: &Poll) -> El {
    card(w, message, poll, false)
}

fn card(w: &Window, message: &ChatMessage, poll: &Poll, interactive: bool) -> El {
    let look = &w.look;
    let item = &message.item;
    let now = icebreak_text::clock::now_ms() / 1000;
    let closed = poll.closed(now);
    let voted = poll.voted();
    let shown = interactive && w.revealed.contains(&results_key(item));
    let results = closed || voted || shown;
    let picked = |id: u64| interactive && w.revealed.contains(&pick_key(item, id));
    let total: usize = poll.answers.iter().map(|answer| answer.votes).sum();
    let most = poll.answers.iter().map(|answer| answer.votes).max();

    let mut card = col()
        .key(format!("poll/{item}"))
        .max_w(480.0)
        .w_full()
        .mt(4.0)
        .padding(16.0)
        .gap(8.0)
        .radius(8.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(
            text(&poll.question)
                .font(type_::TITLE)
                .color(look.text)
                .wrap(),
        );
    let prompt = match (closed, poll.multiselect) {
        _ if !interactive => "",
        (true, _) => "",
        (false, true) => tr("Select one or more answers"),
        (false, false) => tr("Select one answer"),
    };
    if !prompt.is_empty() {
        card = card.child(text(prompt).font(type_::SMALL).color(look.muted));
    }

    for answer in &poll.answers {
        let on = if results {
            answer.mine
        } else {
            picked(answer.id)
        };
        let percent = (answer.votes * 100 + total / 2)
            .checked_div(total)
            .unwrap_or(0);
        let leading = answer.votes > 0 && Some(answer.votes) == most;
        let mut label = String::new();
        if let Some(emoji) = &answer.emoji {
            label.push_str(emoji);
            label.push(' ');
        }
        label.push_str(&answer.text);
        let mut line = row().w_full().items_center().gap(10.0).child(
            text(label)
                .font(type_::NAME)
                .color(look.text)
                .grow(1.0)
                .wrap(),
        );
        if results {
            if answer.mine {
                line = line.child(rune::icon(&icons::CHECK, 16.0).color(look.accent));
            }
            line = line
                .child(
                    text(votes_text(answer.votes))
                        .font(type_::SMALL)
                        .color(look.secondary),
                )
                .child(
                    text(format!("{percent}%"))
                        .font(type_::NAME)
                        .color(look.text),
                );
        } else {
            line = line.child(if poll.multiselect {
                icons::checkbox(look, on)
            } else {
                icons::radio(look, on)
            });
        }
        let mut option = col()
            .key(format!("poll-answer/{item}/{}", answer.id))
            .w_full()
            .px(12.0)
            .py(8.0)
            .gap(4.0)
            .radius(8.0)
            .fill(if on {
                look.accent.alpha(0.2)
            } else {
                look.raised
            })
            .child(line);
        if results && total > 0 {
            let fraction = (answer.votes as f32 / total as f32).clamp(0.0, 1.0);
            let mut bar = row().w_full().h(4.0).radius(2.0).fill(look.sidebar);
            if fraction > 0.0 {
                bar = bar.child(el().w(0.0).grow(fraction).h(4.0).radius(2.0).fill(
                    if leading || answer.mine {
                        look.accent
                    } else {
                        look.muted
                    },
                ));
            }
            if fraction < 1.0 {
                bar = bar.child(el().w(0.0).grow(1.0 - fraction));
            }
            option = option.child(bar);
        }
        if interactive {
            let target = item.clone();
            let id = answer.id;
            option = option
                .role("button")
                .label(&answer.text)
                .focusable(true)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    // Once the results show, an answer shows who voted for it.
                    if results {
                        w.dispatch(Action::ShowVoters {
                            item: target.clone(),
                            answer: Some(id),
                        });
                    } else {
                        pick(w, &target, id, poll_multiselect(w, &target));
                    }
                });
        }
        card = card.child(option);
    }
    card.child(if interactive {
        footer(w, item, poll, (closed, voted, shown, results), total, now)
    } else {
        found_footer(w, closed, total)
    })
}

fn poll_multiselect(w: &Window, item: &str) -> bool {
    w.client
        .state()
        .message(item)
        .and_then(|message| message.poll.as_ref())
        .is_some_and(|poll| poll.multiselect)
}

/// An answer was picked, or unpicked, before voting.
fn pick(w: &mut Window, item: &str, answer: u64, multiselect: bool) {
    let key = pick_key(item, answer);
    if !w.revealed.remove(&key) {
        if !multiselect {
            let picks = format!("{item}/pick");
            w.revealed.retain(|kept| !kept.starts_with(&picks));
        }
        w.revealed.insert(key);
    }
}

/// The votes so far, the time left, and the card's buttons.
fn footer(
    w: &Window,
    item: &str,
    poll: &Poll,
    (closed, voted, shown, results): (bool, bool, bool, bool),
    total: usize,
    now: u64,
) -> El {
    let look = &w.look;
    let left = if closed {
        tr("Poll closed").to_owned()
    } else {
        poll.expiry
            .map(|expiry| time_left(expiry.saturating_sub(now)))
            .unwrap_or_default()
    };
    // The votes so far, which show who voted once the results do.
    let target = item.to_owned();
    let mut votes = text(votes_text(total))
        .key(format!("poll/votes/{item}"))
        .font(type_::SMALL)
        .color(look.secondary);
    if results {
        votes = votes
            .role("button")
            .focusable(true)
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::ShowVoters {
                    item: target.clone(),
                    answer: None,
                });
            });
    }
    let mut footer = row().w_full().pt(4.0).gap(8.0).items_center().child(votes);
    if !left.is_empty() {
        footer = footer.child(
            text(format!("\u{00b7}  {left}"))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    footer = footer.child(el().grow(1.0));
    if !results {
        let target = item.to_owned();
        footer = footer.child(small_button(
            look,
            format!("poll/show-results/{item}"),
            tr("Show results"),
            Kind::Plain,
            move |w| {
                w.revealed.insert(results_key(&target));
            },
        ));
    }
    if !closed {
        let any_picked = poll
            .answers
            .iter()
            .any(|answer| w.revealed.contains(&pick_key(item, answer.id)));
        let enabled = voted || shown || any_picked;
        let target = item.to_owned();
        let (label, kind, key): (&str, Kind, &str) = if voted {
            (tr("Remove Vote"), Kind::Plain, "remove-vote")
        } else if shown {
            (tr("Go back to vote"), Kind::Plain, "back")
        } else {
            (tr("Vote"), Kind::Primary, "vote")
        };
        let mut button = small_button(look, format!("poll/{key}/{item}"), label, kind, move |w| {
            if !enabled {
                return;
            }
            let picks = format!("{target}/pick");
            if voted {
                // Taking the vote back starts the poll afresh.
                let results = results_key(&target);
                w.revealed
                    .retain(|kept| !kept.starts_with(&picks) && *kept != results);
                w.dispatch(Action::Vote {
                    item: target.clone(),
                    answers: Vec::new(),
                });
            } else if shown {
                w.revealed.remove(&results_key(&target));
            } else {
                let answers = w
                    .revealed
                    .iter()
                    .filter_map(|kept| kept.strip_prefix(&picks)?.parse().ok())
                    .collect();
                w.dispatch(Action::Vote {
                    item: target.clone(),
                    answers,
                });
            }
        });
        if !enabled {
            button = button.disabled(true).fill(look.accent.alpha(0.5));
        }
        footer = footer.child(button);
    }
    if poll.can_end && !closed {
        let target = item.to_owned();
        footer = footer.child(small_button(
            look,
            format!("poll/end/{item}"),
            tr("End Poll Now"),
            Kind::Plain,
            move |w| w.dispatch(Action::AskEndPoll(target.clone())),
        ));
    }
    // Closing it before its time, once made sure of from the message's menu.
    if w.client.state().confirm_end_poll.as_deref() != Some(item) {
        return footer;
    }
    let ask = col()
        .gap(8.0)
        .pt(4.0)
        .child(
            text(tr(
                "End the poll now? This will close it immediately and reveal the results.",
            ))
            .font(type_::SMALL)
            .color(look.secondary)
            .wrap(),
        )
        .child(
            row()
                .gap(6.0)
                .items_center()
                .child(el().grow(1.0))
                .child(small_button(
                    look,
                    "poll/end-cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    |w| w.dispatch(Action::CancelEndPoll),
                ))
                .child(small_button(
                    look,
                    "poll/end-confirm",
                    tr("End Poll Now"),
                    Kind::Danger,
                    |w| w.dispatch(Action::EndPoll),
                )),
        );
    col().child(footer).child(ask)
}

/// A found poll's foot: the votes and "Poll closed" once it closed, before
/// that where to vote.
fn found_footer(w: &Window, closed: bool, total: usize) -> El {
    let look = &w.look;
    let mut footer = row().pt(4.0).gap(8.0).items_center();
    if closed {
        footer = footer
            .child(
                text(votes_text(total))
                    .font(type_::SMALL)
                    .color(look.secondary),
            )
            .child(
                text(tr("\u{00b7}  Poll closed"))
                    .font(type_::SMALL)
                    .color(look.muted),
            );
    } else {
        footer = footer.child(
            text(tr("View original message to interact"))
                .font(type_::SMALL)
                .color(look.secondary),
        );
    }
    footer
}

#[cfg(test)]
mod tests {
    use super::time_left;

    #[test]
    fn part_of_a_minute_counts_as_one() {
        assert_eq!(time_left(86_399), "1d left");
        assert_eq!(time_left(86_340), "23h left");
        assert_eq!(time_left(3_541), "1h left");
        assert_eq!(time_left(61), "2m left");
        assert_eq!(time_left(59), "< 1m left");
    }
}
