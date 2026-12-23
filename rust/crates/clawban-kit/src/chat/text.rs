//! A message's blocks: paragraphs, headings, lists, code, quotes and rules.

use rune::{
    Align, El, InlineAlign, InlineBox, Link, LinkPaint, PopupItem, Span, TextStyle, col, el, icon,
    rich, row,
};

use super::context::ChatCx;
use super::media::media_view;
use super::message::MessageText;
use super::pr_badge::{help, is_bare_reference, short_title};
use super::table::table_view;
use crate::board::PrState;
use crate::markdown::{
    Block, Inline, ListItem, Marker, Piece, PullRequestUrl, Segment, Style, split_media,
};
use crate::theme::ThemeColor;
use crate::tokens::{BOLD, MEDIUM, REGULAR, SEMIBOLD, TypeRole, radius};
use crate::ui::{Button, icons};

const BODY: f32 = 13.5;
/// Between blocks.
const GAP: f32 = 10.0;

/// How a run of inline markdown looks.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub style: TextStyle,
    pub color: ThemeColor,
    pub align: Align,
}

/// Inline markdown made into Rune's text: what is said, how, and where the marks go.
struct Laid {
    inline: Inline,
    spans: Vec<Span>,
    /// Where each link to a known pull request ends, and its state.
    marks: Vec<(usize, PrState)>,
    helps: Vec<Option<String>>,
}

impl<S: 'static> ChatCx<'_, S> {
    /// Reading text: `size` points, with `leading` between its lines on top of the font's own.
    fn reading(&self, size: f32, weight: f32, leading: f32) -> TextStyle {
        let style = self.theme.t.sized(size, weight);
        style.lh((style.size * 1.19).ceil() + leading)
    }

    pub(super) fn body(&self, color: ThemeColor) -> Ink {
        Ink {
            style: self.reading(BODY, REGULAR, 3.0),
            color,
            align: Align::Start,
        }
    }

    fn lay(&self, markdown: &str, style: TextStyle) -> Laid {
        let p = &self.theme.p;
        let mut inline = Inline::parse(markdown);
        let mut spans = Vec::new();
        let mut helps = Vec::new();
        let mut known = Vec::new();
        let (mut labels, mut bare) = (Vec::new(), Vec::new());
        for index in 0..inline.links.len() {
            let link = inline.links[index].clone();
            let pr = PullRequestUrl::parse(&link.url).and_then(|url| {
                let mark = self.lookup.pull_request(&link.url)?;
                (mark.state != PrState::Unknown).then_some((url, mark))
            });
            let Some((url, mark)) = pr else {
                helps.push(Some(link.url));
                continue;
            };
            let title = mark.title.as_deref().filter(|title| !title.is_empty());
            // A bare number says little: the start of the title says more.
            let is_bare = is_bare_reference(&inline.text[link.range]);
            match title.filter(|_| is_bare) {
                Some(title) => labels.push((index, short_title(title))),
                None if is_bare => bare.push(index),
                None => {}
            }
            helps.push(Some(help(&url, mark.state.label(), title)));
            known.push((index, mark.state));
        }
        inline.relabel(&labels);
        for index in bare {
            let range = &inline.links[index].range;
            let span = Span::new(range.start, range.end).mono().weight(MEDIUM);
            spans.push(span.size(style.size * 0.92));
        }
        for (range, kind) in &inline.styles {
            let span = Span::new(range.start, range.end);
            spans.push(match kind {
                Style::Bold => span.weight(BOLD.max(style.weight)),
                Style::Italic => span.italic(),
                Style::Code => span
                    .mono()
                    .size(style.size * 0.9)
                    .color(p.code_foreground.color())
                    .bg(p.ink().faded(0.08), 2.0),
                Style::Strike => continue,
            });
        }
        for link in &inline.links {
            let span = Span::new(link.range.start, link.range.end);
            spans.push(span.color(p.accent.color()));
        }
        let marks = known
            .into_iter()
            .map(|(link, state)| (inline.links[link].range.end, state));
        Laid {
            marks: marks.collect(),
            inline,
            spans,
            helps,
        }
    }

    /// The room a pull request's state takes after its link.
    fn mark_slot(style: TextStyle) -> (f32, f32) {
        let icon = style.size * 0.95;
        (icon, icon + 3.0)
    }

