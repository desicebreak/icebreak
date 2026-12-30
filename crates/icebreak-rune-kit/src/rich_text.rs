//! A message's [`RichText`] drawn as Rune elements. The core parses a
//! message into blocks of styled pieces without knowing the window; this
//! turns each block into one text element, with its spans, links and the
//! pictures that sit in its lines, and stacks the blocks.

use icebreak_app_conversation::{custom_link, unicode_link};
use icebreak_model::chat::CustomEmoji;
use icebreak_text::{
    i18n::tr,
    links,
    mention::{self, Mentioned},
    rich::{self as model, Block, Inline, Item, Kind, Marked, RichText},
    spoiler,
};
use rune::{
    Color, El, InlineAlign, InlineBox, Link, Span, TextHelp, TextStyle, col, el, rich, row, text,
};

use crate::{jumbo, look::rgb, pictures, window::Window};

/// What a message draws its pieces from besides its rich text.
pub(crate) struct Ctx<'a> {
    /// The message's id: spoilers are revealed per message.
    pub item: &'a str,
    /// The text the rich text was parsed from, which its marks point into.
    pub src: &'a str,
    pub marks: &'a [model::Mark],
    pub mentions: &'a [Mentioned],
    pub emoji: &'a [CustomEmoji],
    pub ink: Color,
    /// Tables, task lists and swatches are drawn.
    pub extras: bool,
    /// Its last line ends with "(edited)".
    pub edited: bool,
    /// A message of emoji alone draws them large.
    pub jumbo: bool,
}

/// All of `rich`'s blocks, one under another.
pub(super) fn draw(w: &Window, ctx: &Ctx<'_>, rich: &RichText<'_>) -> El {
    let jumbo = jumbo::alone(rich, ctx);
    let words = blocks(w, ctx, rich, jumbo);
    let last = rich.blocks.last();
    if !ctx.edited || last.is_some_and(|block| ends_edited(ctx, rich, block, jumbo)) {
        return words;
    }
    // Under what no words can follow, such as a code block.
    col().w_full().gap(4.0).child(words).child(
        text(tr("(edited)"))
            .font(w.look.size.small())
            .color(w.look.faint),
    )
}

/// Whether `block` is the message's last and takes "(edited)" at its end.
fn ends_edited(ctx: &Ctx<'_>, rich: &RichText<'_>, block: &Block<'_>, jumbo: bool) -> bool {
    ctx.edited
        && !jumbo
        && !block.quoted
        && matches!(block.kind, Kind::Paragraph)
        && !block
            .inlines
            .iter()
            .any(|inline| matches!(inline.item, Item::Math(_)))
        && rich
            .blocks
            .last()
            .is_some_and(|last| std::ptr::eq(last, block))
}

fn blocks(w: &Window, ctx: &Ctx<'_>, rich: &RichText<'_>, jumbo: bool) -> El {
    if let [block] = rich.blocks.as_slice()
        && !block.quoted
    {
        return block_el(w, ctx, rich, block, jumbo);
    }
    let stack = || col().w_full().gap(4.0);
    let mut body = stack();
    let mut quote: Option<El> = None;
    for block in &rich.blocks {
        let el = block_el(w, ctx, rich, block, jumbo);
        if block.quoted {
            quote = Some(quote.take().unwrap_or_else(stack).child(el));
        } else {
            if let Some(quoted) = quote.take() {
                body = body.child(quoted_el(w, quoted));
            }
            body = body.child(el);
        }
    }
    if let Some(quoted) = quote {
        body = body.child(quoted_el(w, quoted));
    }
    body
}

/// Blocks that were quoted, behind one bar.
fn quoted_el(w: &Window, quoted: El) -> El {
    row()
        .w_full()
        .gap(10.0)
        .child(el().w(3.0).self_stretch().fill(w.look.faint).radius(1.5))
        .child(quoted.shrink().min_w(0.0))
}

fn block_el(w: &Window, ctx: &Ctx<'_>, rich: &RichText<'_>, block: &Block<'_>, jumbo: bool) -> El {
    let look = &w.look;
    let ink = ctx.ink;
    match &block.kind {
        Kind::Code { lang, text, at } => {
            crate::code::block(w, ctx.item, *at as usize, ink, *lang, text)
        }
        Kind::Table(table) => crate::message_table::draw(w, ctx, rich, table),
        Kind::Heading(level) => line(
            w,
            ctx,
            rich,
            &block.inlines,
            look.size.scaled(TextStyle::new(
                match level {
                    1 => 24.0,
                    2 => 20.0,
                    _ => 17.0,
                },
                700.0,
            )),
            ink,
            false,
        ),
        Kind::Subtext => line(
            w,
            ctx,
            rich,
            &block.inlines,
            look.size.small(),
            look.muted,
            false,
        ),
        Kind::Paragraph => paragraph(w, ctx, rich, block, jumbo),
        Kind::Item {
            depth,
            marker,
            task,
        } => {
            let words = line(w, ctx, rich, &block.inlines, look.size.body(), ink, false);
            let gutter = match (task, marker) {
                (Some(done), _) if ctx.extras => checkbox(w, *done),
                (_, model::Marker::Number(number)) => text(format!("{number}."))
                    .font(look.size.body())
                    .color(look.secondary),
                _ => text("•").font(look.size.body()).color(look.secondary),
            };
            row()
                .w_full()
                .gap(6.0)
                .pl(f32::from(*depth) * 18.0 + 4.0)
                .child(el().min_w(14.0).items_end().child(gutter))
                .child(words.shrink().min_w(0.0))
        }
    }
}

