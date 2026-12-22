//! The side panel form for starting a thread (`AppState::new_thread`): its
//! name, whether it's private, the first message and the files with it.

use icebreak_rune_kit::icons;
use icebreak_rune_kit::threads::WindowThreads;
use std::rc::Rc;

use icebreak_app_state::{Action, NewThread, PickerAction};
use icebreak_text::i18n::tr;
use rune::{Align, El, col, row, text, text_input};

use icebreak_rune_kit::{
    form,
    leave_ask::leave_question,
    uploads,
    uploads::Place,
    widgets::{Kind, button, line, small_button},
};
use icebreak_rune_kit::{look::type_, window::Window};

const PANEL_WIDTH: f32 = 340.0;

/// The panel beside the channel, over which the leave question is laid when
/// closing would discard what was written.
pub fn new_thread_panel(w: &Window, form: &NewThread) -> El {
    let look = &w.look;
    let header = row()
        .w_full()
        .h(48.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .children(w.back_lead())
        .child(
            text(tr("New Thread"))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(icons::icon_button(
            look,
            "new-thread/close",
            &icons::X,
            tr("Close"),
            Kind::Plain,
            |w| w.dispatch(Action::Picker(PickerAction::CloseNewThread)),
        ));

    let name_placeholder = if form.default_name.is_empty() {
        tr("New Thread")
    } else {
        form.default_name.as_str()
    };
    let heading = if form.message.is_some() {
        tr("THREAD NAME (OPTIONAL)")
    } else {
        tr("THREAD NAME")
    };

    let mut content = col()
        .w_full()
        .grow(1.0)
        .padding(12.0)
        .gap(10.0)
        .child(form::heading(look, heading))
        .child(
            text_input(&w.threads_ui.new_name, type_::ROW)
                .key("new-thread/name")
                .label(heading)
                .placeholder(name_placeholder, look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(36.0)
                .px(10.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.threads_ui.new_name),
        );

    if form.can_private {
        let words = if form.private {
            tr(
                "Only people you invite and moderators can see. You can invite new people by @mentioning them.",
            )
        } else {
            tr("Only people you invite and moderators can see")
        };
        let next = !form.private;
        content = content.child(form::switch(
            look,
            "new-thread/private",
            tr("Private Thread"),
            Some(words),
            form.private,
            (!form.only_private && !form.starting).then(|| {
                Rc::new(move || Action::Picker(PickerAction::SetThreadPrivate(next))) as form::Press
            }),
        ));
    }

    content = content.child(
        w.message_field(
            text_input(&w.threads_ui.new_body, type_::ROW)
                .key("new-thread/body")
                .label(tr("Enter a message to start the conversation!"))
                .placeholder(tr("Enter a message to start the conversation!"), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .px(10.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.threads_ui.new_body)
                .on_input_paste(|w: &mut Window, content, _| {
                    icebreak_rune_kit::clipboard::mask_paste(&mut w.threads_ui.new_body, content)
                })
                .on_submit(|w: &mut Window, _| {
                    w.sync_threads();
                    w.dispatch(Action::Picker(PickerAction::CreateThread));
                }),
            40.0,
        ),
    );

    if let Some(tray) = uploads::first_tray(w) {
        content = content.child(tray);
    }
    if w.client.state().can_attach_first() {
        content = content.child(small_button(
            look,
            "new-thread/attach",
            tr("Attach files"),
            Kind::Plain,
            |w| w.attach_files(Place::First),
        ));
    }

    if let Some(error) = &form.error {
        content = content.child(form::error(look, error));
    }

    let footer = row()
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .justify_end()
        .child(button(
            look,
            "new-thread/cancel",
            tr("Cancel"),
            Kind::Plain,
            Some(|w| w.dispatch(Action::Picker(PickerAction::CloseNewThread))),
        ))
        .child(button(
            look,
            "new-thread/submit",
            if form.starting {
                tr("Creating...")
            } else {
                tr("Create Thread")
            },
            Kind::Primary,
            (!form.starting).then_some(|w: &mut Window| {
                w.sync_threads();
                w.dispatch(Action::Picker(PickerAction::CreateThread));
            }),
        ));

    let mut panel = col()
        .key("new-thread/panel")
        .w(w.side(PANEL_WIDTH))
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .on_drop_hover(|w: &mut Window, over, _| {
            w.set_drop_hover(Place::First, over);
        })
        .on_drop_files(|w: &mut Window, paths, _| {
            w.stage_dropped(Place::First, paths);
        })
        .child(header)
        .child(line(look))
        .child(content)
        .child(line(look))
        .child(footer);
    if form.leaving {
        panel = panel.child(leave_question(
            w,
            "new-thread",
            |w| w.dispatch(Action::Picker(PickerAction::StayInNewThread)),
            |w| w.dispatch(Action::Picker(PickerAction::LeaveNewThread)),
        ));
    }
    panel
}
