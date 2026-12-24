//! The language of a fence typed with none, when it can be told cheaply and
//! for sure: a shebang or a first line only one language begins with, a
//! diff's markers, a whole JSON or TOML document, balanced XML or HTML.
//! Anything else has no guess, and stays plain. The name is one
//! `rune_highlights::Lang::from_name` knows.

use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use serde::de::IgnoredAny;

/// Past this a block is not read for a guess.
const MAX_BYTES: usize = 64 * 1024;
const GUESS_CACHE_LIMIT: usize = 256;

thread_local! {
    static GUESS_CACHE: RefCell<HashMap<(u64, usize), Option<&'static str>>> =
        RefCell::new(HashMap::new());
}

/// Tags that open and close nothing.
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Tags only HTML has, as the first of a document that isn't XML.
const HTML: [&str; 14] = [
    "html", "head", "body", "div", "span", "p", "ul", "ol", "li", "a", "table", "h1", "h2", "form",
];

/// `text`'s language, as `rune_highlights` names it.
pub fn language(text: &str) -> Option<&'static str> {
    if text.len() > MAX_BYTES {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let key = (hasher.finish(), text.len());
    if let Some(hit) = GUESS_CACHE.with_borrow(|cache| cache.get(&key).copied()) {
        return hit;
    }
    let first = text.lines().next().unwrap_or("").trim();
    let found = first_line(first)
        .or_else(|| diff(text))
        .or_else(|| json(text))
        .or_else(|| toml(text))
        .or_else(|| markup(text));
    GUESS_CACHE.with_borrow_mut(|cache| {
        if cache.len() >= GUESS_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, found);
    });
    found
}

fn first_line(line: &str) -> Option<&'static str> {
    if let Some(command) = line.strip_prefix("#!") {
        return shebang(command);
    }
    let lower = line.to_ascii_lowercase();
    if lower.starts_with("<?xml") {
        Some("xml")
    } else if lower.starts_with("<!doctype html") || lower.starts_with("<html") {
        Some("html")
    } else if lower.starts_with("<?php") {
        Some("php")
    } else if lower.starts_with("%yaml") {
        Some("yaml")
    } else {
        None
    }
}

/// The interpreter a `#!` line runs, as `/usr/bin/env python3` or `/bin/sh`.
fn shebang(command: &str) -> Option<&'static str> {
    let mut words = command.split_whitespace();
    let mut program = words.next()?.rsplit('/').next()?;
    if program == "env" {
        // `env -S node --flag` and `env FOO=1 python`: the first word that
        // is neither an option nor an assignment.
        program = words
            .find(|word| !word.starts_with('-') && !word.contains('='))?
            .rsplit('/')
            .next()?;
    }
    let name = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    Some(match name {
        "sh" | "bash" | "dash" | "ash" | "ksh" | "zsh" => "bash",
        "fish" => "fish",
        "python" | "pypy" => "python",
        "ruby" => "ruby",
        "perl" => "perl",
        "lua" | "luajit" => "lua",
        "node" | "nodejs" | "deno" | "bun" => "javascript",
        "php" => "php",
        "pwsh" | "powershell" => "powershell",
        "awk" | "gawk" | "mawk" => "awk",
        _ => return None,
    })
}

/// A unified diff: a `diff --git` header, a `---` line with `+++` after it,
/// or two hunk headers.
fn diff(text: &str) -> Option<&'static str> {
    let mut hunks = 0;
    let mut minus = false;
    for line in text.lines() {
        if line.starts_with("diff --git ") {
            return Some("diff");
        }
        if minus && line.starts_with("+++ ") {
            return Some("diff");
        }
        minus = line.starts_with("--- ");
        if line.starts_with("@@ ") && line[3..].contains(" @@") {
            hunks += 1;
            if hunks == 2 {
                return Some("diff");
            }
        }
    }
    None
}

fn json(text: &str) -> Option<&'static str> {
    let text = text.trim();
    let brackets = matches!(
        (text.as_bytes().first(), text.as_bytes().last()),
        (Some(b'{'), Some(b'}')) | (Some(b'['), Some(b']'))
    );
    (brackets && serde_json::from_str::<IgnoredAny>(text).is_ok()).then_some("json")
}

/// A document that parses, with a `[table]` or two `key = value` lines, so
/// that a sentence like `a = b` is not one.
fn toml(text: &str) -> Option<&'static str> {
    let mut pairs = 0;
    let mut table = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            table = true;
        } else if let Some((key, _)) = line.split_once('=')
            && !key.trim().is_empty()
            && !key.starts_with('#')
        {
            pairs += 1;
        }
    }
    if !table && pairs < 2 {
        return None;
    }
    toml::from_str::<IgnoredAny>(text).is_ok().then_some("toml")
}

