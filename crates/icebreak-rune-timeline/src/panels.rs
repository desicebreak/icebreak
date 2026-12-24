//! The pins popover (`AppState::pins`) and Search
//! Results (`AppState::search`).

use icebreak_app_state::{Action, Pins, PlaceAction, SEARCH_PAGE, SEARCH_PAGES, Search};
use icebreak_model::chat::{ChatMessage, SearchSort};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_text::i18n::tr;
use rune::{Align, El, ScrollSpec, Side, col, el, row, text};

use icebreak_rune_kit::{icons, look::type_, times::WindowTimes, window::Window};
use icebreak_rune_kit::{
    markdown,
    widgets::{Kind, button, line, small_button},
};

const WIDTH: f32 = 420.0;
/// Leave room for the default navigation and at least 320 px of chat when possible.
const NAV_AND_CHAT: f32 = 376.0 + 320.0;

pub fn pins(w: &Window, pins: &Pins) -> El {
    let look = &w.look;
    let state = w.client.state();
    let direct = state.selected_room().is_some_and(|r| r.direct);
    let mut body = col().w_full().padding(12.0).gap(8.0);
    match &pins.messages {
        None => {
            body = body.child(
                text(tr("Loading pinned messages..."))
                    .font(type_::ROW)
                    .color(look.muted),
            );
        }
        Some(Err(error)) => {
            body = body.child(text(error).font(type_::ROW).color(look.danger).wrap());
        }
        Some(Ok(list)) if list.is_empty() => {
            let empty = if direct {
                tr("This conversation doesn't have any pinned messages... yet.")
            } else {
                tr("This channel doesn't have any pinned messages... yet.")
            };
            body = col()
                .w_full()
                .child(
                    col()
                        .w_full()
                        .h(228.0)
                        .center()
                        .gap(30.0)
                        .child(icons::draw(&icons::PIN, 96.0, look.secondary))
                        .child(
                            icebreak_rune_kit::widgets::centered(empty, type_::MENU, look.text)
                                .max_w(220.0),
                        ),
                )
                .child(icebreak_rune_kit::chrome::dialogs::pin_tip(w));
        }
        Some(Ok(list)) => {
            for message in list {
                body = body.child(pin_card(w, message));
            }
        }
    }
    let card = col()
        .key("pins")
        .w(w.side(WIDTH))
        .min_h(0.0)
        .fill(look.raised)
        .child(
            row()
                .w_full()
                .h(56.0)
                .px(12.0)
                .items_center()
                .gap(8.0)
                .children(w.back_lead())
                .child(icons::draw(&icons::PIN, 24.0, look.secondary))
                .child(
                    text(tr("Pinned Messages"))
                        .font(rune::TextStyle::new(18.0, 600.0))
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                ),
        )
        .child(line(look))
        .child(
            col()
                .key("pins/scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        );
    if w.compact() {
        return card.h_full();
    }
    let layout = w.mobile.layout();
    let height = (layout.height - w.areas.titlebar.height.get() - 64.0).clamp(0.0, 386.0);
    let card = card
        .h(height)
        .radius(8.0)
        .clip_rounded(8.0)
        .border(1.0, look.line);
    let card = if state
        .selected_room()
        .is_some_and(super::header::offers_pins)
        && !w.plugin_hides(icebreak_rune_plugins_ui::look::Part::Header)
    {
        card.anchored_fit("pins/toggle", Side::Bottom, Align::End, 8.0)
    } else {
        card.absolute((layout.width - WIDTH - 8.0).max(0.0), 8.0)
    };
    card.modal(true, |w: &mut Window| w.dispatch(Action::ShowPins(false)))
}

fn pin_card(w: &Window, message: &ChatMessage) -> El {
    let look = &w.look;
    let jump_id = message.item.clone();
    let mut controls = row().gap(6.0).child(small_button(
        look,
        format!("pin-jump/{}", message.item),
        tr("Jump"),
        Kind::Plain,
        move |w| {
            w.dispatch(Action::ShowPins(false));
            w.dispatch(Action::Jump(jump_id.clone()));
        },
    ));
    if message.can_pin {
        let unpin_id = message.item.clone();
        controls = controls.child(small_button(
            look,
            format!("pin-unpin/{}", message.item),
            tr("Unpin"),
            Kind::Plain,
            move |w| w.dispatch(Action::PinMessage(unpin_id.clone())),
        ));
    }
    let mut card = col()
        .key(format!("pin/{}", message.item))
        .w_full()
        .padding(10.0)
        .gap(6.0)
        .radius(8.0)
        .fill(look.chat)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(icebreak_rune_kit::widgets::avatar(
                    w,
                    message.avatar.as_deref(),
                    &message.author,
                    32.0,
                    None,
                    look.chat,
                ))
                .child(
                    text(&message.author)
                        .font(type_::NAME)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(
                    text(w.sent_time(message))
                        .font(type_::SMALL)
                        .color(look.muted),
                )
                .child(controls),
        );
    if !message.body.is_empty() {
        card = card.child(markdown::field(
            w,
            format!("pin-body/{}", message.item),
            &message.body,
        ));
    }
    if let Some(poll) = &message.poll {
        card = card.child(icebreak_rune_kit::poll::found_view(w, message, poll));
    }
    card
}

pub fn search(w: &Window, search: &Search) -> El {
    let look = &w.look;
    let state = w.client.state();
    let sort_btn = |key: &str, label: &'static str, sort: SearchSort| {
        let active = search.sort == sort;
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .px(8.0)
            .h(26.0)
            .center()
            .radius(6.0)
            .fill(if active { look.active } else { look.sidebar })
            .hover(look.hover)
            .child(text(label).font(type_::SMALL).color(if active {
                look.text
            } else {
                look.secondary
            }))
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::SearchSort(sort)));
            })
    };
    let sorts = row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(4.0)
        .items_center()
        .child(sort_btn("search/sort-new", "Newest", SearchSort::Newest))
        .child(sort_btn("search/sort-old", "Oldest", SearchSort::Oldest))
        .child(sort_btn(
            "search/sort-rel",
            "Most Relevant",
            SearchSort::Relevant,
        ))
        .child(el().grow(1.0))
        .child(super::chrome::search::filters(w, search));

    let mut body = col().w_full().padding(12.0).gap(8.0);
    if search.loading || search.indexing {
        body = body.child(text(tr("Searching...")).font(type_::ROW).color(look.muted));
    } else if let Some(error) = &search.error {
        body = body.child(text(error).font(type_::ROW).color(look.danger).wrap());
    } else if search.results.is_empty() {
        body = body.child(
            text(tr(
                "We searched far and wide. Unfortunately, no results were found.",
            ))
            .font(type_::ROW)
            .color(look.muted)
            .wrap(),
        );
    } else {
        body = body.child(
            text(super::chrome::search::count(search))
                .font(type_::HEADING)
                .color(look.muted),
        );
        if let Some(indexing) = super::chrome::search::indexing(w, search) {
            body = body.child(indexing);
        }
        if let Some(bots) = super::chrome::search::bots(w, search) {
            body = body.child(bots);
        }
        let room_names = search
            .results
            .iter()
            .any(|hit| hit.thread.is_none())
            .then(|| {
                state
                    .rooms
                    .iter()
                    .map(|r| (r.id.as_str(), r.name.as_str()))
                    .collect::<std::collections::HashMap<&str, &str>>()
            });
        for hit in &search.results {
            let room_name = hit
                .thread
                .as_ref()
                .map(|(name, _)| name.as_str())
                .or_else(|| {
                    room_names
                        .as_ref()
                        .and_then(|map| map.get(hit.room.as_str()).copied())
                })
                .unwrap_or("");
            let room = hit.room.clone();
            let item = hit.message.item.clone();
            let mut card = col()
                .key(format!("search-hit/{}", hit.message.item))
                .w_full()
                .padding(10.0)
                .gap(4.0)
                .radius(8.0)
                .fill(look.chat);
            if !room_name.is_empty() {
                card = card.child(
                    text(format!("#{room_name}"))
                        .font(type_::SMALL)
                        .color(look.muted)
                        .truncate(),
                );
            }
            card = card.child(
                row()
                    .w_full()
                    .items_center()
                    .gap(6.0)
                    .child(
                        text(&hit.message.author)
                            .font(type_::NAME)
                            .color(look.text)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(small_button(
                        look,
                        format!("search-jump/{}", hit.message.item),
                        tr("Jump"),
                        Kind::Plain,
                        move |w| {
                            w.dispatch(Action::JumpInRoom {
                                room: room.clone(),
                                item: item.clone(),
                            });
                        },
                    )),
            );
            if !hit.message.body.is_empty() {
                card = card.child(markdown::field(
                    w,
                    format!("search-body/{}", hit.message.item),
                    &hit.message.body,
                ));
            }
            if let Some(poll) = &hit.message.poll {
                card = card.child(icebreak_rune_kit::poll::found_view(w, &hit.message, poll));
            }
            body = body.child(card);
        }
        let pages = search.total.div_ceil(SEARCH_PAGE).min(SEARCH_PAGES);
        if pages > 1 {
            let prev = search.page.checked_sub(1);
            let next = (search.page + 1 < pages).then_some(search.page + 1);
            let mut pager = row().w_full().gap(8.0).items_center();
            if let Some(p) = prev {
                pager = pager.child(small_button(
                    look,
                    "search/prev",
                    tr("Previous"),
                    Kind::Plain,
                    move |w| w.dispatch(Action::Place(PlaceAction::SearchPage(p))),
                ));
            }
            pager = pager
                .child(el().grow(1.0))
                .child(
                    text(format!("{} / {pages}", search.page + 1))
                        .font(type_::SMALL)
                        .color(look.muted),
                )
                .child(el().grow(1.0));
            if let Some(n) = next {
                pager = pager.child(small_button(
                    look,
                    "search/next",
                    tr("Next"),
                    Kind::Plain,
                    move |w| w.dispatch(Action::Place(PlaceAction::SearchPage(n))),
                ));
            }
            body = body.child(pager);
        }
    }

    col()
        .key("search")
        .w(w.side((w.mobile.layout().width - NAV_AND_CHAT).clamp(240.0, WIDTH)))
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .child(
            row()
                .w_full()
                .h(48.0)
                .px(12.0)
                .items_center()
                .children(w.back_lead())
                .child(
                    text(tr("Search Results"))
                        .font(type_::TITLE)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(
                    button(
                        look,
                        "search/close",
                        tr("Close"),
                        Kind::Plain,
                        Some(|w| {
                            w.search_input.replace_text(String::new());
                            w.dispatch(Action::Place(PlaceAction::Search(String::new())));
                        }),
                    )
                    .help(tr("Close search")),
                ),
        )
        .child(line(look))
        .child(sorts)
        .child(line(look))
        .child(
            col()
                .key("search/scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
}
