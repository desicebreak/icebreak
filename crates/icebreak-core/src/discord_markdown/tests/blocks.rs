//! The blocks: headings, subtext, lists, quotes, code and tables.

use super::{discord, show};

#[test]
fn text_alone_is_a_paragraph() {
    for text in [
        "hello **there**",
        "a > b",
        "C# and F#",
        "#hashtag",
        "#### four",
        "```open",
        "``````",
        "`` ``` ``",
        "---",
        "Title\n===",
        "    **x**",
        "1) x",
        "+ x",
    ] {
        let shown = show(text);
        assert!(!shown.contains(" | "), "{text:?} {shown}");
    }
    assert_eq!(show("#### Four"), "#### Four");
    assert_eq!(show("C# and F#"), "C# and F#");
    assert_eq!(show("1) x\n+ x"), "1) x↵+ x");
}

#[test]
fn indented_and_tilde_text_has_inline_markdown() {
    assert_eq!(show("    **x**"), "    <b>x</b>");
    assert_eq!(show("~~~\n**x**"), "~~~↵<b>x</b>");
}

#[test]
fn headings_take_one_to_three_hashes_and_a_space() {
    assert_eq!(
        show("# One\n## Two\n### Three\n#### Four"),
        "h1:One | h2:Two | h3:Three | #### Four"
    );
    assert_eq!(show("#\tTab"), "h1:Tab");
    assert_eq!(show("# **bold** _it_"), "h1:<b>bold</b> <i>it</i>");
}

#[test]
fn a_heading_loses_its_closing_hashes_and_spaces() {
    assert_eq!(show("#  Title ##  "), "h1:Title");
    assert_eq!(show("# C#"), "h1:C");
    assert_eq!(show("# ####"), "h1:#");
}

#[test]
fn a_heading_marker_after_a_heading_marker_is_text() {
    assert_eq!(show("# # x"), "# # x");
    assert_eq!(show("# "), "# ");
}

#[test]
fn spaces_before_a_heading_count_only_where_a_block_could_start() {
    assert_eq!(show("  # Top"), "h1:Top");
    assert_eq!(show("text\n  # not"), "text↵  # not");
    assert_eq!(show("# a\n  # b"), "h1:a | h1:b");
}

#[test]
fn text_around_blocks_keeps_its_blank_lines_but_not_its_last_break() {
    assert_eq!(show("before\n# Title\nafter"), "before | h1:Title | after");
    assert_eq!(show("a\n\n# T\n\nb"), "a↵ | h1:T | ↵b");
    assert_eq!(show("# a\n\n# b"), "h1:a |  | h1:b");
    assert_eq!(show("a\n"), "a");
    assert_eq!(show("a\n\n"), "a↵");
}

#[test]
fn subtext_needs_its_space_and_some_text() {
    assert_eq!(
        show("-# small print\n-#no\n-# \n-# -# twice"),
        "sub:small print | -#no↵-# ↵-# -# twice"
    );
    assert_eq!(show("This is -# Not"), "This is -# Not");
    assert_eq!(show("This is \n-# A subtext"), "This is  | sub:A subtext");
}

#[test]
fn bullets_and_numbers_are_list_items_and_two_spaces_go_in() {
    assert_eq!(show("- a\n- b"), "li0•:a | li0•:b");
    assert_eq!(show("* a\n  - b\n    * c"), "li0•:a | li1•:b | li2•:c");
    assert_eq!(show("1. a\n2. b\n   3. c"), "li01.:a | li02.:b | li13.:c");
    assert_eq!(show("a\n2. b"), "a | li02.:b", "a list starts at any line");
    assert_eq!(show("-  x"), "li0•:x");
    assert_eq!(show("**b** and *i*"), "<b>b</b> and <i>i</i>");
    assert_eq!(show("-x\n*x\n1.x\n12 x\n-"), "-x↵*x↵1.x↵12 x↵-");
}

#[test]
fn a_numbered_list_counts_on_from_its_first() {
    assert_eq!(
        show("3. a\n1. b\n- c\n1. d"),
        "li03.:a | li04.:b | li0•:c | li01.:d"
    );
    assert_eq!(
        show("1. a\n  1. b\n  1. c\n1. d"),
        "li01.:a | li11.:b | li12.:c | li02.:d"
    );
}

#[test]
fn list_items_keep_their_inline_styles_one_line_each() {
    assert_eq!(show("- **a\n- b**"), "li0•:**a | li0•:b**");
    assert_eq!(show("- a ||b||"), "li0•:a <sp1>b</sp1>");
}

#[test]
fn quote_lines_run_together_without_their_markers() {
    assert_eq!(show("> one\n>  two\n> \nafter"), "q one↵ two | after");
}

#[test]
fn a_quote_marker_needs_a_space_and_quotes_dont_nest() {
    assert_eq!(show(">no\n>> no\n>>>no"), ">no↵>> no↵>>>no");
    assert_eq!(show("> > inner"), "q > inner");
}

#[test]
fn three_markers_quote_the_rest() {
    assert_eq!(
        show("before\n>>> one\ntwo\n> three"),
        "before | q one↵two↵> three"
    );
    assert_eq!(show(">>> # Big\n- a"), "q h1:Big | q li0•:a");
}

#[test]
fn an_empty_quote_still_shows() {
    assert_eq!(show("> "), "q ");
}

