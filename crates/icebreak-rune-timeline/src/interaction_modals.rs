//! Modal views for bot select menus (`AppState::select_menu`) and bot forms
//! (`AppState::interaction_modal`).

use icebreak_app_state::{Action, InteractionModal, ModalField, OverlayAction, SelectMenu};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, ScrollSpec, col, el, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, button, line, small_button};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

const TEXT_INPUT: u64 = 4;
const TEXT_DISPLAY: u64 = 10;
const FILE_UPLOAD: u64 = 19;
const UNSUPPORTED: u64 = 0;
const RADIO_GROUP: u64 = 21;
const CHECKBOX_GROUP: u64 = 22;
const CHECKBOX: u64 = 23;

/// Modal picker for an open bot select menu (`AppState::select_menu`).
pub fn select_modal(w: &Window, menu: &SelectMenu) -> El {
    let look = &w.look;
    let title = if menu.label.is_empty() {
        "Select an option".to_owned()
    } else {
        menu.label.clone()
    };
    let mut list = col().w_full().gap(4.0);
    let query = menu.query.to_lowercase();
    let mut shown = 0;
    for (idx, choice) in menu.choices.iter().enumerate() {
        if !query.is_empty()
            && !choice.label.to_lowercase().contains(&query)
            && !choice.description.to_lowercase().contains(&query)
        {
            continue;
        }
        shown += 1;
        let mut label_col = col().grow(1.0).gap(2.0).child(
            text(if choice.emoji.is_empty() {
                choice.label.clone()
            } else {
                format!("{} {}", choice.emoji, choice.label)
            })
            .font(type_::ROW)
            .color(look.text)
            .truncate(),
        );
        if !choice.description.is_empty() {
            label_col = label_col.child(
                text(choice.description.clone())
                    .font(type_::SMALL)
                    .color(look.muted)
                    .truncate(),
            );
        }
        list = list.child(
            row()
                .key(format!("select/choice/{idx}"))
                .role("button")
                .label(&choice.label)
                .focusable(true)
                .w_full()
                .px(10.0)
                .py(8.0)
                .items_center()
                .gap(8.0)
                .radius(6.0)
                .fill(if choice.selected {
                    look.active
                } else {
                    look.chat
                })
                .hover(look.hover)
                .child(label_col)
                .child(
                    text(if choice.selected { "✓" } else { "" })
                        .font(type_::ROW)
                        .color(look.accent),
                )
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Overlay(OverlayAction::ToggleSelect(idx)));
                }),
        );
    }
    if shown == 0 {
        list = list.child(
            row().w_full().h(40.0).center().child(
                text(tr("No matching options."))
                    .key("select/empty")
                    .font(type_::ROW)
                    .color(look.secondary),
            ),
        );
    }

    let mut footer = row().w_full().justify_end().gap(8.0).child(button(
        look,
        "select/close",
        tr("Close"),
        Kind::Plain,
        Some(|w| w.dispatch(Action::Overlay(OverlayAction::CloseSelect))),
    ));
    if menu.max > 1 {
        footer = footer.child(button(
            look,
            "select/submit",
            tr("Submit"),
            Kind::Primary,
            Some(|w| w.dispatch(Action::Overlay(OverlayAction::SubmitSelect))),
        ));
    }

    let modal = icebreak_rune_kit::widgets::modal_card(w, "select/modal", 420.0, 420.0)
        .gap(10.0)
        .child(text(title).font(type_::TITLE).color(look.text))
        .child(
            text_input(&w.interactions_ui.select_query, type_::ROW)
                .key("select/search")
                .label("Filter options")
                .placeholder("Search…", look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(34.0)
                .px(10.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.interactions_ui.select_query),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(list),
        )
        .child(line(look))
        .child(footer);

    backdrop("select/backdrop", modal, |w| {
        w.dispatch(Action::Overlay(OverlayAction::CloseSelect));
    })
}

