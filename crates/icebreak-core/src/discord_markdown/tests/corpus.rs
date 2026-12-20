//! Cases from discord-markdown-parser's own tests (Apache-2.0,
//! github.com/ItzDerock/discord-markdown-parser), and the places where this
//! parser and that one are meant to differ, written as what `show` says.

use super::show;

#[test]
fn plain_text_and_emoji() {
    assert_eq!(show("Hello world!"), "Hello world!");
    assert_eq!(show("Hello world! 👀"), "Hello world! 👀");
    assert_eq!(
        show("Hello 🦄 <:configuration:933601260559544330> "),
        "Hello 🦄 {<:configuration:933601260559544330>} "
    );
}

#[test]
fn mentions_times_and_navigation() {
    assert_eq!(
        show("Hello <@!123456789123456780> "),
        "Hello {<@!123456789123456780>} "
    );
    assert_eq!(
        show("Hello it is currently <t:1664298780:R>"),
        "Hello it is currently {<t:1664298780:R>}"
    );
    assert_eq!(
        show("The 20th century started in <t:-2177452800:F>"),
        "The 20th century started in {<t:-2177452800:F>}"
    );
    assert_eq!(
        show("Hello <@&123456789123456780>"),
        "Hello {<@&123456789123456780>}"
    );
    assert_eq!(
        show("See <#123456789123456780>"),
        "See {<#123456789123456780>}"
    );
    assert_eq!(show("Hello @everyone"), "Hello {@everyone}");
    assert_eq!(show("Hello @here"), "Hello {@here}");
    assert_eq!(
        show("</command:123456789123456780>"),
        "{</command:123456789123456780>}"
    );
    assert_eq!(
        show("</configure patchnotes:920459734757277696>"),
        "{</configure patchnotes:920459734757277696>}"
    );
    assert_eq!(
        show("</name subcommandGroup subcommand:12345678912345123123>"),
        "{</name subcommandGroup subcommand:12345678912345123123>}"
    );
    for place in [
        "customize",
        "browse",
        "guide",
        "linked-roles",
        "linked-roles:987654321987654321",
    ] {
        let tag = format!("<123456789123456780:{place}>");
        assert_eq!(show(&tag), format!("{{{tag}}}"));
    }
    assert_eq!(
        show("<id:customize> <id:browse>"),
        "{<id:customize>} {<id:browse>}"
    );
    assert_eq!(
        show(
            "Check out <123456789123456780:customize> and <987654321987654321:linked-roles:123456789123456789>"
        ),
        "Check out {<123456789123456780:customize>} and {<987654321987654321:linked-roles:123456789123456789>}"
    );
}

#[test]
fn links_and_code() {
    assert_eq!(
        show("See https://google.com"),
        "See <a:https://google.com>https://google.com</a>"
    );
    assert_eq!(
        show("See [google](https://google.com)"),
        "See <a!:https://google.com>google</a>"
    );
    assert_eq!(
        show("See <https://google.com>"),
        "See <a:https://google.com>https://google.com</a>"
    );
    assert_eq!(show("`Hello world!`"), "<c>Hello world!</c>");
    assert_eq!(show("```js\nconst a = 1;\n```"), "code(js)[const a = 1;]");
    assert_eq!(show("```\nconst a = 1;\n```"), "code()[const a = 1;]");
}

#[test]
fn quotes_emphasis_spoilers_and_the_shrug() {
    assert_eq!(show("> Hello world!"), "q Hello world!");
    assert_eq!(show(">>> Hello world!\nLine 2"), "q Hello world!↵Line 2");
    assert_eq!(show("*Hello world!*"), "<i>Hello world!</i>");
    assert_eq!(show("Hello ||world||"), "Hello <sp1>world</sp1>");
    assert_eq!(show("¯\\_(ツ)_/¯"), "¯\\_(ツ)_/¯");
}