/// A task's box, read only.
fn checkbox(w: &Window, done: bool) -> El {
    let look = &w.look;
    let square = el()
        .size(14.0, 14.0)
        .radius(3.0)
        .items_center()
        .fill(if done { look.accent } else { look.raised })
        .border(1.0, if done { look.accent } else { look.faint });
    if done {
        square.child(crate::icons::draw(
            &crate::icons::CHECK,
            10.0,
            look.on_accent,
        ))
    } else {
        square
    }
}

/// One block's inlines as a wrapping, selectable text element.
pub(super) fn line(
    w: &Window,
    ctx: &Ctx<'_>,
    rich: &RichText<'_>,
    inlines: &[Inline<'_>],
    font: TextStyle,
    ink: Color,
    jumbo: bool,
) -> El {
    let mut line = Line::new(w, ctx, rich, ink, font, jumbo);
    for inline in inlines {
        line.add(inline);
    }
    line.element(font, ink)
}

struct Line<'a> {
    w: &'a Window,
    ctx: &'a Ctx<'a>,
    rich: &'a RichText<'a>,
    ink: Color,
    font: TextStyle,
    jumbo: bool,
    text: String,
    spans: Vec<Span>,
    strikes: Vec<(usize, usize, Option<Color>)>,
    links: Vec<Link>,
    boxes: Vec<(usize, InlineBox, El)>,
    /// The Unicode emoji among the words, and how far under the line each is.
    lowered: Vec<(std::ops::Range<usize>, f32)>,
    /// The host a web link leads to, over the link.
    helps: Vec<TextHelp>,
    /// The spoiler whose placeholder was written last, while its text is hidden.
    hidden: u16,
}

impl<'a> Line<'a> {
    fn new(
        w: &'a Window,
        ctx: &'a Ctx<'a>,
        rich: &'a RichText<'a>,
        ink: Color,
        font: TextStyle,
        jumbo: bool,
    ) -> Self {
        Self {
            w,
            ctx,
            rich,
            ink,
            font,
            jumbo,
            text: String::new(),
            spans: Vec::new(),
            strikes: Vec::new(),
            links: Vec::new(),
            boxes: Vec::new(),
            lowered: Vec::new(),
            helps: Vec::new(),
            hidden: 0,
        }
    }