    /// How wide some inline markdown is on lines of its own.
    pub(super) fn ideal_width(&self, markdown: &str, style: TextStyle) -> f32 {
        let laid = self.lay(markdown, style);
        let (width, _) = rune::text::measure(&laid.inline.text, &laid.spans, style, None);
        let marks = Self::mark_slot(style).1 * laid.marks.iter().map(|_| 1.0).sum::<f32>();
        // Inline code is padded, and text is never quite as wide as it is measured.
        (width + marks).ceil() + 2.0
    }

    /// Inline markdown, wrapped, that can be selected and whose links can be pressed.
    pub(super) fn inline(&self, markdown: &str, ink: Ink) -> El {
        let p = &self.theme.p;
        let laid = self.lay(markdown, ink.style);
        let strikes: Vec<_> = laid
            .inline
            .styles
            .iter()
            .filter(|(_, style)| *style == Style::Strike)
            .map(|(range, _)| (range.start, range.end, None))
            .collect();
        let mut text = rich(laid.inline.text, laid.spans)
            .font(ink.style)
            .color(ink.color.color())
            .align(ink.align)
            .wrap()
            .strikes(strikes)
            .selectable(true);
        let hover = LinkPaint::new().underline(p.accent.color());
        let has_links = !laid.inline.links.is_empty();
        for (link, help) in laid.inline.links.into_iter().zip(laid.helps) {
            let mut each = Link::new(link.range, link.url)
                .hover(hover)
                .focused(hover.ring(p.accent.color(), 2.0));
            if let Some(help) = help {
                each = each.help(help);
            }
            text = text.link(each);
        }
        let (size, room) = Self::mark_slot(ink.style);
        for (at, state) in laid.marks {
            let mark = icon(state.icon(), size).color(state.ink(self.theme).color());
            let slot = InlineBox::new(room, size).align(InlineAlign::TextCenter);
            let mark = el()
                .items_center()
                .justify_end()
                .role("img")
                .label(state.label())
                .child(mark);
            text = text.inline(at, slot, mark);
        }
        if has_links {
            self.opens_link(text)
        } else {
            text
        }
    }

    /// Text with its pictures and videos under each other.
    pub(super) fn pieces(&self, markdown: &str, ink: Ink, gap: f32, most: (f32, f32)) -> El {
        let mut pieces = split_media(markdown);
        if let [Piece::Text(text)] = pieces.as_mut_slice() {
            return self.inline(&std::mem::take(text), ink);
        }
        let views = pieces.iter().map(|piece| match piece {
            Piece::Text(text) => self.inline(text, ink),
            Piece::Media(media) => media_view(self, media, most),
        });
        col().gap(gap).min_w(0.0).children(views)
    }

    /// A whole message. `id` names it among the chat's others.
    pub(super) fn message(&self, id: &str, text: &MessageText, segments: &[Segment]) -> El {
        let blocks = segments
            .iter()
            .enumerate()
            .flat_map(|(at, segment)| match segment {
                Segment::Table(table) => vec![table_view(self, &format!("{id}-{at}"), table)],
                Segment::Blocks(blocks) => blocks
                    .iter()
                    .enumerate()
                    .map(|(i, block)| self.block(&format!("{id}-{at}-{i}"), block, at + i == 0))
                    .collect(),
            });
        let source = text.source.clone();
        col()
            .gap(GAP)
            .min_w(0.0)
            // One selection for the whole message, so that a drag goes on past the end of a paragraph.
            .selection_group(true)
            .selection_menu(
                |_: &S, _, menu| {
                    menu.separator()
                        .item(PopupItem::new("copy-message", "Copy Message"))
                },
                move |_: &mut S, _, _, tx| tx.copy(source.clone()),
            )
            .children(blocks)
    }