#[test]
fn headers_and_subtext() {
    assert_eq!(show("# Header"), "h1:Header");
    assert_eq!(show("## Header"), "h2:Header");
    assert_eq!(show("### Header"), "h3:Header");
    assert_eq!(show("#### Header"), "#### Header");
    assert_eq!(show("This is # Not a header"), "This is # Not a header");
    assert_eq!(show("This is \n# A header"), "This is  | h1:A header");
    assert_eq!(show("-# Subtext"), "sub:Subtext");
    assert_eq!(show("This is -# Not a subtext"), "This is -# Not a subtext");
    assert_eq!(show("> # Heading 1"), "q h1:Heading 1");
    assert_eq!(show("> ## Heading 2"), "q h2:Heading 2");
    assert_eq!(show("> ### Heading 3"), "q h3:Heading 3");
    assert_eq!(show("> -# Subtext"), "q sub:Subtext");
}

/// What the report's audit said an earlier pipeline got wrong, each as the
/// test that would have shown it.
#[test]
fn the_audits_mismatches() {
    // 1: entities.
    assert_eq!(
        show("AT&amp;T &copy; &#128512;"),
        "AT&amp;T &copy; &#128512;"
    );
    // 2: markdown next to a custom emoji.
    assert_eq!(
        show("**hi** <:smile:123456789012345678>"),
        "<b>hi</b> {<:smile:123456789012345678>}"
    );
    // 3: link definitions.
    assert!(show("[a]: https://example.com\n\n[a] and [b]").starts_with("[a]: "));
    // 4: a backslash before a line break.
    assert_eq!(show("line one\\\nline two"), "line one\\↵line two");
    // 5: `<foo:bar>`.
    assert_eq!(show("<foo:bar> and <a:b>"), "<foo:bar> and <a:b>");
    // 6: guild navigation and command mentions.
    assert_eq!(show("<id:customize>"), "{<id:customize>}");
    assert_eq!(
        show("</airhorn:816437322781949972>"),
        "{</airhorn:816437322781949972>}"
    );
    // 8: inline code's spaces.
    assert_eq!(show("` a `"), "<c> a </c>");
    // 10: indented and tilde blocks.
    assert_eq!(show("    **x**"), "    <b>x</b>");
    assert_eq!(show("~~~\n**x**"), "~~~↵<b>x</b>");
    // 11: lists.
    assert_eq!(show("a\n2. b"), "a | li02.:b");
    assert_eq!(show("1) x"), "1) x");
    assert_eq!(show("+ x"), "+ x");
    // 13: spoilers across a blank line, and of a space.
    assert_eq!(show("||a\n\nb||"), "<sp1>a↵↵b</sp1>");
    assert_eq!(show("|| ||"), "<sp1> </sp1>");
    // 14: emphasis.
    assert_eq!(show("2*3*4"), "2<i>3</i>4");
    assert_eq!(show("__a_b__"), "<u>a_b</u>");
    // 15: links' forms.
    assert_eq!(show("[a](https://x \"t\")"), "<a!:https://x>a</a>");
    assert_eq!(show("[a](<https://x>)"), "<a!:https://x>a</a>");
    // 16: escapes of other scripts.
    assert_eq!(show("\\é"), "é");
    assert_eq!(show("\\😀"), "😀");
    // 19: images.
    assert_eq!(show("![a](https://x)"), "!<a!:https://x>a</a>");
}

#[test]
fn a_message_of_every_kind_at_once_keeps_every_part() {
    let message = "# Title\n> quote with **bold** and ||spoiler||\n- item `code`\n1. [link](https://a.example)\n```rs\nlet x = 1;\n```\nend";
    assert_eq!(
        show(message),
        "h1:Title | q quote with <b>bold</b> and <sp1>spoiler</sp1> | li0•:item <c>code</c> | \
         li01.:<a!:https://a.example>link</a> | code(rs)[let x = 1;] | end"
    );
}
