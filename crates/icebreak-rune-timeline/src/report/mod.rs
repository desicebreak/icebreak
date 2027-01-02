//! The dialog that reports a message or a server: one page of Discord's menu
//! at a time, with the buttons that walk it. `elements` draws what a page holds.

mod elements;

use icebreak_app_state::{
    Action, ReportAction, ReportDialog, ReportFlow, ReportSending, ReportStage,
};
use icebreak_model::report::{ReportButton, ReportElementKind, ReportNode};
use icebreak_rune_kit::{
    chrome::modal,
    icons,
    look::{rgb, type_},
    widgets::{Kind, button_with},
    window::Window,
};
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

fn send(w: &mut Window, action: ReportAction) {
    w.dispatch(Action::Report(action));
}

pub fn close(w: &mut Window) {
    send(w, ReportAction::Close);
}

/// Escape closes an open dropdown, then the dialog.
pub fn escape(w: &mut Window) {
    if w.areas.messages.report.open.take().is_none() {
        close(w);
    }
}

/// Keeps the current page's text fields and hands what's typed in them to the
/// report. True when the view has something new to show.
pub fn sync(w: &mut Window) -> bool {
    let ui = &mut w.areas.messages.report;
    let Some(report) = &w.client.state().report else {
        if !ui.texts.is_empty() || ui.open.is_some() {
            *ui = Default::default();
        }
        return false;
    };
    if ui.request != report.request {
        *ui = Default::default();
        ui.request = report.request;
    }
    let ReportStage::Walking(flow) = &report.stage else {
        return false;
    };
    let Some(page) = flow.page().filter(|_| flow.sending == ReportSending::No) else {
        return false;
    };
    let mut typed = Vec::new();
    let mut new = false;
    for element in &page.elements {
        let ReportElementKind::FreeText { limit, .. } = element.kind else {
            continue;
        };
        let answer = flow
            .answer(&element.name)
            .first()
            .map_or("", String::as_str);
        new |= ui.text(flow.at(), &element.name).is_none();
        let edit = ui.field(flow.at(), &element.name, answer);
        if edit.text == answer {
            continue;
        }
        if edit.text.chars().count() > limit {
            let kept: String = edit.text.chars().take(limit).collect();
            edit.replace_text(kept);
            new = true;
        }
        if edit.text != answer {
            typed.push((element.name.clone(), edit.text.clone()));
        }
    }
    let changed = new || !typed.is_empty();
    for (element, value) in typed {
        send(w, ReportAction::Set { element, value });
    }
    changed
}

pub fn view(w: &Window, dialog: &ReportDialog) -> El {
    let look = &w.look;
    let cancel = || {
        button_with(
            look,
            "report/cancel",
            tr("Cancel"),
            Kind::Plain,
            true,
            close,
        )
    };
    let (title, body, buttons) = match &dialog.stage {
        ReportStage::Loading => (
            called(dialog).to_owned(),
            vec![modal::words(w, tr("Loading…"))],
            vec![cancel()],
        ),
        ReportStage::Failed(reason) => (
            called(dialog).to_owned(),
            vec![failure(w, reason)],
            vec![cancel(), retry(w)],
        ),
        ReportStage::Walking(flow) => walking(w, dialog, flow),
    };
    // Tall pages scroll between the title and the buttons.
    let height = (w.mobile.layout().height - 220.0).clamp(240.0, 520.0);
    let scroll = col()
        .key("report/scroll")
        .w_full()
        .max_h(height)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(col().w_full().gap(12.0).children(body));
    // A modal rather than `modal::backdrop`, whose backdrop also hears a press
    // on the card outside its controls, which would throw the answers away.
    let card = modal::panel(w, "report/modal", &title, vec![scroll], buttons).modal(true, escape);
    icebreak_rune_kit::motion::layer(
        col()
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .center()
            .fill(rgb(0x000000).alpha(0.55))
            .child(icebreak_rune_kit::motion::dialog(card)),
    )
}

/// The dialog's title until the menu gives its own.
fn called(dialog: &ReportDialog) -> &'static str {
    if dialog.about_server() {
        tr("Report Server")
    } else {
        tr("Report Message")
    }
}

fn failure(w: &Window, reason: &str) -> El {
    text(reason.to_owned())
        .key("report/error")
        .label(reason)
        .font(type_::ROW)
        .color(w.look.danger)
        .wrap()
        .w_full()
}

