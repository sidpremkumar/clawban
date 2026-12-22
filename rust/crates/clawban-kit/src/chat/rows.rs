//! The rows of a transcript. What the user said is a bubble on the right; what the agent says is plain text across the
//! chat, since that is what the chat is read for. All other work is quiet lines that unfold.

use std::f32::consts::FRAC_PI_2;

use rune::{El, Icon, col, el, icon, row};

use super::context::{ALL, ChatCx, NOTE, WORK};
use super::media::image_strip;
use super::message::MessageText;
use super::model::{
    ActivitySummary, ChatBlock, ChatImage, ChatItem, ItemKind, ItemStatus, NoteKind, RequestKind,
    Speaker, ToolCall,
};
use crate::effects::{pulse_dot, spinner};
use crate::markdown::Inline;
use crate::theme::ThemeColor;
use crate::tokens::{SEMIBOLD, TypeRole, radius};
use crate::ui::{Button, icons};

/// Room left beside a message of the user's.
const BESIDE: f32 = 40.0;
/// How far what a line unfolds is set in.
const RAIL: f32 = 14.0;

/// A chat, from its first message to its last.
pub fn transcript<S: 'static>(cx: &ChatCx<'_, S>, blocks: &[ChatBlock]) -> El {
    let rows = blocks.iter().map(|block| chat_block(cx, block));
    col()
        .role("log")
        .label("Chat")
        .w_full()
        .gap(12.0)
        .children(rows)
}

/// One message, or the work between two.
pub fn chat_block<S: 'static>(cx: &ChatCx<'_, S>, block: &ChatBlock) -> El {
    let view = match block {
        ChatBlock::Item(item) => item_view(cx, item),
        // One step is its own line: folding it again would only add a click.
        ChatBlock::Activity { items, .. } if items.len() == 1 => {
            col().children(items.iter().map(|item| item_view(cx, item)))
        }
        ChatBlock::Activity { summary, items } => activity(cx, block.id(), summary, items),
    };
    view.w_full().key(format!("chat-{}", block.id()))
}

fn item_view<S: 'static>(cx: &ChatCx<'_, S>, item: &ChatItem) -> El {
    match &item.kind {
        ItemKind::Message {
            speaker,
            text,
            images,
        } => message(cx, item, *speaker, text, images),
        ItemKind::Note {
            kind,
            summary,
            body,
        } => note(cx, &item.id, *kind, summary, body),
        ItemKind::Reasoning(text) => reasoning(cx, item, text),
        ItemKind::Tool(call) => tool(cx, item, call),
        ItemKind::Request { kind, text, form } => {
            request(cx, *kind, text, item.status == ItemStatus::Waiting, *form)
        }
        ItemKind::Notice { text, error } => notice(cx, text, *error),
    }
}

fn message<S: 'static>(
    cx: &ChatCx<'_, S>,
    item: &ChatItem,
    speaker: Speaker,
    text: &MessageText,
    images: &[ChatImage],
) -> El {
    let (theme, p) = (cx.theme, &cx.theme.p);
    let is_user = speaker == Speaker::User;
    let strip = (!images.is_empty()).then(|| image_strip(cx, images, is_user));
    let words = |cx: &ChatCx<'_, S>, short: bool| {
        let segments = text
            .excerpt
            .as_ref()
            .filter(|_| short)
            .unwrap_or(&text.segments);
        let live = item.is_live().then(|| pulse_dot(p.accent, 5.0).mb(6.0));
        row()
            .items_end()
            .gap(4.0)
            .min_w(0.0)
            .child(cx.message(&item.id, text, segments).shrink_by(1.0))
            .children(live)
    };
    let has_words = !text.is_empty() || item.is_live();
    if !is_user {
        let link = text.footer.as_ref().map(|link| {
            let button = Button::secondary(link.label()).on_press(cx.presses_link(link.url()));
            row().child(button.build(theme))
        });
        return col()
            .gap(8.0)
            .children(strip)
            .children(has_words.then(|| words(cx, false).w_full()))
            .children(link);
    }
    let id = format!("{ALL}{}", item.id);
    let all = cx.state.is_unfolded(&id);
    let more = text.excerpt.is_some().then(|| {
        let label = if all { "Show less" } else { "Show all" };
        let words = theme.strong(label, TypeRole::Meta, p.accent);
        let button = el()
            .key(id.clone())
            .role("button")
            .expanded(all)
            .self_start()
            .radius(radius::SM)
            .focusable(true)
            .press_on_return()
            .on_press(cx.toggles(&id))
            .child(words);
        theme.ring(button)
    });
    let bubble = has_words.then(|| {
        col()
            .gap(8.0)
            .max_w((cx.width - BESIDE).max(0.0))
            .px(12.0)
            .py(8.0)
            .radius(radius::LG)
            .fill(p.accent.faded(if p.dark { 0.16 } else { 0.12 }))
            .border(1.0, p.accent.faded(0.28))
            .child(words(&cx.narrower(BESIDE + 26.0), !all))
            .children(more)
    });
    col().items_end().gap(6.0).children(strip).children(bubble)
}

