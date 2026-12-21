//! Discord server onboarding questions and membership verification (rules
//! screening) screen (`AppState::onboarding`).

use icebreak_app_state::{Action, OnboardingScreen, OverlayAction};
use icebreak_protocol::chat::{VerificationAnswer, VerificationKind};
use icebreak_text::i18n::{fill, tr};
use rune::{Align, El, ScrollSpec, col, el, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, button, line, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

/// Main-area Onboarding & Rules Screening flow.
pub fn view(w: &Window, screen: &OnboardingScreen) -> El {
    let look = &w.look;
    let total = screen.total_steps().max(1);
    let step_label = if screen.on_verification() {
        tr("Before you can talk here...").to_owned()
    } else {
        fill(
            tr("Question {0} of {1}"),
            &[&(screen.step + 1).min(total), &total],
        )
    };

    let header = row()
        .key("onboarding/header")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .child(
            text(format!("{} — {step_label}", screen.server_name))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(small_button(
            look,
            "onboarding/dismiss",
            tr("Close"),
            Kind::Plain,
            |w| w.dispatch(Action::Overlay(OverlayAction::DismissOnboarding)),
        ));

    let mut body = col().w_full().padding(20.0).gap(12.0);
    if screen.loading {
        body = body.child(
            text(tr("Loading server onboarding..."))
                .font(type_::ROW)
                .color(look.muted),
        );
    } else if screen.total_steps() == 0 {
        body = body.child(
            text(
                screen
                    .error
                    .clone()
                    .unwrap_or_else(|| tr("Nothing to complete right now.").to_owned()),
            )
            .font(type_::ROW)
            .color(look.danger),
        );
    } else if let Some(prompt) = screen.current_prompt() {
        let head = row().gap(8.0).items_center().child(
            text(prompt.title.clone())
                .font(type_::TITLE)
                .color(look.text),
        );
        body = body.child(head).child(
            text(if prompt.required && prompt.single_select {
                tr("Required. Choose one.")
            } else if prompt.required {
                tr("Required. Choose at least one.")
            } else if prompt.single_select {
                tr("Choose one.")
            } else {
                tr("Choose all that apply.")
            })
            .font(type_::SMALL)
            .color(if prompt.required {
                look.danger
            } else {
                look.secondary
            }),
        );
        let picked = screen.selected_for(&prompt.id);
        for opt in &prompt.options {
            let chosen = picked.iter().any(|id| id == &opt.id);
            let prompt_id = prompt.id.clone();
            let opt_id = opt.id.clone();
            let mut card = col()
                .key(format!("onboarding/opt/{}/{}", prompt.id, opt.id))
                .role("button")
                .label(&opt.title)
                .focusable(true)
                .w_full()
                .padding(12.0)
                .gap(4.0)
                .radius(8.0)
                .fill(if chosen {
                    look.accent.alpha(0.2)
                } else {
                    look.raised
                })
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Overlay(OverlayAction::ToggleOnboardingOption {
                        prompt: prompt_id.clone(),
                        option: opt_id.clone(),
                    }));
                })
                .child(text(opt.title.clone()).font(type_::NAME).color(look.text));
            if !opt.description.is_empty() {
                card = card.child(
                    text(opt.description.clone())
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .wrap(),
                );
            }
            body = body.child(card);
        }
    } else if screen.on_verification()
        && let Some(form) = &screen.verification
    {
        if let Some(desc) = &form.description {
            body = body.child(
                text(desc.clone())
                    .font(type_::ROW)
                    .color(look.secondary)
                    .wrap(),
            );
        }
        for (idx, field) in form.fields.iter().enumerate() {
            match &field.kind {
                VerificationKind::Terms => {
                    let agreed = matches!(field.answer, Some(VerificationAnswer::Terms(true)));
                    let mut rules = col()
                        .w_full()
                        .padding(12.0)
                        .gap(6.0)
                        .radius(8.0)
                        .fill(look.raised)
                        .child(text(field.label.clone()).font(type_::NAME).color(look.text));
                    for rule in &field.values {
                        rules = rules.child(
                            text(format!("• {rule}"))
                                .font(type_::SMALL)
                                .color(look.secondary)
                                .wrap(),
                        );
                    }
                    rules = rules.child(small_button(
                        look,
                        format!("onboarding/terms/{idx}"),
                        format!(
                            "{} {}",
                            if agreed { "☑" } else { "☐" },
                            tr("I have read and agree to the rules")
                        ),
                        if agreed { Kind::Primary } else { Kind::Plain },
                        move |w| {
                            w.dispatch(Action::Overlay(OverlayAction::SetVerificationTerms {
                                index: idx,
                                agreed: !agreed,
                            }));
                        },
                    ));
                    body = body.child(rules);
                }
                VerificationKind::MultipleChoice => {
                    let chosen = match field.answer {
                        Some(VerificationAnswer::Choice(c)) => Some(c),
                        _ => None,
                    };
                    let mut choices = col()
                        .w_full()
                        .padding(12.0)
                        .gap(6.0)
                        .radius(8.0)
                        .fill(look.raised)
                        .child(text(field.label.clone()).font(type_::NAME).color(look.text));
                    for (c_idx, choice_label) in field.choices.iter().enumerate() {
                        choices = choices.child(small_button(
                            look,
                            format!("onboarding/choice/{idx}/{c_idx}"),
                            choice_label.clone(),
                            if chosen == Some(c_idx) {
                                Kind::Primary
                            } else {
                                Kind::Plain
                            },
                            move |w| {
                                w.dispatch(Action::Overlay(OverlayAction::SetVerificationChoice {
                                    index: idx,
                                    choice: c_idx,
                                }));
                            },
                        ));
                    }
                    body = body.child(choices);
                }
                VerificationKind::TextInput | VerificationKind::Paragraph => {
                    let mut card = col()
                        .w_full()
                        .padding(12.0)
                        .gap(4.0)
                        .radius(8.0)
                        .fill(look.raised)
                        .child(text(field.label.clone()).font(type_::NAME).color(look.text));
                    if let Some(edit) = w.areas.server_admin.answers.get(idx) {
                        card = card.child(
                            text_input(edit, type_::ROW)
                                .key(format!("onboarding/answer/{idx}"))
                                .label(tr("Write your answer..."))
                                .placeholder(tr("Write your answer..."), look.faint)
                                .align_y(Align::Center)
                                .color(look.text)
                                .w_full()
                                .h(36.0)
                                .px(10.0)
                                .radius(6.0)
                                .fill(look.field)
                                .on_edit(move |w: &mut Window| {
                                    &mut w.areas.server_admin.answers[idx]
                                }),
                        );
                    }
                    body = body.child(card);
                }
                VerificationKind::Other(_) => {
                    body = body.child(
                        col()
                            .w_full()
                            .padding(12.0)
                            .gap(4.0)
                            .radius(8.0)
                            .fill(look.raised)
                            .child(text(field.label.clone()).font(type_::NAME).color(look.text)),
                    );
                }
            }
        }
    }

    if let Some(err) = &screen.error {
        body = body.child(text(err.clone()).font(type_::SMALL).color(look.danger));
    }

    let mut footer = row().w_full().padding(16.0).gap(8.0).items_center();
    if screen.step > 0 {
        footer = footer.child(button(
            look,
            "onboarding/back",
            tr("Back"),
            Kind::Plain,
            Some(|w| w.dispatch(Action::Overlay(OverlayAction::OnboardingBack))),
        ));
    }
    footer = footer.child(el().grow(1.0));
    let can_advance = screen.can_advance();
    if screen.is_last_step() {
        footer = footer.child(button(
            look,
            "onboarding/finish",
            if screen.submitting {
                tr("Submitting...")
            } else {
                tr("Finish")
            },
            Kind::Primary,
            can_advance.then_some(|w: &mut Window| {
                w.dispatch(Action::Overlay(OverlayAction::SubmitOnboarding));
            }),
        ));
    } else {
        footer = footer.child(button(
            look,
            "onboarding/next",
            if screen.submitting {
                tr("Saving...")
            } else if screen.current_prompt().is_some_and(|prompt| {
                !prompt.required && screen.selected_for(&prompt.id).is_empty()
            }) {
                tr("Skip")
            } else {
                tr("Next")
            },
            Kind::Primary,
            can_advance.then_some(|w: &mut Window| {
                w.dispatch(Action::Overlay(OverlayAction::OnboardingNext));
            }),
        ));
    }

    col()
        .key("onboarding/screen")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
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
        .child(footer)
}

/// Banner shown above a server's conversation while onboarding or
/// membership verification is still unfinished (e.g. after dismissing the
/// flow).
pub fn banner(w: &Window) -> Option<El> {
    let look = &w.look;
    let server = w.client.state().pending_server_onboarding()?;
    let (words, label) = if server.pending_verification {
        (
            tr("You must complete a few more steps before you can talk in this server."),
            tr("Complete"),
        )
    } else {
        (
            tr("Finish this server's onboarding questions to customize your channels and roles."),
            tr("Start"),
        )
    };
    let id = server.id.clone();
    Some(
        row()
            .key("onboarding/banner")
            .w_full()
            .px(16.0)
            .py(6.0)
            .gap(12.0)
            .items_center()
            .fill(look.raised)
            .child(
                text(words)
                    .font(type_::ROW)
                    .color(look.text)
                    .grow(1.0)
                    .wrap(),
            )
            .child(small_button(
                look,
                "onboarding/banner-open",
                label,
                Kind::Primary,
                move |w| {
                    w.dispatch(Action::Overlay(OverlayAction::OpenOnboarding {
                        server: id.clone(),
                        edit_prompts: false,
                    }));
                },
            )),
    )
}