fn retry(w: &Window) -> El {
    button_with(
        &w.look,
        "report/retry",
        tr("Retry"),
        Kind::Primary,
        true,
        |w| send(w, ReportAction::Retry),
    )
}

/// The title, body and buttons of the page the person is on.
fn walking(w: &Window, dialog: &ReportDialog, flow: &ReportFlow) -> (String, Vec<El>, Vec<El>) {
    let page = flow.page();
    let sent = flow.sending == ReportSending::Sent;
    let title = match page {
        Some(page) if !page.header.is_empty() => page.header.clone(),
        _ if sent => tr("Report sent").to_owned(),
        _ => called(dialog).to_owned(),
    };
    let mut body = Vec::new();
    if let ReportSending::Failed(reason) = &flow.sending {
        body.push(failure(w, reason));
    }
    if let Some(page) = page {
        contents(w, dialog, flow, page, &mut body);
    }
    if let Some(error) = &flow.error {
        body.push(failure(w, error));
    }
    (title, body, buttons(w, flow, page))
}

fn contents(
    w: &Window,
    dialog: &ReportDialog,
    flow: &ReportFlow,
    page: &ReportNode,
    body: &mut Vec<El>,
) {
    let look = &w.look;
    if let Some(subheader) = &page.subheader {
        body.push(modal::words(w, subheader.clone()));
    }
    if let Some(info) = &page.info {
        body.push(modal::words(w, info.clone()));
    }
    for (index, element) in page.elements.iter().enumerate() {
        body.extend(elements::view(w, dialog, flow, index, element));
    }
    if flow.sending != ReportSending::No {
        return;
    }
    let mut choices = col().w_full().gap(2.0);
    for (index, choice) in page.children.iter().enumerate() {
        choices = choices.child(
            row()
                .key(format!("report/choice/{index}"))
                .role("button")
                .label(&choice.name)
                .focusable(true)
                .w_full()
                .min_h(44.0)
                .px(12.0)
                .gap(8.0)
                .items_center()
                .radius(8.0)
                .fill(look.field)
                .hover(look.hover)
                .child(
                    text(choice.name.clone())
                        .font(type_::ROW)
                        .color(look.text)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(icons::draw(&icons::CHEVRON_RIGHT, 16.0, look.secondary))
                .on_press(move |w: &mut Window| send(w, ReportAction::Choose(index))),
        );
    }
    if !page.children.is_empty() {
        body.push(choices);
    }
}

/// Back on the left; Cancel and the page's own button on the right.
fn buttons(w: &Window, flow: &ReportFlow, page: Option<&ReportNode>) -> Vec<El> {
    let look = &w.look;
    let mut buttons = Vec::new();
    if flow.can_go_back() {
        buttons.push(button_with(
            look,
            "report/back",
            tr("Back"),
            Kind::Plain,
            true,
            |w| send(w, ReportAction::Back),
        ));
    }
    buttons.push(el().grow(1.0));
    let own = page.and_then(|page| page.button);
    let closes = matches!(own, Some(ReportButton::Done | ReportButton::Cancel));
    match &flow.sending {
        ReportSending::Failed(_) => {
            buttons.push(plain_close(w, "report/cancel", tr("Cancel")));
            buttons.push(retry(w));
        }
        ReportSending::Sent => buttons.push(button_with(
            look,
            "report/button",
            tr("Done"),
            Kind::Primary,
            true,
            close,
        )),
        sending => {
            if !closes {
                buttons.push(plain_close(w, "report/cancel", tr("Cancel")));
            }
            let label = match own {
                Some(ReportButton::Next(_)) => tr("Next"),
                Some(ReportButton::Submit) if *sending == ReportSending::Sending => tr("Sending…"),
                Some(ReportButton::Submit) => tr("Submit Report"),
                Some(ReportButton::Done) => tr("Done"),
                Some(ReportButton::Cancel) => tr("Cancel"),
                None => return buttons,
            };
            let enabled = closes || (*sending == ReportSending::No && !flow.blocked());
            buttons.push(button_with(
                look,
                "report/button",
                label,
                Kind::Primary,
                enabled,
                |w| send(w, ReportAction::Press),
            ));
        }
    }
    buttons
}

fn plain_close(w: &Window, key: &str, label: &str) -> El {
    button_with(&w.look, key, label, Kind::Plain, true, close)
}
