//! The inline rules, each as Discord's client has it.

use super::{ALL, show, show_with};
use crate::rich::{Mark, Marked};

#[test]
fn bold_italic_underline_and_strike_are_discords() {
    assert_eq!(
        show("**b** *i* _i_ __u__ ~~s~~"),
        "<b>b</b> <i>i</i> <i>i</i> <u>u</u> <s>s</s>"
    );
    assert_eq!(show("***bi***"), "<b><i>bi</i></b>");
    assert_eq!(show("___ui___"), "<i><u>ui</u></i>");
    assert_eq!(show("__*a*__ __**b**__"), "<i><u>a</u></i> <b><u>b</u></b>");
    assert_eq!(show("*a **b** c*"), "<i>a </i><b><i>b</i></b><i> c</i>");
}

#[test]
fn double_underscores_are_underline_not_bold() {
    assert_eq!(show("__a__"), "<u>a</u>");
}

#[test]
fn single_tildes_and_unclosed_markers_are_text() {
    for text in ["~x~", "**a", "*a", "_a", "~~a", "||a", "a * b"] {
        assert_eq!(show(text), text, "{text:?}");
    }
}

#[test]
fn underscores_in_words_are_not_italics() {
    assert_eq!(show("snake_case_name"), "snake_case_name");
    assert_eq!(show("_a_b"), "_a_b");
    assert_eq!(show("(_a_)"), "(<i>a</i>)");
    assert_eq!(show("_é_"), "<i>é</i>", "a word is ASCII's");
    assert_eq!(show("__a_b__"), "<u>a_b</u>");
}

#[test]
fn stars_have_no_word_boundary() {
    assert_eq!(show("2*3*4"), "2<i>3</i>4");
    assert_eq!(show("**a*b**"), "<b>a*b</b>");
    assert_eq!(show("*a *b* c*"), "*a <i>b</i> c*");
}

#[test]
fn an_escape_drops_its_backslash_before_punctuation_of_any_script() {
    assert_eq!(show("\\*not\\* \\_x\\_"), "*not* _x_");
    assert_eq!(show("\\é \\😀"), "é 😀");
    assert_eq!(show("\\a \\1 \\ b"), "\\a \\1 \\ b");
    assert_eq!(show("\\\\*x*"), "\\<i>x</i>");
}

#[test]
fn a_backslash_before_a_line_break_stays() {
    assert_eq!(show("line one\\\nline two"), "line one\\↵line two");
}

#[test]
fn entities_and_html_are_text() {
    for text in [
        "AT&amp;T &copy; &#128512;",
        "<b>x</b> <i>y</i>",
        "<!-- c --> <br> <font color=\"#fff\">x</font>",
        "a < b > c",
    ] {
        assert_eq!(show(text), text, "{text:?}");
    }
}

#[test]
fn inline_code_keeps_what_is_inside_and_trims_only_next_to_a_backtick() {
    assert_eq!(
        show("`a` `` b ` c `` `**x**`"),
        "<c>a</c> <c> b ` c </c> <c>**x**</c>"
    );
    assert_eq!(show("` a `"), "<c> a </c>");
    assert_eq!(show("` a ` b"), "<c> a </c> b");
    assert_eq!(show("`` ` ``"), "<c>`</c>");
    assert_eq!(show("`open and `` ` more"), "<c>open and ``</c> more");
    assert_eq!(show("``a`b``"), "<c>a`b</c>");
    assert_eq!(show("a ` b"), "a ` b");
}

#[test]
fn every_line_break_is_one() {
    assert_eq!(show("a\nb\n\nc"), "a↵b↵↵c");
    assert_eq!(show("a  \nb"), "a  ↵b", "two spaces are only spaces");
}

#[test]
fn a_spoiler_holds_what_is_inside_it() {
    assert_eq!(show("a ||b|| c"), "a <sp1>b</sp1> c");
    assert_eq!(show("||**x** `y`||"), "<sp1><b>x</b> <c>y</c></sp1>");
    assert_eq!(show("||a|| ||b||"), "<sp1>a</sp1> <sp2>b</sp2>");
    assert_eq!(
        show("||a\n\nb||"),
        "<sp1>a↵↵b</sp1>",
        "inline, so across blank lines"
    );
    assert_eq!(show("|| ||"), "<sp1> </sp1>");
}

