//! Create Event: where it is (a voice channel, a stage, or somewhere else),
//! what it's called and about, and when, typed as a day and a time. The line
//! under them says it in words, as the event will.

use icebreak_app_state::{Action, NewEventDialog, PlaceAction};
use icebreak_model::chat::{EventPlace, NewEvent};
use icebreak_rune_kit::{
    form, icons,
    look::type_,
    segments::{self, Segment},
    times::WindowTimes,
    ui::areas::servers::EventForm,
    widgets::{Kind, button, typed_first},
    window::Window,
};
use icebreak_text::{clock, i18n::tr, moment};
use rune::{El, ScrollSpec, TextEdit, col, row, text, text_input};

use super::frame;

const WIDTH: f32 = 560.0;
/// Two fields go side by side from this width on.
const PAIRED: f32 = 440.0;
const HOUR: u64 = 3_600_000;

/// What the dialog starts with: the next full hour, for two hours.
pub fn blank(dialog: &NewEventDialog, now_ms: u64) -> EventForm {
    let start = (now_ms / HOUR + 1) * HOUR;
    let typed = |ms| {
        let (day, time) = moment::written(ms);
        [TextEdit::new(day), TextEdit::new(time)]
    };
    EventForm {
        elsewhere: dialog.channels.is_empty(),
        channel: 0,
        name: TextEdit::new(""),
        about: TextEdit::new(""),
        place: TextEdit::new(""),
        starts: typed(start),
        ends: typed(start + 2 * HOUR),
    }
}

pub fn event_modal(w: &Window, dialog: &NewEventDialog) -> El {
    let look = &w.look;
    let Some(event) = &w.areas.servers.event else {
        return rune::el();
    };
    let places = [
        Segment::new("new-event/channel", tr("Voice Channel"), !event.elsewhere),
        Segment::new("new-event/elsewhere", tr("Somewhere Else"), event.elsewhere),
    ];
    let mut body = vec![form::note(look, &dialog.name)];
    if !dialog.channels.is_empty() {
        body.push(segments::wide(w, places, |w, at| {
            if let Some(event) = &mut w.areas.servers.event {
                event.elsewhere = at == 1;
            }
        }));
    }
    if event.elsewhere {
        body.push(form::group([
            form::heading(look, tr("Location")),
            input(
                w,
                &event.place,
                "new-event/place",
                tr("Location"),
                tr("Add a location, link, or something"),
                |event| &mut event.place,
            ),
        ]));
    } else {
        body.push(form::group([
            form::heading(look, tr("Channel")),
            channels(w, dialog, event.channel),
        ]));
    }
    body.push(form::group([
        form::heading(look, tr("Event Name")),
        typed_first(
            w,
            input(
                w,
                &event.name,
                "new-event/name",
                tr("Event Name"),
                tr("What's your event?"),
                |event| &mut event.name,
            ),
        ),
    ]));
    let times = [
        when(
            w,
            tr("Starts"),
            "new-event/starts",
            &event.starts,
            |event| &mut event.starts,
        ),
        when(
            w,
            if event.elsewhere {
                tr("Ends")
            } else {
                tr("Ends (optional)")
            },
            "new-event/ends",
            &event.ends,
            |event| &mut event.ends,
        ),
    ];
    body.push(if w.card_width(WIDTH) < PAIRED {
        col().w_full().gap(12.0).children(times)
    } else {
        row().w_full().gap(12.0).children(times)
    });
    let now = clock::now_ms();
    let said = match read(event) {
        Ok((start, end)) => clock::event(
            start / 1000,
            end.map(|end| end / 1000),
            now / 1000,
            w.twelve_hour(),
        ),
        Err(why) => why.to_owned(),
    };
    body.push(form::note(look, &said));
    body.push(form::group([
        form::heading(look, tr("Description")),
        text_input(&event.about, type_::ROW)
            .key("new-event/about")
            .label(tr("Description"))
            .placeholder(
                tr("Tell people a little more about your event."),
                look.faint,
            )
            .color(look.text)
            .w_full()
            .min_h(72.0)
            .padding(12.0)
            .radius(6.0)
            .fill(look.field)
            .on_edit(|w: &mut Window| field(w, |event| &mut event.about)),
    ]));
    if let Some(error) = &dialog.error {
        body.push(form::error(look, error));
    }
    let ready = !dialog.saving && read(event).is_ok();
    let buttons = vec![
        button(
            look,
            "new-event/cancel",
            tr("Cancel"),
            Kind::Plain,
            Some(close),
        ),
        button(
            look,
            "new-event/create",
            tr("Create Event"),
            Kind::Primary,
            ready.then_some(save),
        ),
    ];
    frame(
        w,
        "new-event/",
        WIDTH,
        tr("Create Event"),
        close,
        body,
        buttons,
    )
}

