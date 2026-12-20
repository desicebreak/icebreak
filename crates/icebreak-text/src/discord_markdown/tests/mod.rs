//! Discord's Markdown as Icebreak reads it, written as the text it is and
//! what it comes to: see [`show`] for how.

#![allow(
    clippy::format_push_string,
    reason = "a test helper that writes small strings"
)]

use std::fmt::Write as _;

use super::{Options, parse};
use crate::rich::{Block, Inline, Item, Kind, Mark, Marker, RichText, Style};

mod blocks;
mod corpus;
mod inline;
mod tags;

const ALL: Options = Options {
    spoilers: true,
    tags: true,
    extras: true,
};

const DISCORD: Options = Options {
    extras: false,
    ..ALL
};

/// `src` as text with its styles marked as `<b>`, `<i>`, `<u>` and `<s>`,
/// spoilers as `<sp1>`, links as `<a:address>` (`<a!:address>` when
/// masked), code as `<c>`, line breaks as `↵`, tags as `{tag}` and marks as
/// `{mark}`. A block is kind-first: `h1:`, `sub:`, `li0•:` and `li12.:` for a
/// list item at depth 0 and the numbers 1 and 2, `[ ]` and `[x]` for a task,
/// `q` in front for a quote, `code(lang)`, and `table`. Blocks are apart by ` | `.
pub(super) fn show(src: &str) -> String {
    show_with(src, &[], ALL)
}

pub(super) fn show_with(src: &str, marks: &[Mark], options: Options) -> String {
    let rich = parse(src, marks, options);
    rich.blocks
        .iter()
        .map(|block| block_text(&rich, block, src))
        .collect::<Vec<_>>()
        .join(" | ")
}

/// What `src` says without its block syntax: its blocks' texts apart by ` | `.
pub(super) fn discord(src: &str) -> String {
    show_with(src, &[], DISCORD)
}

fn block_text(rich: &RichText<'_>, block: &Block<'_>, src: &str) -> String {
    let quote = if block.quoted { "q " } else { "" };
    let body = || inlines(rich, &block.inlines, src);
    let text = match &block.kind {
        Kind::Paragraph => body(),
        Kind::Heading(level) => format!("h{level}:{}", body()),
        Kind::Subtext => format!("sub:{}", body()),
        Kind::Item {
            depth,
            marker,
            task,
        } => {
            let marker = match marker {
                Marker::Bullet => "•".to_owned(),
                Marker::Number(number) => format!("{number}."),
            };
            let task = match task {
                Some(true) => "[x]",
                Some(false) => "[ ]",
                None => "",
            };
            format!("li{depth}{marker}:{task}{}", body())
        }
        Kind::Code { lang, text, .. } => format!("code({})[{text}]", lang.unwrap_or("")),
        Kind::Table(table) => {
            let row = |cells: &[Vec<Inline<'_>>]| {
                cells
                    .iter()
                    .map(|cell| inlines(rich, cell, src))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let mut rows = vec![row(&table.header)];
            rows.extend(table.rows.iter().map(|cells| row(cells)));
            format!("table[{:?}; {}]", table.align, rows.join("; "))
        }
    };
    format!("{quote}{text}")
}

fn inlines(rich: &RichText<'_>, inlines: &[Inline<'_>], src: &str) -> String {
    let mut out = String::new();
    let mut open: Vec<String> = Vec::new();
    for inline in inlines {
        let mut want = Vec::new();
        if inline.style.spoiler > 0 {
            want.push(format!("sp{}", inline.style.spoiler));
        }
        if let Some(link) = inline.link {
            let link = &rich.links[link as usize];
            let bang = if link.masked { "!" } else { "" };
            want.push(format!("a{bang}:{}", link.dest));
        }
        for (bit, tag) in [
            (Style::BOLD, "b"),
            (Style::ITALIC, "i"),
            (Style::UNDERLINE, "u"),
            (Style::STRIKE, "s"),
        ] {
            let on = match bit {
                Style::BOLD => inline.style.bold(),
                Style::ITALIC => inline.style.italic(),
                Style::UNDERLINE => inline.style.underline(),
                _ => inline.style.strike(),
            };
            if on {
                want.push(tag.to_owned());
            }
        }
        let common = open.iter().zip(&want).take_while(|(a, b)| a == b).count();
        for tag in open.drain(common..).rev() {
            let name = tag.split(':').next().unwrap_or_default();
            let _ = write!(out, "</{}>", name.trim_end_matches('!'));
        }
        for tag in &want[common..] {
            let _ = write!(out, "<{tag}>");
        }
        open = want;
        match &inline.item {
            Item::Text(text) => out.push_str(text),
            Item::Code(code) => out.push_str(&format!("<c>{code}</c>")),
            Item::Math(tex) => {
                let _ = write!(out, "<m>{tex}</m>");
            }
            Item::Break => out.push('↵'),
            Item::Tag { at, len } => {
                out.push_str(&format!(
                    "{{{}}}",
                    &src[*at as usize..(*at + *len) as usize]
                ));
            }
            Item::Mark(index) => out.push_str(&format!("{{mark {index}}}")),
        }
    }
    for tag in open.drain(..).rev() {
        out.push_str(&format!(
            "</{}>",
            tag.split(':')
                .next()
                .unwrap_or_default()
                .trim_end_matches('!')
        ));
    }
    out
}
