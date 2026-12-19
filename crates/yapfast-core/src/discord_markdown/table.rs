//! GFM tables, which Discord's app doesn't draw: a row of headings, a row of
//! dashes with the columns' alignment, and rows of cells, all between pipes.
//! Past [`MAX_ROWS`] rows or [`MAX_COLUMNS`] columns it's text.

use std::ops::Range;

use super::block::Parser;
use crate::rich::{Align, Inline, Style, Table};

pub const MAX_ROWS: usize = 50;
pub const MAX_COLUMNS: usize = 12;

/// Where a table's cells are.
struct Shape {
    align: Vec<Align>,
    header: Vec<Range<usize>>,
    rows: Vec<Vec<Range<usize>>>,
    /// Where the text after it starts.
    next: usize,
}

impl<'a> Parser<'a> {
    /// Whether a table starts at the line at `at`.
    pub(super) fn is_table(&self, at: usize, end: usize) -> bool {
        self.shape(at, end).is_some()
    }

    /// The table that starts at the line at `at`, and where the text after it
    /// starts.
    pub(super) fn table(&mut self, at: usize, end: usize) -> Option<(Table<'a>, usize)> {
        let shape = self.shape(at, end)?;
        let cell = |parser: &mut Self, range: Range<usize>| {
            let mut inlines: Vec<Inline<'a>> = Vec::new();
            parser.inlines(range, Style::default(), None, &mut inlines);
            inlines
        };
        let header = shape
            .header
            .into_iter()
            .map(|range| cell(self, range))
            .collect();
        let columns = shape.align.len();
        let rows = shape
            .rows
            .into_iter()
            .map(|row| {
                let mut cells: Vec<_> = row.into_iter().map(|range| cell(self, range)).collect();
                cells.resize_with(columns, Vec::new);
                cells
            })
            .collect();
        let table = Table {
            align: shape.align,
            header,
            rows,
        };
        Some((table, shape.next))
    }

    fn shape(&self, at: usize, end: usize) -> Option<Shape> {
        let text = &self.src[..end];
        let line_end = |from: usize| text[from..].find('\n').map_or(end, |found| from + found);
        let first_end = line_end(at);
        if !text[at..first_end].contains('|') || first_end >= end {
            return None;
        }
        let header = self.cells(at, first_end);
        let second = self.after_newline(first_end, end);
        let second_end = line_end(second);
        if header.is_empty()
            || header.len() > MAX_COLUMNS
            || !text[second..second_end].contains('|')
        {
            return None;
        }
        let align = self
            .cells(second, second_end)
            .into_iter()
            .map(|cell| delimiter(&text[cell]))
            .collect::<Option<Vec<_>>>()?;
        if align.len() != header.len() {
            return None;
        }
        let mut rows = Vec::new();
        let mut next = self.after_newline(second_end, end);
        let mut row_start = second_end;
        while row_start < end {
            let start = self.after_newline(row_start, end);
            let row_end = line_end(start);
            let line = &text[start..row_end];
            if line.trim().is_empty() || !line.contains('|') {
                break;
            }
            if rows.len() == MAX_ROWS {
                return None;
            }
            rows.push(self.cells(start, row_end));
            next = self.after_newline(row_end, end);
            row_start = row_end;
        }
        Some(Shape {
            align,
            header,
            rows,
            next,
        })
    }

    /// A row's cells, split at its pipes outside code and not after a
    /// backslash, each without the spaces around it.
    fn cells(&self, start: usize, end: usize) -> Vec<Range<usize>> {
        let line = &self.src[start..end];
        let trimmed = line.trim();
        let from = start + (line.len() - line.trim_start().len());
        let to = from + trimmed.len();
        let bytes = self.src.as_bytes();
        let mut cells = Vec::new();
        let mut cell_start = from + usize::from(trimmed.starts_with('|'));
        let mut i = cell_start;
        while i < to {
            match bytes[i] {
                b'\\' => i += 2,
                b'`' => {
                    i = self
                        .code_span(i, to)
                        .map_or_else(|| i + self.run(i, to, b'`'), |(_, after)| after);
                }
                b'|' => {
                    cells.push(self.trim_cell(cell_start..i));
                    i += 1;
                    cell_start = i;
                }
                _ => i += 1,
            }
        }
        let last = self.trim_cell(cell_start..to.max(cell_start));
        if !(last.is_empty() && trimmed.ends_with('|')) {
            cells.push(last);
        }
        cells
    }

    fn trim_cell(&self, range: Range<usize>) -> Range<usize> {
        let text = &self.src[range.clone()];
        let start = range.start + (text.len() - text.trim_start().len());
        start..(start + text.trim().len())
    }
}

/// A delimiter row's cell: dashes, with a colon at either end for alignment.
fn delimiter(cell: &str) -> Option<Align> {
    let dashes = cell.trim_matches(':');
    if dashes.is_empty() || !dashes.bytes().all(|byte| byte == b'-') {
        return None;
    }
    Some(match (cell.starts_with(':'), cell.ends_with(':')) {
        (true, true) => Align::Center,
        (false, true) => Align::Right,
        _ => Align::Left,
    })
}