/// A field of the open form. The dialog goes with the form, so the
/// other dialog's field it falls back to is never typed in.
fn field(w: &mut Window, find: fn(&mut EventForm) -> &mut TextEdit) -> &mut TextEdit {
    let servers = &mut w.areas.servers;
    match &mut servers.event {
        Some(event) => find(event),
        None => &mut servers.folder_name,
    }
}

fn input(
    w: &Window,
    edit: &TextEdit,
    key: &str,
    label: &str,
    placeholder: &str,
    find: fn(&mut EventForm) -> &mut TextEdit,
) -> El {
    text_input(edit, type_::ROW)
        .key(key)
        .label(label)
        .placeholder(placeholder, w.look.faint)
        .align_y(rune::Align::Center)
        .color(w.look.text)
        .w_full()
        .h(40.0)
        .px(12.0)
        .radius(6.0)
        .fill(w.look.field)
        .on_edit(move |w: &mut Window| field(w, find))
}

/// A day's field and a time's, side by side under `title`.
fn when(
    w: &Window,
    title: &str,
    key: &str,
    edits: &[TextEdit; 2],
    find: fn(&mut EventForm) -> &mut [TextEdit; 2],
) -> El {
    let look = &w.look;
    let part = |at: usize, label: &str, hint: &str| {
        text_input(&edits[at], type_::ROW)
            .key(format!("{key}/{at}"))
            .label(format!("{title}: {label}"))
            .placeholder(hint, look.faint)
            .align_y(rune::Align::Center)
            .color(look.text)
            .h(40.0)
            .px(12.0)
            .radius(6.0)
            .fill(look.field)
            .on_edit(move |w: &mut Window| {
                let servers = &mut w.areas.servers;
                match &mut servers.event {
                    Some(event) => &mut find(event)[at],
                    None => &mut servers.folder_name,
                }
            })
    };
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .child(form::heading(look, title))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(part(0, tr("Date"), "2027-01-31").grow(1.0).min_w(0.0))
                .child(part(1, tr("Time"), "20:00").w(88.0)),
        )
}

fn channels(w: &Window, dialog: &NewEventDialog, chosen: usize) -> El {
    let look = &w.look;
    let mut list = col()
        .key("new-event/channels")
        .w_full()
        .gap(2.0)
        .max_h(150.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    for (at, (_, name, stage)) in dialog.channels.iter().enumerate() {
        let icon = if *stage { &icons::STAGE } else { &icons::VOICE };
        list = list.child(
            row()
                .key(format!("new-event/channel/{at}"))
                .role("radio")
                .label(name)
                .focusable(true)
                .w_full()
                .h(36.0)
                .px(10.0)
                .gap(8.0)
                .items_center()
                .radius(6.0)
                .fill(if at == chosen {
                    look.active
                } else {
                    look.field
                })
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    if let Some(event) = &mut w.areas.servers.event {
                        event.channel = at;
                    }
                })
                .child(icons::draw(icon, 18.0, look.secondary))
                .child(
                    text(name.clone())
                        .font(type_::ROW)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(icons::radio(look, at == chosen)),
        );
    }
    list
}

/// When the event starts and ends, in Unix milliseconds, or what can't be
/// read. In a channel, an end left empty is none.
fn read(event: &EventForm) -> Result<(u64, Option<u64>), &'static str> {
    let typed = |edits: &[TextEdit; 2]| moment::typed(&edits[0].text, &edits[1].text);
    let start = typed(&event.starts).ok_or(tr(
        "Write the start as a date like 2027-01-31 and a time like 20:00.",
    ))?;
    let blank = event.ends.iter().any(|edit| edit.text.trim().is_empty());
    if blank && !event.elsewhere {
        return Ok((start, None));
    }
    let end = typed(&event.ends).ok_or(tr(
        "Write the end as a date like 2027-01-31 and a time like 20:00.",
    ))?;
    Ok((start, Some(end)))
}

fn close(w: &mut Window) {
    w.dispatch(Action::Place(PlaceAction::CloseNewEvent));
}

fn save(w: &mut Window) {
    let (Some(dialog), Some(event)) = (&w.client.state().new_event, &w.areas.servers.event) else {
        return;
    };
    let Ok((start_ms, end_ms)) = read(event) else {
        return;
    };
    let place = match dialog.channels.get(event.channel) {
        Some((room, _, stage)) if !event.elsewhere => EventPlace::Channel {
            room: room.clone(),
            stage: *stage,
        },
        _ => EventPlace::Elsewhere(event.place.text.clone()),
    };
    let event = NewEvent {
        name: event.name.text.clone(),
        description: event.about.text.clone(),
        place,
        start_ms,
        end_ms,
    };
    w.dispatch(Action::Place(PlaceAction::CreateEvent(Box::new(event))));
}