    fn add(&mut self, inline: &Inline<'_>) {
        let look = &self.w.look;
        let mut start = self.text.len();
        let mut span = Span::new(start, start);
        let mut link: Option<String> = None;
        // The Unicode emoji in its words, drawn as large as a custom one.
        let mut emoji = Vec::new();
        let number = inline.style.spoiler;
        if number != 0 {
            let id = spoiler::link(self.ctx.item, usize::from(number) - 1);
            if !self.w.revealed.contains(&id) {
                if self.hidden != number {
                    self.hidden = number;
                    self.text.push_str(spoiler::HIDDEN);
                    // A solid bar, as Discord's: the words are for those who
                    // hear the message read.
                    let span = Span::new(start, self.text.len())
                        .bg(look.cover(), 2.0)
                        .color(look.cover());
                    self.spans.push(span);
                    self.links.push(Link::new(start..self.text.len(), id));
                }
                return;
            }
            span = span.bg(look.chip(), 2.0);
        }
        self.hidden = 0;
        match &inline.item {
            Item::Text(words) => {
                self.text.push_str(words);
                emoji = icebreak_model::emoji::found(words);
                for at in &mut emoji {
                    let id = unicode_link(&words[at.clone()]);
                    *at = start + at.start..start + at.end;
                    // One in a link goes where the link does.
                    if inline.link.is_none() {
                        self.links.push(Link::new(at.clone(), id));
                    }
                }
            }
            Item::Code(code) => {
                if self.ctx.extras
                    && let Some(colour) = model::swatch(code)
                {
                    let slot = InlineBox::new(16.0, 12.0).align(InlineAlign::TextCenter);
                    let dot = el().fill(rgb(colour)).radius(3.0).border(1.0, look.faint);
                    self.boxes.push((start, slot, dot));
                }
                self.text.push_str(code);
                span = span.mono().bg(look.chip(), 2.0);
            }
            Item::Break => self.text.push('\n'),
            Item::Math(tex) => {
                self.text.push_str("$$");
                self.text.push_str(tex);
                self.text.push_str("$$");
            }
            Item::Tag { .. } => return,
            Item::Mark(index) => {
                let Some(mark) = self.ctx.marks.get(*index as usize) else {
                    return;
                };
                let shown = self.ctx.src.get(mark.range()).unwrap_or_default();
                match mark.what {
                    Marked::Mention(which) => {
                        if let Some(mentioned) = self.ctx.mentions.get(which as usize) {
                            span = span.bg(look.accent.alpha(0.22), 2.0).bold();
                            if let Some(colour) = mentioned.color {
                                span = span.color(rgb(colour));
                            }
                            if matches!(
                                mentioned.target,
                                mention::Target::Channel(_) | mention::Target::User(_)
                            ) {
                                link = Some(mention::link(&mentioned.target));
                            }
                        }
                        self.text.push_str(shown);
                    }
                    Marked::Emoji(which) => {
                        let picture = self.ctx.emoji.get(which as usize).and_then(|emoji| {
                            let found =
                                self.w.client.state().pictures.get(emoji.picture.as_str())?;
                            Some((emoji, pictures::image_as(found, pictures::Kind::Emoji)?))
                        });
                        match picture {
                            Some((emoji, img)) => {
                                let side = jumbo::side(self.w.look.size, self.jumbo);
                                let slot =
                                    InlineBox::new(side, side).align(InlineAlign::TextCenter);
                                // Emoji side by side are at one place in the text.
                                let boxes = self.boxes.iter().rev();
                                let beside = boxes.take_while(|(at, ..)| *at == start).count();
                                let item = self.ctx.item;
                                let id = custom_link(&emoji.id);
                                let child = el()
                                    .key(format!("inline-emoji/{item}/{start}/{beside}"))
                                    .size(side, side)
                                    .role("button")
                                    .label(emoji.text.as_str())
                                    .on_press(move |w: &mut Window| {
                                        crate::markdown::follow(w, &id);
                                    })
                                    .child(img.size(side, side));
                                self.boxes.push((start, slot, child));
                                return;
                            }
                            None => {
                                self.text.push_str(shown);
                                span = span.color(look.muted);
                            }
                        }
                    }
                    Marked::Time => {
                        self.text.push_str(shown);
                        span = span.bg(look.chip(), 2.0);
                    }
                    Marked::Command | Marked::Navigation => {
                        self.text.push_str(shown);
                        span = span.bg(look.accent.alpha(0.22), 2.0);
                    }
                }
            }
        }
        let end = self.text.len();
        span.start = start as u32;
        span.end = end as u32;
        let style = inline.style;
        span.italic |= style.italic();
        if style.bold() {
            span = span.bold();
        }
        if style.underline() {
            span.underline = Some(self.ink);
        }
        if style.strike() && end > start {
            self.strikes.push((start, end, Some(self.ink)));
        }
        if let Some(index) = inline.link
            && let Some(found) = self.rich.links.get(index as usize)
        {
            let id = found.id().into_owned();
            let target = mention::target(&id);
            let web = links::openable(&id) || links::masked(&id).is_some();
            if web {
                self.helps.extend(crate::link_tip::help(start..end, &id));
            }
            if target.is_some() {
                span = span.bg(look.accent.alpha(0.22), 2.0).bold();
            } else if web {
                span = span.color(look.link()).underline(look.link());
            }
            if matches!(
                target,
                Some(mention::Target::Channel(_) | mention::Target::User(_))
            ) || web
            {
                link = Some(id);
            }
        }
        if let Some(id) = link
            && end > start
        {
            match self.links.last_mut() {
                Some(last) if last.id == id && last.end as usize == start => last.end = end as u32,
                _ => self.links.push(Link::new(start..end, id)),
            }
        }
        if !self.jumbo {
            for at in emoji {
                self.style(&span, start..at.start);
                self.spans.push(jumbo::inline(&span, at.clone(), self.font));
                start = at.end;
                self.lowered.push((at, jumbo::lowered(self.font)));
            }
        }
        self.style(&span, start..end);
    }

    /// `span`'s look over `range`, if it has one.
    fn style(&mut self, span: &Span, range: std::ops::Range<usize>) {
        let mut part = span.clone();
        (part.start, part.end) = (range.start as u32, range.end as u32);
        if !range.is_empty() && part != Span::new(range.start, range.end) {
            self.spans.push(part);
        }
    }