#[test]
fn bars_in_code_or_after_a_backslash_are_no_spoiler() {
    assert_eq!(show("`a || b || c`"), "<c>a || b || c</c>");
    assert_eq!(show("\\||not\\||"), "||not||");
    assert_eq!(show("a |||| b"), "a |||| b");
    assert_eq!(show("one || alone"), "one || alone");
}

#[test]
fn code_that_opens_first_wins_over_a_spoiler() {
    assert_eq!(
        show("`||` ||x|| ``a`b``"),
        "<c>||</c> <sp1>x</sp1> <c>a`b</c>"
    );
}

#[test]
fn a_network_without_spoilers_shows_its_bars() {
    let options = crate::discord_markdown::Options {
        spoilers: false,
        ..ALL
    };
    assert_eq!(show_with("a ||b|| **c**", &[], options), "a ||b|| <b>c</b>");
}

#[test]
fn masked_links_link_their_text_and_ask_when_it_shows_another_address() {
    assert_eq!(
        show("[site](https://a.example/x \"title\") [https://b.example/](https://b.example)"),
        "<a!:https://a.example/x>site</a> <a:https://b.example>https://b.example/</a>"
    );
    assert_eq!(
        show("[**bold** `c`](<https://a.example>)"),
        "<a!:https://a.example><b>bold</b> <c>c</c></a>"
    );
    assert_eq!(
        show("[a](https://x.example/(b)) [a [b]](https://y.example)"),
        "<a!:https://x.example/(b)>a</a> <a!:https://y.example>a [b]</a>"
    );
    assert_eq!(
        show("[x](file:///etc/passwd)"),
        "<a:file:///etc/passwd>x</a>"
    );
}

#[test]
fn what_is_not_a_masked_link_is_text() {
    for text in [
        "[a][b]",
        "[a] (https://x)",
        "[](https://x)",
        "[a](",
        "[a]()x",
    ] {
        let shown = show(text);
        assert!(!shown.contains("<a!"), "{text:?} {shown}");
    }
    assert_eq!(show("[a][b]"), "[a][b]");
}

#[test]
fn link_definitions_stay_as_typed() {
    assert_eq!(
        show("[a]: https://example.com\n\n[a] and [b]"),
        "[a]: <a:https://example.com>https://example.com</a>↵↵[a] and [b]"
    );
}

#[test]
fn an_image_is_a_bang_and_a_link() {
    assert_eq!(
        show("![a](https://x.example/y.png)"),
        "!<a!:https://x.example/y.png>a</a>"
    );
}

#[test]
fn bare_addresses_link_where_a_word_could_start() {
    assert_eq!(
        show("see https://a.example/b_c. (http://x.org/wiki/A_(b))!"),
        "see <a:https://a.example/b_c>https://a.example/b_c</a>. \
         (<a:http://x.org/wiki/A_(b)>http://x.org/wiki/A_(b)</a>)!"
    );
    assert_eq!(
        show("**https://bold.example** `https://code.example`"),
        "<a:https://bold.example><b>https://bold.example</b></a> <c>https://code.example</c>"
    );
    assert_eq!(
        show("https:// xhttps://no.example"),
        "https:// xhttps://no.example"
    );
    assert_eq!(
        show("||https://s.example||"),
        "<sp1><a:https://s.example>https://s.example</a></sp1>"
    );
}

#[test]
fn an_address_in_brackets_hides_them_and_only_one_with_a_slash_does() {
    assert_eq!(
        show("<https://a.example> <foo:/bar> <foo:bar> <a:b>"),
        "<a:https://a.example>https://a.example</a> <a:foo:/bar>foo:/bar</a> <foo:bar> <a:b>"
    );
    assert_eq!(
        show("<me@a.example> <+1 555 0100>"),
        "me@a.example +1 555 0100"
    );
}

#[test]
fn the_shrug_keeps_its_backslash() {
    assert_eq!(show("¯\\_(ツ)_/¯"), "¯\\_(ツ)_/¯");
    assert_eq!(show("a ¯\\_(ツ)_/¯ _b_"), "a ¯\\_(ツ)_/¯ <i>b</i>");
}

