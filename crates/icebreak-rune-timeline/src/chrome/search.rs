//! Search results' chrome: the count over them, Indexing, the question
//! about bots, and the clear button of the header's field.

use icebreak_app_state::{Action, PlaceAction, Search};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{self, tr};
use rune::{El, col, row, text};

use icebreak_rune_kit::{look::type_, window::Window};

/// The heading over the results: how many, or what it says instead.
pub fn count(search: &Search) -> String {
    match search {
        search if search.loading && search.total == 0 => tr("Searching…").to_owned(),
        search if search.total == 0 => tr("No Results").to_owned(),
        search => i18n::trn("{n} Result", "{n} Results", search.total as usize),
    }
}

/// Discord's `Indexing` link, which says how far indexing has come.
pub fn indexing(w: &Window, search: &Search) -> Option<El> {
    if !(search.indexing_older && !search.loading) {
        return None;
    }
    Some(
        text(tr("Indexing"))
            .key("search/indexing")
            .font(type_::SMALL)
            .color(w.look.accent)
            .help(format!(
                "{} results indexed so far. We’re still indexing older messages.",
                search.total
            )),
    )
}

/// Whether the page of results is mostly bots', and the search doesn't
/// name an author type.
fn bots_mostly(search: &Search) -> bool {
    let bots = search.results.iter().filter(|hit| hit.message.bot).count();
    search.page == 0
        && search.results.len() >= 10
        && bots * 4 >= search.results.len() * 3
        && !search.query.to_lowercase().contains("authortype:")
}

/// The question about filtering bots out, with the filter to add.
pub fn bots(w: &Window, search: &Search) -> Option<El> {
    if !bots_mostly(search) {
        return None;
    }
    let look = &w.look;
    let query = format!("{} authorType: user", search.query.trim());
    Some(
        col()
            .key("search/bots")
            .w_full()
            .padding(12.0)
            .gap(2.0)
            .radius(8.0)
            .fill(look.chat)
            .child(
                text(tr("Want to filter out search results from bots?"))
                    .font(type_::ROW)
                    .color(look.text)
                    .wrap(),
            )
            .child(
                row()
                    .key("search/bots-add")
                    .role("button")
                    .label("authorType: user")
                    .focusable(true)
                    .on_press(move |w: &mut Window| {
                        w.search_input.replace_text(query.clone());
                        w.dispatch(Action::Place(PlaceAction::Search(query.clone())));
                    })
                    .child(
                        text(tr("Try adding authorType: user to your search."))
                            .font(type_::SMALL)
                            .color(look.accent),
                    ),
            ),
    )
}

/// The header field's clear button.
pub fn clear(w: &Window) -> El {
    let look = &w.look;
    row()
        .key("search/clear")
        .role("button")
        .label(tr("Clear search"))
        .help(tr("Clear search"))
        .focusable(true)
        .size(26.0, 26.0)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .child(rune::icon(&icons::X, 16.0).color(look.secondary))
        .on_press(|w: &mut Window| {
            w.search_input.replace_text(String::new());
            w.dispatch(Action::Place(PlaceAction::Search(String::new())));
        })
}

/// Discord's Filters button over the results, with how many the search
/// has.
pub fn filters(w: &Window, search: &Search) -> El {
    let look = &w.look;
    let set = crate::search_filters::parse(&search.query, w.client.state()).filters();
    let label = if set == 0 {
        tr("Filters").to_owned()
    } else {
        i18n::fill(tr("Filters ({})"), &[&set])
    };
    row()
        .key("search/filters-open")
        .role("button")
        .label(label.as_str())
        .focusable(true)
        .px(8.0)
        .h(26.0)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .child(text(label).font(type_::SMALL).color(look.secondary))
        .on_press(crate::search_filters::open_dialog)
}