/// A line that may unfold.
struct Fold<'f> {
    id: &'f str,
    /// What a screen reader calls it.
    label: String,
    help: Option<&'static str>,
    can_unfold: bool,
    content: Vec<El>,
}

impl Fold<'_> {
    /// The line, and `inside` under it along a thin rail while it is open.
    fn build<S: 'static>(
        self,
        cx: &ChatCx<'_, S>,
        inside: impl FnOnce(&ChatCx<'_, S>) -> El,
    ) -> El {
        let (theme, p) = (cx.theme, &cx.theme.p);
        let open = self.can_unfold && cx.state.is_unfolded(self.id);
        let mut line = row()
            .w_full()
            .center_y()
            .gap(6.0)
            .py(2.0)
            .radius(radius::SM)
            .hover_group()
            .children(self.content);
        if self.can_unfold {
            let turn = if open { FRAC_PI_2 } else { 0.0 };
            let chevron = icon(&icons::CHEVRON_RIGHT, theme.t.icon_size(TypeRole::Micro))
                .color(p.text_dim.color())
                .rotate(turn)
                .group_opacity(if open { 1.0 } else { 0.5 }, 1.0)
                .a11y_hidden();
            line = theme
                .ring(line.child(chevron))
                .key(format!("fold-{}", self.id))
                .role("button")
                .label(self.label)
                .expanded(open)
                .focusable(true)
                .press_on_return()
                .on_press(cx.toggles(self.id));
            if let Some(help) = self.help {
                line = line.help(help);
            }
        }
        let inside = open.then(|| {
            let rail = el()
                .absolute(5.0, 0.0)
                .w(1.0)
                .h_full()
                .fill(p.hairline_strong.color())
                .a11y_hidden();
            let inside = inside(&cx.narrower(RAIL)).min_w(0.0);
            col().pl(RAIL).child(rail).child(inside)
        });
        col().w_full().gap(5.0).child(line).children(inside)
    }
}

impl<S: 'static> ChatCx<'_, S> {
    /// A quiet line's words, which light up with it.
    fn quiet(&self, words: impl Into<String>, color: ThemeColor) -> El {
        let text = self.theme.text(words, TypeRole::Meta, color);
        text.group_color(self.theme.p.text.color())
    }

    fn small_icon(&self, which: &'static Icon, color: ThemeColor) -> El {
        let size = self.theme.t.icon_size(TypeRole::Micro);
        let glyph = icon(which, size).color(color.color());
        el().w(14.0)
            .center()
            .shrink_by(0.0)
            .a11y_hidden()
            .child(glyph)
    }

    /// Markdown on one line: its code in monospace, nothing to press.
    fn one_line(&self, markdown: &str) -> El {
        let p = &self.theme.p;
        let style = self.theme.t.font(TypeRole::Meta);
        let inline = Inline::parse(markdown);
        let code = inline.styles.iter().map(|(range, kind)| {
            let span = rune::Span::new(range.start, range.end);
            match kind {
                crate::markdown::Style::Code => span.mono().size(style.size * 0.95),
                crate::markdown::Style::Bold => span.weight(SEMIBOLD),
                _ => span,
            }
        });
        rune::rich(inline.text.replace('\n', " "), code.collect())
            .font(style)
            .color(p.text_dim.color())
            .group_color(p.text.color())
            .min_w(0.0)
            .shrink_by(1.0)
    }
}

