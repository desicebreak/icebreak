//! The search box's popout and the Filters dialog: open, act and close.
use icebreak_model::capability::Capability;

use icebreak_rune_timeline::search_filters::WindowSearchFilters;
use rune::{Key, KeyEvent, Mods, Runtime};

use std::sync::Arc;

use super::{press, preview as preview_runtime, settled};
use crate::window::Window;
use icebreak_rune_timeline::search_filters::Event;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
}

/// The preview, in a room that can be searched.
fn preview() -> Runtime<Window> {
    let mut runtime = preview_runtime();
    {
        let state = &mut runtime.state.client.app.state;
        let room_id = state.selected.clone().expect("open room");
        if let Some(room) = state.rooms.iter_mut().find(|room| room.id == room_id) {
            Arc::make_mut(room).capabilities.insert(Capability::Search);
        }
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime
}

fn type_text(runtime: &mut Runtime<Window>, words: &str) {
    for letter in words.chars() {
        runtime.key(KeyEvent {
            key: Key::Text(letter.to_string()),
            mods: Mods::default(),
        });
        runtime.frame(1.0 / 60.0);
    }
}

fn key(runtime: &mut Runtime<Window>, key: Key) {
    runtime.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

/// The last popout row's key: More filters, with the box empty.
fn more_filters(runtime: &Runtime<Window>) -> String {
    let mut last = None;
    for index in 0..12 {
        let key = format!("search/popout/{index}");
        if runtime.find(&key).is_some() {
            last = Some(key);
        }
    }
    last.expect("the popout has rows")
}

fn open_dialog(runtime: &mut Runtime<Window>) {
    press(runtime, "search/input");
    settled(runtime, "search/popout");
    let more = more_filters(runtime);
    press(runtime, &more);
    assert!(runtime.find("search/filters").is_some(), "the dialog opens");
    assert!(
        runtime.find("search/popout").is_none(),
        "the popout steps aside"
    );
}

#[test]
fn the_box_opens_a_popout_of_filters_and_escape_closes_it() {
    let mut runtime = preview();
    assert!(runtime.find("search/popout").is_none());
    press(&mut runtime, "search/input");
    settled(&mut runtime, "search/popout");
    assert!(runtime.find("search/popout/0").is_some());
    let bounds = |key: &str| {
        runtime
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    let [x, y, width, _] = bounds("search/popout");
    let [left, top, w, h] = bounds("search/input");
    assert_eq!(width, 356.0);
    assert_eq!(x + width, left + w - 4.0);
    assert_eq!(y, top + h + 8.0);
    key(&mut runtime, Key::Escape);
    assert!(runtime.find("search/popout").is_none());
}

#[test]
fn a_filter_row_writes_its_key_in_the_box() {
    let mut runtime = preview();
    press(&mut runtime, "search/input");
    settled(&mut runtime, "search/popout/0");
    press(&mut runtime, "search/popout/0");
    assert_eq!(runtime.state.search_input.text, "from: ");
}

#[test]
fn has_answers_list_the_kinds_and_a_click_searches() {
    let mut runtime = preview();
    press(&mut runtime, "search/input");
    type_text(&mut runtime, "has:");
    settled(&mut runtime, "search/popout/0");
    press(&mut runtime, "search/popout/0");
    assert!(runtime.state.search_input.text.starts_with("has: "));
    assert!(
        runtime.state.client.state().search.is_some(),
        "an answer searches at once"
    );
}

#[test]
fn the_dialog_writes_its_filters_back_into_the_box() {
    let mut runtime = preview();
    open_dialog(&mut runtime);
    // Nothing changed yet: Apply Filters waits.
    press(&mut runtime, "search/filters/has");
    press(&mut runtime, "search/filters/has/option/0");
    assert_eq!(
        runtime
            .state
            .areas
            .search
            .filters
            .as_ref()
            .map(|f| f.has.len()),
        Some(1)
    );
    // Below the fold of the fields: reached by their events.
    runtime.state.filters_event(Event::Pinned(0));
    runtime.state.filters_event(Event::AddDate);
    settle(&mut runtime);
    assert!(runtime.find("search/filters/date/0/remove").is_some());
    press(&mut runtime, "search/filters/apply");
    assert!(runtime.find("search/filters").is_none(), "Apply closes it");
    let text = runtime.state.search_input.text.clone();
    assert!(text.starts_with("has: image before: "), "{text}");
    assert!(text.ends_with("pinned: true"), "{text}");
}

#[test]
fn clear_filters_empties_the_fields_and_cancel_closes() {
    let mut runtime = preview();
    runtime.state.search_input.replace_text("from: bob plan");
    open_dialog(&mut runtime);
    let filters = runtime.state.areas.search.filters.as_ref().expect("open");
    assert_eq!(filters.from.len(), 1);
    press(&mut runtime, "search/filters/clear");
    let filters = runtime.state.areas.search.filters.as_ref().expect("open");
    assert_eq!(filters.from.len(), 0);
    press(&mut runtime, "search/filters/cancel");
    assert!(runtime.find("search/filters").is_none());
}

#[test]
fn a_filter_past_the_longest_search_asks_to_go_back() {
    let mut runtime = preview();
    runtime.state.search_input.replace_text("w".repeat(508));
    open_dialog(&mut runtime);
    press(&mut runtime, "search/filters/has");
    press(&mut runtime, "search/filters/has/option/0");
    assert!(runtime.find("search/filters/long").is_some());
    press(&mut runtime, "search/filters/back");
    assert!(runtime.find("search/filters/long").is_none());
    assert_eq!(
        runtime
            .state
            .areas
            .search
            .filters
            .as_ref()
            .map(|f| f.has.len()),
        Some(0),
        "the filter wasn't added"
    );
}

#[test]
fn the_results_filters_button_opens_the_dialog_on_the_search() {
    use icebreak_app_state::Search;
    use icebreak_model::chat::SearchSort;
    let mut runtime = preview();
    let place = runtime
        .state
        .client
        .state()
        .search_place()
        .expect("search place");
    runtime.state.client.app.state.search = Some(Search {
        place,
        query: "has: link hello".into(),
        sort: SearchSort::Newest,
        words: "hello".into(),
        total: 0,
        page: 0,
        results: Vec::new(),
        loading: false,
        indexing: false,
        indexing_older: false,
        show_hidden: false,
        error: None,
    });
    runtime.state.search_input.replace_text("has: link hello");
    settle(&mut runtime);
    press(&mut runtime, "search/filters-open");
    let filters = runtime.state.areas.search.filters.as_ref().expect("open");
    assert_eq!(filters.has, ["link"]);
    press(&mut runtime, "search/filters/close");
    assert!(runtime.find("search/filters").is_none());
}

#[test]
fn the_search_action_stays_inside_the_box_when_typing_and_clearing() {
    let mut rt = preview();
    let input = settled(&mut rt, "search/input");
    let action = settled(&mut rt, "search/magnifier");
    press(&mut rt, "search/magnifier");
    settled(&mut rt, "search/popout");
    press(&mut rt, "search/popout/0");
    assert!(!rt.state.search_input.text.is_empty());
    assert_eq!(settled(&mut rt, "search/clear"), action);
    assert_eq!(rt.find("search/input"), Some(input));
    press(&mut rt, "search/clear");
    assert!(rt.state.search_input.text.is_empty());
    assert_eq!(settled(&mut rt, "search/magnifier"), action);
    assert_eq!(rt.find("search/input"), Some(input));
}