#[test]
fn no_letter_typed_is_lost_in_a_text_of_symbols() {
    use crate::rich::{Item, Kind};
    let alphabet: Vec<char> = "*_~|`\\<>@#:-! \nabc".chars().collect();
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    for _ in 0..3000 {
        let mut sample = String::new();
        for _ in 0..28 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            sample.push(alphabet[state as usize % alphabet.len()]);
        }
        let options = crate::discord_markdown::Options {
            tags: false,
            ..super::DISCORD
        };
        let rich = crate::discord_markdown::parse(&sample, &[], options);
        let mut letters = 0;
        let count = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).count();
        for block in &rich.blocks {
            for inline in &block.inlines {
                if let Item::Text(text) | Item::Code(text) = inline.item {
                    letters += count(text);
                }
            }
            if let Kind::Code { lang, text, .. } = &block.kind {
                letters += count(text) + lang.map_or(0, count);
            }
        }
        assert_eq!(letters, count(&sample), "{sample:?} {rich:?}");
    }
}

#[test]
fn marks_stand_for_their_text_whatever_it_says() {
    let src = "**@x** and @_a_ ok";
    let marks = [
        Mark {
            at: 2,
            len: 2,
            what: Marked::Mention(0),
        },
        Mark {
            at: 11,
            len: 4,
            what: Marked::Mention(1),
        },
    ];
    assert_eq!(
        show_with(src, &marks, crate::discord_markdown::Options::MARKED),
        "<b>{mark 0}</b> and {mark 1} ok"
    );
    // Inside a name, `**` closes nothing.
    let src = "**a @x**y** b";
    let marks = [Mark {
        at: 4,
        len: 5,
        what: Marked::Mention(0),
    }];
    assert_eq!(
        show_with(src, &marks, crate::discord_markdown::Options::MARKED),
        "<b>a {mark 0}</b> b"
    );
}

#[test]
fn a_hundred_thousand_openers_take_no_longer_than_one_pass_should() {
    let text = [
        "*a ".repeat(30_000),
        "~~x ".repeat(30_000),
        "[a](b ".repeat(10_000),
    ]
    .concat();
    let started = std::time::Instant::now();
    let _ = crate::discord_markdown::parse(&text, &[], ALL);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn double_dollars_are_a_formula_with_extras_and_text_without() {
    assert_eq!(show("so $$x_1^2$$ holds"), "so <m>x_1^2</m> holds");
    assert_eq!(show("$$a*b$$ and *c*"), "<m>a*b</m> and <i>c</i>");
    for text in [
        "costs $5 and $6",
        "$$ spaced$$",
        "$$spaced $$",
        "no pair $$ here",
        "`$$x$$`",
    ] {
        assert!(!show(text).contains("<m>"), "{text}");
    }
    assert_eq!(show("\\$$x$$"), "$$x$$");
    assert_eq!(
        super::show_with("$$x$$", &[], super::DISCORD),
        "$$x$$",
        "Discord shows it as typed"
    );
}

#[test]
fn a_masked_link_leaves_by_the_site_its_text_shows() {
    let rich = crate::discord_markdown::parse(
        "[discord.com](https://evil.example/a) [here](https://example.org) https://example.com",
        &[],
        super::DISCORD,
    );
    assert_eq!(
        rich.links[0].id(),
        "icebreak:leave-as/discord.com/https://evil.example/a"
    );
    assert_eq!(rich.links[1].id(), "icebreak:leave/https://example.org");
    assert_eq!(rich.links[2].id(), "https://example.com");
    assert_eq!(
        crate::links::masked(&rich.links[0].id()),
        Some("https://evil.example/a")
    );
}

#[test]
fn a_formula_is_cut_off_at_four_kib() {
    let long = format!("$${}$$", "x".repeat(4 * 1024 + 1));
    assert!(!show(&long).contains("<m>"));
    let fits = format!("$${}$$", "x".repeat(4 * 1024 - 4));
    assert!(show(&fits).contains("<m>"));
}