fn activity<S: 'static>(
    cx: &ChatCx<'_, S>,
    id: &str,
    summary: &ActivitySummary,
    items: &[ChatItem],
) -> El {
    let (theme, p) = (cx.theme, &cx.theme.p);
    let fold = format!("{WORK}{id}");
    let figure = |words: String, color| {
        let text = theme.text(words, TypeRole::Mono, color);
        text.shrink_by(0.0)
    };
    let failed = (summary.failed > 0).then(|| format!("· {} failed", summary.failed));
    let mut content = Vec::new();
    if summary.live {
        content.push(spinner(p.blue.color(), 9.0, 1.4));
    }
    if summary.from_clawban {
        content.push(cx.small_icon(NoteKind::Clawban.icon(), p.text_dim));
    }
    content.push(cx.one_line(&summary.text).truncate());
    content.extend(
        summary
            .detail
            .as_ref()
            .map(|detail| figure(format!("· {detail}"), p.text_faint)),
    );
    content.extend(failed.clone().map(|failed| figure(failed, p.red_text)));
    let said = [
        Some(Inline::plain(&summary.text)),
        summary.detail.clone(),
        failed,
    ];
    let said: Vec<String> = said.into_iter().flatten().collect();
    let fold = Fold {
        id: &fold,
        label: said.join(" "),
        help: Some(if cx.state.is_unfolded(&fold) {
            "Hide the steps"
        } else {
            "Show the steps"
        }),
        can_unfold: true,
        content,
    };
    fold.build(cx, |cx| {
        col()
            .gap(4.0)
            .children(items.iter().map(|item| item_view(cx, item)))
    })
}

fn note<S: 'static>(
    cx: &ChatCx<'_, S>,
    id: &str,
    kind: NoteKind,
    summary: &str,
    body: &MessageText,
) -> El {
    let (theme, p) = (cx.theme, &cx.theme.p);
    let fold = format!("{NOTE}{id}");
    let open = cx.state.is_unfolded(&fold);
    let name = theme
        .strong(kind.label(), TypeRole::Meta, p.text_dim)
        .group_color(p.text.color());
    let mut content = vec![cx.small_icon(kind.icon(), p.text_dim), name.shrink_by(0.0)];
    if !open {
        content.push(cx.quiet(summary, p.text_faint).truncate().min_w(0.0));
    }
    let fold = Fold {
        id: &fold,
        label: format!("{}: {summary}", kind.label()),
        help: Some(if open {
            "Collapse"
        } else {
            "Show the whole message"
        }),
        can_unfold: true,
        content,
    };
    fold.build(cx, |cx| cx.message(id, body, &body.segments).opacity(0.85))
}

fn reasoning<S: 'static>(cx: &ChatCx<'_, S>, item: &ChatItem, text: &str) -> El {
    let (theme, p) = (cx.theme, &cx.theme.p);
    let words = if item.is_live() {
        "Thinking…"
    } else {
        "Thought"
    };
    let mut content = vec![
        cx.small_icon(&icons::BRAIN, p.text_dim),
        cx.quiet(words, p.text_dim),
    ];
    if item.is_live() {
        content.push(spinner(p.blue.color(), 8.0, 1.4));
    }
    let fold = Fold {
        id: &item.id,
        label: words.to_owned(),
        help: None,
        can_unfold: !text.is_empty(),
        content,
    };
    fold.build(cx, |_| {
        theme
            .text(text, TypeRole::Meta, p.text_dim)
            .wrap()
            .selectable(true)
    })
}