    /// Ends it with "(edited)", small, as Discord does.
    fn edited(&mut self) {
        let start = self.text.len() + 1;
        self.text.push(' ');
        self.text.push_str(tr("(edited)"));
        let mut span = Span::new(start, self.text.len()).color(self.w.look.faint);
        span.size = Some(self.w.look.size.small().size);
        self.spans.push(span);
    }

    /// The line as a wrapping, selectable text element.
    fn element(self, font: TextStyle, ink: Color) -> El {
        self.finish()
            .font(font)
            .color(ink)
            .selectable(true)
            .wrap()
            .w_full()
    }

    fn finish(self) -> El {
        let mut words = rich(self.text, self.spans);
        if !self.strikes.is_empty() {
            words = words.strikes(self.strikes);
        }
        if !self.lowered.is_empty() {
            words = words.span_baseline_offsets(self.lowered);
        }
        for (at, slot, child) in self.boxes {
            words = words.inline(at, slot, child);
        }
        if self.links.is_empty() {
            return words;
        }
        if !self.helps.is_empty() {
            words = words.text_helps(self.helps);
        }
        for link in self.links {
            words = words.link(link);
        }
        words.on_link(|w: &mut Window, id, _| crate::markdown::follow(w, id))
    }
}

/// A paragraph: its text in one element, or apart around each formula.
fn paragraph(w: &Window, ctx: &Ctx<'_>, rich: &RichText<'_>, block: &Block<'_>, jumbo: bool) -> El {
    let font = if jumbo {
        jumbo::font(w.look.size)
    } else {
        w.look.size.body()
    };
    let inlines = &block.inlines;
    if ends_edited(ctx, rich, block, jumbo) {
        let mut line = Line::new(w, ctx, rich, ctx.ink, font, false);
        for inline in inlines {
            line.add(inline);
        }
        line.edited();
        return line.element(font, ctx.ink);
    }
    if !inlines
        .iter()
        .any(|inline| matches!(inline.item, Item::Math(_)))
    {
        return line(w, ctx, rich, inlines, font, ctx.ink, jumbo);
    }
    let mut stack = col().w_full().gap(4.0);
    let mut from = 0;
    let piece = |stack: El, part: &[Inline<'_>]| {
        let (part, first, last) = trimmed(part);
        if part.is_empty() {
            stack
        } else if first.is_none() && last.is_none() {
            stack.child(line(w, ctx, rich, part, font, ctx.ink, false))
        } else {
            let mut l = Line::new(w, ctx, rich, ctx.ink, font, false);
            let last_idx = part.len() - 1;
            for (i, inline) in part.iter().enumerate() {
                if i == 0
                    && let Some(words) = first
                {
                    let mut adj = inline.clone();
                    adj.item = Item::Text(words);
                    l.add(&adj);
                } else if i == last_idx
                    && let Some(words) = last
                {
                    let mut adj = inline.clone();
                    adj.item = Item::Text(words);
                    l.add(&adj);
                } else {
                    l.add(inline);
                }
            }
            stack.child(l.element(font, ctx.ink))
        }
    };
    for (at, inline) in inlines.iter().enumerate() {
        if let Item::Math(tex) = inline.item {
            stack = piece(stack, &inlines[from..at]);
            stack = stack.child(crate::code::formula(w, ctx.ink, tex));
            from = at + 1;
        }
    }
    piece(stack, &inlines[from..])
}

/// `part` without the spaces and breaks at its ends, returning a borrowed
/// subslice and optional trimmed text for its first and last items.
fn trimmed<'b, 'a>(
    mut part: &'b [Inline<'a>],
) -> (&'b [Inline<'a>], Option<&'a str>, Option<&'a str>) {
    while let Some(last) = part.last() {
        match last.item {
            Item::Break => {}
            Item::Text(words) if words.trim_end().is_empty() => {}
            _ => break,
        }
        part = &part[..part.len() - 1];
    }
    while let Some(first) = part.first() {
        match first.item {
            Item::Break => {}
            Item::Text(words) if words.trim_start().is_empty() => {}
            _ => break,
        }
        part = &part[1..];
    }
    let Some(first_item) = part.first() else {
        return (&[], None, None);
    };
    if part.len() == 1 {
        let first = match first_item.item {
            Item::Text(words) => {
                let cut = words.trim();
                (cut.len() != words.len()).then_some(cut)
            }
            _ => None,
        };
        return (part, first, None);
    }
    let first = match first_item.item {
        Item::Text(words) => {
            let cut = words.trim_start();
            (cut.len() != words.len()).then_some(cut)
        }
        _ => None,
    };
    let last = match part[part.len() - 1].item {
        Item::Text(words) => {
            let cut = words.trim_end();
            (cut.len() != words.len()).then_some(cut)
        }
        _ => None,
    };
    (part, first, last)
}
