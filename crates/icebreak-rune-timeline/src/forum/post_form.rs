//! The form for a new post: its title, its tags from a menu, the forum's
//! guidelines, and its first message with files, Post making it.

use crate::forum::WindowForum;
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, NewPost, POST_TAGS, PickerAction};
use icebreak_model::chat::{ChatRoom, ForumTag};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{Align, El, ScrollSpec, col, row, text, text_input};

use icebreak_rune_kit::{
    form,
    leave_ask::leave_question,
    look::type_,
    markdown, uploads,
    widgets::{Kind, button, line, small_button},
    window::Window,
};

pub(super) fn view(w: &Window, room: &ChatRoom, form_: &NewPost) -> El {
    let look = &w.look;
    let state = w.client.state();
    let app = &w.client.app;
    let posting = form_.posting;
    let head = row()
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .child(rune::icon(&icons::FORUM, 18.0).color(look.faint))
        .child(
            text(tr("New Post"))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0),
        )
        .child(small_button(
            look,
            "forum/post-cancel",
            tr("Close"),
            Kind::Plain,
            |w| w.dispatch(Action::Picker(PickerAction::CloseNewPost)),
        ));

    let mut fields = col().w_full().padding(16.0).gap(16.0).child(
        col()
            .w_full()
            .gap(8.0)
            .child(form::heading(look, tr("POST TITLE")))
            .child(
                text_input(&w.forum_ui.post_title, type_::ROW)
                    .key("forum/post-title")
                    .label(tr("Title"))
                    .placeholder(tr("Title"), look.faint)
                    .align_y(Align::Center)
                    .color(look.text)
                    .w_full()
                    .h(40.0)
                    .px(12.0)
                    .radius(6.0)
                    .fill(look.field)
                    .on_edit(|w: &mut Window| &mut w.forum_ui.post_title),
            ),
    );
    let info = app.forum_info(&room.id).unwrap_or_default();
    let choices = app.post_tags(&room.id);
    if !choices.is_empty() {
        let more = form_.tags.len() < POST_TAGS;
        let mut chips = row().w_full().gap(6.0).items_center().flex_wrap();
        for id in &form_.tags {
            if let Some(tag) = choices.iter().find(|tag| &tag.id == id) {
                chips = chips.child(chosen_tag(w, tag, posting));
            }
        }
        let mut add = small_button(
            look,
            "forum/post-tags",
            tr("Add tags"),
            Kind::Plain,
            move |w| {
                if more && !w.client.state().new_post().is_some_and(|p| p.posting) {
                    w.forum_ui.tags_menu = !w.forum_ui.tags_menu;
                }
            },
        );
        if posting || !more {
            add = add.focusable(false);
        }
        chips = chips.child(add);
        let label = if info.require_tag {
            tr("TAGS (REQUIRED)")
        } else {
            tr("TAGS")
        };
        let mut tags = col()
            .w_full()
            .gap(8.0)
            .child(form::heading(look, label))
            .child(chips);
        if w.forum_ui.tags_menu {
            tags = tags.child(tags_menu(w, &choices, &form_.tags, more));
        }
        fields = fields.child(tags);
    }
    if let Some(topic) = state.topic.as_ref().filter(|t| !t.body.trim().is_empty()) {
        fields = fields.child(guidelines(w, &topic.body));
    }
    fields = fields.child(
        w.message_field(
            text_input(&w.forum_ui.post_body, type_::ROW)
                .key("forum/post-body")
                .label(tr("Enter a message..."))
                .placeholder(tr("Enter a message..."), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .px(12.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.forum_ui.post_body),
            44.0,
        ),
    );
    if let Some(tray) = uploads::tray(w) {
        fields = fields.child(tray);
    }
    if state.can_attach() && !posting {
        fields = fields.child(small_button(
            look,
            "forum/attach",
            tr("Attach files"),
            Kind::Plain,
            |w| w.attach_files(uploads::Place::Channel),
        ));
    }
    if let Some(error) = &form_.error {
        fields = fields.child(form::error(look, error));
    }
    fields = fields.child(row().w_full().justify_end().child(button(
        look,
        "forum/post-submit",
        if posting {
            tr("Posting...")
        } else {
            tr("Post")
        },
        Kind::Primary,
        (!posting).then_some(|w: &mut Window| {
            w.sync_forum();
            w.dispatch(Action::Picker(PickerAction::CreatePost));
        }),
    )));

    let mut page = col()
        .key("forum/post-form")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(head)
        .child(line(look))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(fields),
        );
    if form_.leaving {
        page = page.child(leave_question(
            w,
            "forum/post",
            |w| w.dispatch(Action::Picker(PickerAction::StayInNewPost)),
            |w| w.dispatch(Action::Picker(PickerAction::LeaveNewPost)),
        ));
    }
    page
}