/// Balanced tags from `<tag` to its closing `>`.
fn markup(text: &str) -> Option<&'static str> {
    let text = text.trim();
    let bytes = text.as_bytes();
    if bytes.len() < 4
        || bytes[0] != b'<'
        || !bytes[1].is_ascii_alphabetic()
        || !text.ends_with('>')
    {
        return None;
    }
    let mut open: Vec<&str> = Vec::new();
    let mut first = None;
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let after = &rest[at + 1..];
        let end = after.find('>')?;
        let tag = &after[..end];
        rest = &after[end + 1..];
        if tag.starts_with('!') || tag.starts_with('?') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            if open.pop() != Some(name.trim()) {
                return None;
            }
            continue;
        }
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next()?;
        if name.is_empty() || !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return None;
        }
        first.get_or_insert(name);
        let lower = name.to_ascii_lowercase();
        if !tag.ends_with('/') && !VOID.contains(&lower.as_str()) {
            open.push(name);
        }
    }
    if !open.is_empty() {
        return None;
    }
    let root = first?.to_ascii_lowercase();
    Some(if HTML.contains(&root.as_str()) {
        "html"
    } else {
        "xml"
    })
}

#[cfg(test)]
mod tests {
    use rune_highlights::Lang;

    use super::*;

    #[test]
    fn a_shebang_names_the_interpreter_with_or_without_env() {
        assert_eq!(language("#!/bin/sh\nls"), Some("bash"));
        assert_eq!(language("#!/usr/bin/env python3\nprint(1)"), Some("python"));
        assert_eq!(
            language("#!/usr/bin/env -S node --x\n1"),
            Some("javascript")
        );
        assert_eq!(language("#!/usr/bin/env FOO=1 ruby\n1"), Some("ruby"));
        assert_eq!(language("#!/opt/odd/tool\n1"), None);
        assert_eq!(language("# a comment\nx"), None);
    }

    #[test]
    fn first_lines_only_one_language_starts_with() {
        assert_eq!(language("<?xml version=\"1.0\"?>\n<a/>"), Some("xml"));
        assert_eq!(language("<!DOCTYPE html>\n<p>x"), Some("html"));
        assert_eq!(language("<?php echo 1;"), Some("php"));
        assert_eq!(language("%YAML 1.2\n---\na: 1"), Some("yaml"));
    }

    #[test]
    fn diffs_need_markers_not_just_a_plus() {
        assert_eq!(language("diff --git a/x b/x\nindex 1..2"), Some("diff"));
        assert_eq!(language("--- a/x\n+++ b/x\n-a\n+b"), Some("diff"));
        assert_eq!(
            language("@@ -1 +1 @@\n-a\n+b\n@@ -9 +9 @@\n-c\n+d"),
            Some("diff")
        );
        assert_eq!(language("--- a/x\nplain"), None);
        assert_eq!(language("@@ -1 +1 @@\n-a"), None);
    }

    #[test]
    fn json_must_parse_whole() {
        assert_eq!(language("{\"a\": [1, 2, {\"b\": null}]}"), Some("json"));
        assert_eq!(language("[1, 2, 3]"), Some("json"));
        assert_eq!(language("{a: 1}"), None);
        assert_eq!(language("[note] see below"), None);
        assert_eq!(language("{\"a\": 1,}"), None);
    }

    #[test]
    fn toml_needs_a_table_or_two_pairs_and_must_parse() {
        assert_eq!(language("[package]\nname = \"x\"\n"), Some("toml"));
        assert_eq!(language("a = 1\nb = \"two\""), Some("toml"));
        assert_eq!(language("a = b"), None);
        assert_eq!(language("a = 1\nb = = 2"), None);
        assert_eq!(language("x = y and then z"), None);
    }

    #[test]
    fn markup_must_balance() {
        assert_eq!(language("<ul><li>a</li><li>b<br></li></ul>"), Some("html"));
        assert_eq!(language("<note><to>Me</to><x/></note>"), Some("xml"));
        assert_eq!(language("<div><p>x</div>"), None);
        assert_eq!(language("<div>open"), None);
        assert_eq!(language("<3 you >"), None);
    }

    #[test]
    fn prose_and_code_have_no_guess_and_the_size_limit_holds() {
        assert_eq!(language("just words here"), None);
        assert_eq!(language("fn main() {}"), None);
        assert_eq!(language(&format!("[{}]", "1,".repeat(MAX_BYTES))), None);
    }

    #[test]
    fn every_name_it_gives_has_a_lexer() {
        for name in [
            "bash",
            "fish",
            "python",
            "ruby",
            "perl",
            "lua",
            "javascript",
            "php",
            "powershell",
            "awk",
            "xml",
            "html",
            "yaml",
            "diff",
            "json",
            "toml",
        ] {
            assert!(Lang::from_name(name).is_some(), "{name}");
        }
    }
}