    fn block(&self, id: &str, block: &Block, first: bool) -> El {
        let p = &self.theme.p;
        match block {
            Block::Paragraph(text) => self.inline(text, self.body(p.text)),
            Block::Media(media) => media_view(self, media, (760.0, 460.0)),
            Block::Heading { level, text } => {
                let (size, above) = match level {
                    1 => (17.0, 6.0),
                    2 => (15.5, 6.0),
                    3 => (14.5, 3.0),
                    _ => (BODY, 3.0),
                };
                let color = if *level >= 4 {
                    p.text.thinned(0.85)
                } else {
                    p.text
                };
                let ink = Ink {
                    style: self.reading(size, SEMIBOLD, 2.0),
                    color,
                    align: Align::Start,
                };
                let heading = self.inline(text, ink).role("heading");
                heading.pt(if first { 0.0 } else { above })
            }
            Block::List(items) => col()
                .role("list")
                .gap(4.0)
                .children(items.iter().map(|item| self.list_item(item))),
            Block::Code { language, code } => self.code(id, language.as_deref(), code),
            Block::Quote(text) => {
                let bar = el()
                    .absolute(0.0, 0.0)
                    .w(2.5)
                    .h_full()
                    .radius(1.25)
                    .fill(p.accent.faded(0.55));
                let quoted = self.narrower(12.0);
                let text = quoted.pieces(text, quoted.body(p.text_dim), 6.0, (760.0, 460.0));
                col().role("blockquote").pl(12.0).child(bar).child(text)
            }
            Block::Rule => el()
                .py(3.0)
                .child(el().w_full().h(1.0).fill(p.hairline_strong.color()))
                .a11y_hidden(),
        }
    }

    fn list_item(&self, item: &ListItem) -> El {
        let p = &self.theme.p;
        let (marker, width, weight, align) = match item.marker {
            Marker::Bullet => (
                ["•", "◦", "▪"][item.level % 3].to_owned(),
                12.0,
                BOLD,
                Align::Center,
            ),
            Marker::Number(number) => (format!("{number}."), 20.0, MEDIUM, Align::End),
        };
        let marker = self
            .theme
            .styled(
                marker,
                crate::tokens::tabular(self.reading(BODY, weight, 3.0)),
                p.text_dim,
            )
            .min_w(self.theme.t.scaled(width))
            .align(align)
            .selectable(true);
        let indent = item.level as f32 * 16.0;
        let inner = self.narrower(indent + self.theme.t.scaled(width) + 6.0);
        let text = inner.pieces(&item.text, inner.body(p.text), 6.0, (760.0, 460.0));
        row()
            .role("listitem")
            .items_start()
            .gap(6.0)
            .pl(indent)
            .child(marker.shrink_by(0.0))
            .child(text.grow(1.0).flex_basis(0.0).min_w(0.0))
    }

    /// Fenced code: on a darker backing, scrolling sideways instead of wrapping.
    fn code(&self, id: &str, language: Option<&str>, code: &str) -> El {
        let (theme, p) = (self.theme, &self.theme.p);
        let style = theme.t.sized(12.0, REGULAR).mono();
        let text = theme
            .styled(
                if code.is_empty() { " " } else { code },
                style.lh(style.size * 1.2 + 2.0),
                p.text,
            )
            .nowrap()
            .selectable(true);
        let copied = self.state.is_copied(id);
        let copy = Button::secondary(if copied { "Copied" } else { "Copy" })
            .key(format!("copy-{id}"))
            .leading(if copied {
                &icons::CHECKMARK
            } else {
                &icons::COPY
            })
            .help("Copy this code");
        let copy = if copied { copy.tint(p.green) } else { copy };
        let copy = copy
            .on_press(self.copies(id, code))
            .build(theme)
            .fill(p.card.color());
        let heading = language.map(|name| {
            theme
                .text(name, TypeRole::Mono, p.text_faint)
                .px(10.0)
                .pt(6.0)
        });
        let scroller = row().key(format!("code-{id}")).w_full().scroll_x().child(
            text.px(10.0)
                .pt(if heading.is_none() { 8.0 } else { 4.0 })
                .pb(8.0)
                .shrink_by(0.0),
        );
        col()
            .w_full()
            .min_w(0.0)
            .radius(radius::MD)
            .fill(p.code_background.color())
            .border(1.0, p.hairline_strong.color())
            .children(heading)
            .child(scroller)
            .child(el().pin(None, Some(5.0), Some(5.0), None).child(copy))
    }

    /// Text in a box that scrolls both ways: a command, or what it printed.
    pub(super) fn output(&self, id: &str, text: &str, color: ThemeColor) -> El {
        let p = &self.theme.p;
        let text = self
            .theme
            .text(text, TypeRole::Mono, color)
            .nowrap()
            .selectable(true);
        col()
            .w_full()
            .radius(radius::MD)
            .fill(p.code_background.color())
            .border(1.0, p.hairline.color())
            .child(
                col()
                    .key(format!("output-{id}"))
                    .w_full()
                    .max_h(220.0)
                    .scroll_xy()
                    .child(text.padding(8.0).shrink_by(0.0)),
            )
    }
}