#[test]
fn a_quote_holds_headings_subtext_lists_and_code() {
    assert_eq!(
        show("> # Big\n> -# small\n> ```\n> code\n> ```\n> - end"),
        "q h1:Big | q sub:small | q code()[code] | q li0•:end"
    );
}

#[test]
fn a_style_runs_on_across_a_quotes_lines() {
    assert_eq!(show("> **a\n> b**"), "q <b>a↵b</b>");
}

#[test]
fn code_is_fenced_anywhere_and_drops_its_language() {
    assert_eq!(
        show("see ```rust\nfn main() {}\n``` there"),
        "see  | code(rust)[fn main() {}] |  there"
    );
    // A language needs its own line.
    assert_eq!(show("```js x```"), "code()[js x]");
    assert_eq!(show("```js\n```"), "code()[js]");
    assert_eq!(show("```\n**x**\n```"), "code()[**x**]");
}

#[test]
fn code_loses_the_line_breaks_around_it() {
    assert_eq!(show("a\n```\n\ncode\n\n```\nb"), "a | code()[code] | b");
}

#[test]
fn nothing_in_code_is_a_block() {
    assert_eq!(show("```\n# no\n> no\n```"), "code()[# no\n> no]");
    assert_eq!(show("`# no`\n`` ``` ``"), "<c># no</c>↵<c>```</c>");
}

#[test]
fn nothing_in_a_spoiler_comes_apart() {
    assert_eq!(show("||```hidden```||"), "<sp1><c>hidden</c></sp1>");
    assert_eq!(show("||a\n# b||"), "<sp1>a↵# b</sp1>");
}

#[test]
fn an_escaped_backtick_opens_no_code() {
    assert_eq!(show("\\```not code```"), "```not code```");
}

#[test]
fn a_table_is_a_header_a_row_of_dashes_and_rows() {
    assert_eq!(
        show("| a | b |\n|---|:-:|\n| 1 | **2** |\n| 3 |"),
        "table[[Left, Center]; a,b; 1,<b>2</b>; 3,]"
    );
    assert_eq!(show("a|b\n--|--:\nx|y"), "table[[Left, Right]; a,b; x,y]");
    assert_eq!(
        show("x\n| a |\n|---|\n| 1 |\ny"),
        "x | table[[Left]; a; 1] | y"
    );
}

#[test]
fn a_table_has_equal_columns_and_pipes_in_code_or_after_a_backslash_split_nothing() {
    assert_eq!(
        show("| a | b |\n|---|\n| 1 | 2 |"),
        "| a | b |↵|---|↵| 1 | 2 |"
    );
    assert_eq!(
        show("| a | b |\n|---|---|\n| `x|y` | 1\\|2 |"),
        "table[[Left, Left]; a,b; <c>x|y</c>,1|2]"
    );
}

#[test]
fn a_table_past_its_limits_is_text() {
    let wide = format!("{}\n{}", "|a".repeat(13), "|-".repeat(13));
    assert!(!show(&wide).contains("table"));
    let tall = format!("| a |\n|---|\n{}", "| x |\n".repeat(51));
    assert!(!show(&tall).contains("table"));
    let ok = format!("| a |\n|---|\n{}", "| x |\n".repeat(50));
    assert!(show(&ok).contains("table"));
}

#[test]
fn tables_and_task_lists_are_text_for_a_window_without_extras() {
    assert_eq!(discord("| a |\n|---|\n| 1 |"), "| a |↵|---|↵| 1 |");
    assert_eq!(discord("- [x] done"), "li0•:[x] done");
    assert_eq!(
        show("- [x] done\n- [ ] todo\n* [X] big\n- [ ]"),
        "li0•:[x]done | li0•:[ ]todo | li0•:[x]big | li0•:[ ]"
    );
}

/// What the window's code block is told of a fence's language.
fn language(text: &str) -> Option<String> {
    let rich = crate::discord_markdown::parse(text, &[], super::ALL);
    rich.blocks.iter().find_map(|block| match &block.kind {
        crate::rich::Kind::Code { lang, .. } => Some(lang.map(str::to_owned)),
        _ => None,
    })?
}

#[test]
fn the_language_is_the_word_after_the_backticks() {
    assert_eq!(language("```rust\nfn x() {}\n```").as_deref(), Some("rust"));
    assert_eq!(language("hi\n```c++\nint x;\n```").as_deref(), Some("c++"));
    assert_eq!(language("```C#\nint x;\n```").as_deref(), Some("C#"));
}

#[test]
fn no_language_when_there_is_none_or_it_shares_the_code_line() {
    assert_eq!(language("```\ncode\n```"), None);
    assert_eq!(language("```js x```"), None);
    assert_eq!(language("```code```"), None);
    assert_eq!(language("```js\n```"), None);
}

#[test]
fn a_quoted_fence_keeps_its_language() {
    assert_eq!(language("> ```py\n> x = 1\n> ```").as_deref(), Some("py"));
    assert_eq!(language("> ```\n> x = 1\n> ```"), None);
}

#[test]
fn a_code_block_says_where_its_text_starts() {
    let rich = crate::discord_markdown::parse("```js\nx\n```", &[], super::ALL);
    assert!(matches!(
        rich.blocks[0].kind,
        crate::rich::Kind::Code { at: 6, .. }
    ));
}