/// Modal form shown when a bot opens an `INTERACTION_MODAL_CREATE` dialog.
pub fn interaction_modal(w: &Window, modal: &InteractionModal) -> El {
    let look = &w.look;
    let mut fields_col = col().w_full().gap(10.0);
    for (idx, field) in modal.fields.iter().enumerate() {
        fields_col = fields_col.child(modal_field(w, idx, field));
    }
    if !modal.supported {
        fields_col = fields_col.child(
            text(tr(
                "This form has a part Icebreak can't fill yet. Use it in Discord.",
            ))
            .font(type_::SMALL)
            .color(look.danger)
            .wrap(),
        );
    }
    if let Some(err) = &modal.error {
        fields_col = fields_col.child(text(err.clone()).font(type_::SMALL).color(look.danger));
    }

    let can_submit = modal.supported && !modal.saving();
    let box_el = icebreak_rune_kit::widgets::modal_card(w, "bot-modal/container", 480.0, 480.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text(modal.title.clone())
                        .font(type_::TITLE)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(small_button(
                    look,
                    "bot-modal/close",
                    "×",
                    Kind::Plain,
                    |w| {
                        w.dispatch(Action::Overlay(OverlayAction::CloseModal));
                    },
                )),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(fields_col),
        )
        .child(line(look))
        .child(
            row()
                .w_full()
                .justify_end()
                .gap(8.0)
                .child(button(
                    look,
                    "bot-modal/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| w.dispatch(Action::Overlay(OverlayAction::CloseModal))),
                ))
                .child(button(
                    look,
                    "bot-modal/submit",
                    if modal.saving() {
                        tr("Submitting…")
                    } else {
                        tr("Submit")
                    },
                    Kind::Primary,
                    can_submit.then_some(|w: &mut Window| {
                        w.dispatch(Action::Overlay(OverlayAction::SubmitModal));
                    }),
                )),
        );
    backdrop("bot-modal/backdrop", box_el, |w| {
        w.dispatch(Action::Overlay(OverlayAction::CloseModal));
    })
}