/// The forum's post guidelines, folding away.
fn guidelines(w: &Window, body: &str) -> El {
    let look = &w.look;
    let shown = !w.forum_ui.guidelines_hidden;
    let label = if shown {
        tr("Hide post guidelines")
    } else {
        tr("Show post guidelines")
    };
    let mut guide = col()
        .key("forum/guidelines")
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(8.0)
        .fill(look.sidebar)
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text(tr("Post Guidelines"))
                        .font(type_::NAME)
                        .color(look.text)
                        .grow(1.0),
                )
                .child(
                    row()
                        .key("forum/guidelines-toggle")
                        .role("button")
                        .label(label)
                        .focusable(true)
                        .size(24.0, 24.0)
                        .center()
                        .radius(4.0)
                        .hover(look.hover)
                        .on_press(|w: &mut Window| {
                            w.forum_ui.guidelines_hidden = !w.forum_ui.guidelines_hidden;
                        })
                        .child(
                            rune::icon(
                                if shown {
                                    &icons::CHEVRON_DOWN
                                } else {
                                    &icons::CHEVRON_RIGHT
                                },
                                16.0,
                            )
                            .color(look.muted),
                        ),
                ),
        );
    if shown {
        guide = guide.child(
            col()
                .w_full()
                .max_h(220.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(markdown::field(w, "forum/guidelines-body".to_owned(), body)),
        );
    }
    guide
}

/// A tag chosen for the post: a click takes it away.
fn chosen_tag(w: &Window, tag: &ForumTag, posting: bool) -> El {
    let look = &w.look;
    let id = tag.id.clone();
    let mut chip = row()
        .key(format!("forum/post-tag/{}", tag.id))
        .role("button")
        .label(tag.name.as_str())
        .focusable(!posting)
        .h(28.0)
        .pl(10.0)
        .gap(4.0)
        .items_center()
        .radius(14.0)
        .fill(look.raised);
    if let Some(shown) = &tag.emoji {
        chip = chip.child(
            w.icon(shown.picture.as_deref(), 14.0, 0.0)
                .unwrap_or_else(|| text(shown.text.clone()).font(type_::SMALL)),
        );
    }
    chip = chip
        .child(text(tag.name.clone()).font(type_::NAME).color(look.text))
        .child(rune::icon(&icons::X, 16.0).color(look.muted));
    if !posting {
        chip = chip.hover(look.active).on_press(move |w: &mut Window| {
            w.dispatch(Action::Picker(PickerAction::TogglePostTag(id.clone())));
        });
    }
    chip
}

/// The menu of the forum's tags, each with its box.
fn tags_menu(w: &Window, choices: &[ForumTag], chosen: &[String], more: bool) -> El {
    let look = &w.look;
    let mut list = col()
        .key("forum/tags-menu")
        .w(320.0)
        .padding(6.0)
        .gap(2.0)
        .radius(8.0)
        .fill(look.raised)
        .child(
            text(tr("Select up to 5 tags"))
                .font(type_::HEADING)
                .color(look.muted)
                .px(8.0)
                .py(6.0),
        );
    for tag in choices {
        let ticked = chosen.contains(&tag.id);
        let enabled = ticked || more;
        let id = tag.id.clone();
        let mut line = row()
            .key(format!("forum/tags-menu/{}", tag.id))
            .role("checkbox")
            .label(tag.name.as_str())
            .focusable(enabled)
            .w_full()
            .h(36.0)
            .px(8.0)
            .gap(8.0)
            .items_center()
            .radius(4.0);
        if let Some(shown) = &tag.emoji {
            line = line.child(
                w.icon(shown.picture.as_deref(), 16.0, 0.0)
                    .unwrap_or_else(|| text(shown.text.clone()).font(type_::SMALL)),
            );
        }
        line = line
            .child(
                text(tag.name.clone())
                    .font(type_::ROW)
                    .color(if enabled { look.text } else { look.faint })
                    .grow(1.0),
            )
            .child(icebreak_rune_server_admin::server_dialogs::checkbox(
                look, ticked,
            ));
        if enabled {
            line = line.hover(look.hover).on_press(move |w: &mut Window| {
                w.dispatch(Action::Picker(PickerAction::TogglePostTag(id.clone())));
            });
        }
        list = list.child(line);
    }
    list
}