fn tool<S: 'static>(cx: &ChatCx<'_, S>, item: &ChatItem, call: &ToolCall) -> El {
    let p = &cx.theme.p;
    let details = call.details();
    let mut content = vec![
        cx.small_icon(call.kind.icon(), p.text_dim),
        cx.one_line(&call.summary).truncate_middle(),
    ];
    // Done is what is normal; only what isn't gets a mark.
    let (mark, said) = match item.status {
        ItemStatus::Done => (None, ""),
        ItemStatus::Running => (Some(spinner(p.blue.color(), 9.0, 1.4)), ", running"),
        ItemStatus::Waiting => (Some(pulse_dot(p.amber, 6.0)), ", waiting"),
        ItemStatus::Failed => (
            Some(cx.small_icon(&icons::XMARK_CIRCLE_FILL, p.red_text)),
            ", failed",
        ),
        ItemStatus::Stopped => (
            Some(cx.small_icon(&icons::STOP_CIRCLE, p.text_faint)),
            ", stopped",
        ),
    };
    content.extend(mark);
    let fold = Fold {
        id: &item.id,
        label: format!("{}{said}", Inline::plain(&call.summary)),
        help: None,
        can_unfold: !details.is_empty(),
        content,
    };
    fold.build(cx, |cx| {
        let boxes = details.iter().enumerate().map(|(at, (text, is_output))| {
            let color = if *is_output { p.text_dim } else { p.text };
            cx.output(&format!("{}-{at}", item.id), text, color)
        });
        col().gap(6.0).children(boxes)
    })
}

fn request<S: 'static>(
    cx: &ChatCx<'_, S>,
    kind: RequestKind,
    text: &str,
    waiting: bool,
    form: Option<usize>,
) -> El {
    let (theme, p) = (cx.theme, &cx.theme.p);
    let (label, ink) = if waiting {
        (kind.waiting_label(), p.amber_text)
    } else {
        (kind.done_label(text), p.text_dim)
    };
    let line = |which: &'static Icon, words: El, role: TypeRole, ink: ThemeColor| {
        let glyph = icon(which, theme.t.icon_size(role)).color(ink.color());
        row()
            .center_y()
            .gap(5.0)
            .child(glyph.a11y_hidden())
            .child(words)
    };
    let heading = line(
        kind.icon(),
        theme.strong(label, TypeRole::Meta, ink),
        TypeRole::Meta,
        ink,
    );
    let body: Vec<El> = match form.filter(|_| waiting) {
        // The form under the chat says the rest.
        Some(count) => {
            let words = match (kind, count) {
                (RequestKind::Approval, _) => "Approve or decline below".to_owned(),
                (RequestKind::Secret, _) => "Enter it below".to_owned(),
                (_, 0 | 1) => "Answer the question below".to_owned(),
                (_, count) => format!("Answer the {count} questions below"),
            };
            let words = theme.text(words, TypeRole::Body, p.text);
            vec![line(&icons::ARROW_DOWN, words, TypeRole::Body, p.text)]
        }
        None => {
            let said = theme
                .text(text, TypeRole::Body, p.text)
                .wrap()
                .selectable(true);
            let only = "This one can only be answered in T3.";
            let only = waiting.then(|| theme.text(only, TypeRole::Meta, p.text_dim).wrap());
            std::iter::once(said).chain(only).collect()
        }
    };
    col()
        .gap(4.0)
        .padding(10.0)
        .radius(radius::LG)
        .fill(p.amber.faded(if waiting { 0.10 } else { 0.04 }))
        .border(1.0, p.amber.faded(if waiting { 0.40 } else { 0.18 }))
        .child(heading)
        .children(body)
}

fn notice<S: 'static>(cx: &ChatCx<'_, S>, text: &str, error: bool) -> El {
    let (theme, p) = (cx.theme, &cx.theme.p);
    let (which, tint, ink) = if error {
        (&icons::WARNING_FILL, p.red_text, p.red_text)
    } else {
        (&icons::INFO, p.text_faint, p.text_dim)
    };
    let glyph = icon(which, theme.t.icon_size(TypeRole::Meta)).color(tint.color());
    let words = theme
        .text(text, TypeRole::Meta, ink)
        .wrap()
        .selectable(true);
    row()
        .items_start()
        .gap(6.0)
        .pl(4.0)
        .child(glyph.shrink_by(0.0).a11y_hidden())
        .child(words.min_w(0.0))
}