fn modal_field(w: &Window, idx: usize, field: &ModalField) -> El {
    let look = &w.look;
    if field.kind == TEXT_DISPLAY {
        return text(field.value.clone())
            .font(type_::ROW)
            .color(look.secondary)
            .wrap();
    }
    let mut group = col().w_full().gap(4.0);
    if !field.label.is_empty() {
        let title = if field.required {
            format!("{} *", field.label)
        } else {
            field.label.clone()
        };
        group = group.child(text(title).font(type_::HEADING).color(look.text));
    }
    if !field.description.is_empty() {
        group = group.child(
            text(field.description.clone())
                .font(type_::SMALL)
                .color(look.muted)
                .wrap(),
        );
    }

    match field.kind {
        TEXT_INPUT => {
            if let Some(edit) = w.interactions_ui.modal_inputs.get(idx) {
                let mut input = text_input(edit, type_::ROW)
                    .key(format!("bot-modal/field/{idx}"))
                    .label(&field.label)
                    .placeholder(&field.placeholder, look.faint)
                    .color(look.text)
                    .w_full()
                    .px(10.0)
                    .radius(6.0)
                    .fill(look.field)
                    .on_edit(move |w: &mut Window| &mut w.interactions_ui.modal_inputs[idx]);
                input = if field.paragraph {
                    input.h(80.0).py(8.0)
                } else {
                    input.h(36.0).align_y(Align::Center)
                };
                group = group.child(input);
            }
        }
        3 | 5..=8 => {
            let summary = if field.values.is_empty() {
                if field.placeholder.is_empty() {
                    tr("Make a selection").to_owned()
                } else {
                    field.placeholder.clone()
                }
            } else {
                field
                    .values
                    .iter()
                    .map(|value| {
                        field
                            .options
                            .iter()
                            .find(|option| option.value == *value)
                            .map_or(value.as_str(), |option| option.label.as_str())
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            group = group.child(
                row()
                    .key(format!("bot-modal/select/{idx}"))
                    .role("button")
                    .label(&summary)
                    .focusable(true)
                    .w_full()
                    .h(36.0)
                    .px(10.0)
                    .items_center()
                    .radius(6.0)
                    .fill(look.field)
                    .hover(look.hover)
                    .child(
                        text(summary)
                            .font(type_::ROW)
                            .color(look.text)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(text("▾").font(type_::SMALL).color(look.muted))
                    .on_press(move |w: &mut Window| {
                        w.dispatch(Action::Overlay(OverlayAction::OpenModalSelect(idx)));
                    }),
            );
        }
        RADIO_GROUP | CHECKBOX_GROUP => {
            for (oi, opt) in field.options.iter().enumerate() {
                let picked = field.values.contains(&opt.value);
                let val = opt.value.clone();
                group = group.child(
                    row()
                        .key(format!("bot-modal/opt/{idx}/{oi}"))
                        .role("button")
                        .label(&opt.label)
                        .focusable(true)
                        .w_full()
                        .px(10.0)
                        .py(6.0)
                        .items_center()
                        .gap(8.0)
                        .radius(6.0)
                        .fill(if picked { look.active } else { look.field })
                        .hover(look.hover)
                        .child(
                            text(if picked { "☑" } else { "☐" })
                                .font(type_::ROW)
                                .color(look.accent),
                        )
                        .child(
                            text(opt.label.clone())
                                .font(type_::ROW)
                                .color(look.text)
                                .grow(1.0),
                        )
                        .on_press(move |w: &mut Window| {
                            w.dispatch(Action::Overlay(OverlayAction::SetModalField {
                                index: idx,
                                value: val.clone(),
                            }));
                        }),
                );
            }
        }
        CHECKBOX => {
            let checked = field.checked;
            group = group.child(small_button(
                look,
                format!("bot-modal/check/{idx}"),
                if checked {
                    "☑ Checked"
                } else {
                    "☐ Unchecked"
                },
                if checked { Kind::Primary } else { Kind::Plain },
                move |w| {
                    w.dispatch(Action::Overlay(OverlayAction::SetModalField {
                        index: idx,
                        value: String::new(),
                    }));
                },
            ));
        }
        FILE_UPLOAD => {
            group = group.child(file_upload(w, idx, field));
        }
        UNSUPPORTED => {
            group = group.child(
                text(tr("Icebreak can't fill this part yet."))
                    .font(type_::SMALL)
                    .color(look.secondary),
            );
        }
        _ => {
            group = group.child(
                text("This field type is not supported yet.")
                    .font(type_::SMALL)
                    .color(look.danger),
            );
        }
    }
    group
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

/// A file upload: the files chosen, each with Remove, and Choose files
/// while there's room for more.
fn file_upload(w: &Window, idx: usize, field: &ModalField) -> El {
    let look = &w.look;
    let saving = w
        .client
        .state()
        .interaction_modal
        .as_ref()
        .is_some_and(InteractionModal::saving);
    let mut files = col().w_full().gap(6.0);
    for (file, path) in field.files.iter().enumerate() {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let mut line = row()
            .w_full()
            .h(36.0)
            .px(10.0)
            .gap(8.0)
            .items_center()
            .radius(6.0)
            .fill(look.field)
            .child(
                text(name)
                    .font(type_::ROW)
                    .color(look.text)
                    .grow(1.0)
                    .truncate(),
            );
        if !saving {
            line = line.child(small_button(
                look,
                format!("bot-modal/file-remove/{idx}/{file}"),
                tr("Remove"),
                Kind::Plain,
                move |w| {
                    w.dispatch(Action::Overlay(OverlayAction::RemoveModalFile {
                        index: idx,
                        file,
                    }));
                },
            ));
        }
        files = files.child(line);
    }
    if field.files.len() < field.max_values {
        let face = row()
            .key(format!("bot-modal/choose-files/{idx}"))
            .role("button")
            .label(tr("Choose files"))
            .focusable(!saving)
            .w_full()
            .h(48.0)
            .gap(8.0)
            .center()
            .radius(8.0)
            .border(1.0, look.line)
            .hover(look.hover)
            .child(text(tr("Choose files")).font(type_::NAME).color(look.text))
            .child(
                text(i18n::fill(tr("Up to {}"), &[&field.max_values]))
                    .font(type_::SMALL)
                    .color(look.secondary),
            );
        files = files.child(if saving {
            face
        } else {
            face.on_press(move |w: &mut Window| w.pick_modal_files(idx))
        });
    }
    files
}

pub trait WindowInteractionModals {
    /// The system's file dialog for a bot form's file upload.
    fn pick_modal_files(&mut self, index: usize);
}

impl WindowInteractionModals for Window {
    fn pick_modal_files(&mut self, index: usize) {
        self.ask(icebreak_rune_kit::dialogs::Ask::ModalFiles(index));
    }
}
