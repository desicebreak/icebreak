//! What a wide profile lists, spread over columns.

use rune::{El, col, el, row};

/// Rows alike in height, side by side and read across.
pub(super) fn grid(cells: Vec<El>, columns: usize) -> El {
    let mut list = col().w_full().gap(2.0);
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        let mut line = row().w_full().gap(8.0);
        for _ in 0..columns {
            let cell = el().grow(1.0).flex_basis(0.0).min_w(0.0);
            line = line.child(cell.children(cells.next()));
        }
        list = list.child(line);
    }
    list
}

/// Cards of their own heights, dealt to columns so a short one leaves no gap.
pub(super) fn deal(cards: Vec<El>, columns: usize) -> El {
    let columns = columns.min(cards.len()).max(1);
    let mut piles: Vec<Vec<El>> = (0..columns).map(|_| Vec::new()).collect();
    for (at, card) in cards.into_iter().enumerate() {
        piles[at % columns].push(card);
    }
    row()
        .w_full()
        .gap(8.0)
        .items_start()
        .children(piles.into_iter().map(|pile| {
            col()
                .grow(1.0)
                .flex_basis(0.0)
                .min_w(0.0)
                .gap(8.0)
                .children(pile)
        }))
}
