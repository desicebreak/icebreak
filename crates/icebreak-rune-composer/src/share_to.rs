//! "Share to": where what another app shared into Icebreak goes
//! (`icebreak-rune-kit`'s `incoming`). Choosing a conversation opens it with
//! the text and files in its composer, for the person to send. Before
//! sign-in a line over the sign-in screen says it waits.

use icebreak_model::chat::ChatRoom;
use icebreak_rune_kit::widgets::{Kind, button, line};
use icebreak_rune_kit::{icons, incoming::Waiting, look::type_, window::Window};
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, el, row, text, text_input};

/// The sign-in screen, under the line that something shared waits for it.
pub fn over_sign_in(w: &Window, screen: El) -> El {
    if !w.choosing_a_destination() {
        return screen;
    }
    let look = &w.look;
    let [top, ..] = w.mobile.layout().inset;
    let note = col()
        .key("share/signed-out")
        .w_full()
        .pt(top + 8.0)
        .px(12.0)
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(10.0)
                .gap(10.0)
                .items_center()
                .radius(8.0)
                .fill(look.raised)
                .border(1.0, look.line)
                .child(icons::draw(&icons::SHARE, 20.0, look.secondary))
                .child(
                    col().grow(1.0).min_w(0.0).child(
                        text(tr("Sign in, then choose where to send what you shared."))
                            .font(type_::SMALL)
                            .color(look.text)
                            .wrap(),
                    ),
                ),
        );
    col()
        .w_full()
        .h_full()
        .fill(look.rail)
        .child(note)
        .child(el().w_full().grow(1.0).min_h(0.0).child(screen))
}

/// The page over the window that asks where the share goes.
pub fn view(w: &Window, waiting: &Waiting) -> El {
    let look = &w.look;
    let state = w.client.state();
    let places = state.share_places(&w.incoming.search.text, waiting.file_count > 0);

    let mut list = col().key("share/places").w_full().gap(4.0);
    if places.is_empty() {
        list = list.child(
            text(tr("No conversations match."))
                .font(type_::ROW)
                .color(look.muted)
                .padding(8.0),
        );
    }
    for room in places {
        list = list.child(place(w, room));
    }

    let mut modal = col()
        .key("share")
        .w(w.card_width(460.0))
        // A height of its own, which the places fill and scroll in.
        .h(w.card_height(600.0))
        .padding(16.0)
        .gap(10.0)
        .radius(12.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(text(tr("Share to")).font(type_::TITLE).color(look.text))
        .child(
            text(tr("Nothing is sent until you send it."))
                .font(type_::SMALL)
                .color(look.secondary)
                .wrap(),
        );
    if let Some(summary) = summary(waiting) {
        modal = modal.child(
            row()
                .key("share/summary")
                .w_full()
                .padding(8.0)
                .radius(6.0)
                .fill(look.chat)
                .child(
                    text(summary)
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .truncate(),
                ),
        );
    }
    modal = modal
        .child(
            text_input(&w.incoming.search, type_::ROW)
                .key("share/search")
                .label(tr("Search"))
                .placeholder(tr("Search"), look.faint)
                .w_full()
                .padding(8.0)
                .fill(look.field)
                .radius(6.0)
                .color(look.text)
                .on_edit(|w: &mut Window| &mut w.incoming.search),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(line(look))
        .child(row().w_full().child(button(
            look,
            "share/cancel",
            tr("Cancel"),
            Kind::Plain,
            Some(|w| {
                w.cancel_share();
            }),
        )));

    icebreak_rune_kit::motion::layer(
        col()
            .key("share/backdrop")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(look.rail.alpha(0.75))
            .center()
            // Keeps a press beside the card from reaching what is under it.
            .on_press(|_: &mut Window| {})
            .child(icebreak_rune_kit::motion::dialog(w.clear(modal))),
    )
}

/// What waits: the start of the text, or the files' names.
fn summary(waiting: &Waiting) -> Option<String> {
    match &waiting.files {
        None => Some(tr("Copying files…").to_owned()),
        Some(files) if !files.is_empty() => Some(
            files
                .iter()
                .filter_map(|path| path.file_name())
                .map(|name| name.to_string_lossy())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        Some(_) => {
            let first = waiting.text.lines().next().unwrap_or_default();
            (!first.is_empty()).then(|| first.chars().take(200).collect())
        }
    }
}

fn place(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let id = room.id.clone();
    let prefix = if room.direct { "@" } else { "#" };
    let detail = w
        .client
        .state()
        .servers
        .iter()
        .find(|server| !room.direct && server.channels.contains(&room.id))
        .map_or_else(
            || {
                if room.direct {
                    tr("Direct message")
                } else {
                    tr("Channel")
                }
            },
            |server| server.name.as_str(),
        );
    row()
        .key(format!("share/place/{}", room.id))
        .role("button")
        .label(&room.name)
        .focusable(true)
        .w_full()
        .min_h(w.tap(36.0))
        .px(10.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .fill(look.raised)
        .hover(look.hover)
        .on_press(move |w: &mut Window| w.share_into(id.clone()))
        .child(text(prefix).font(type_::NAME).color(look.muted))
        .child(
            text(&room.name)
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(text(detail).font(type_::SMALL).color(look.muted).truncate())
}
