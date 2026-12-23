//! One thread: what it asks, then its transcript. Read-only.

use std::collections::HashSet;

use clawban_domain::chat::activity::{ActivitySummary, Block, group};
use clawban_domain::chat::provenance::Note;
use clawban_domain::chat::transcript::{Item, ItemKind, ItemStatus, Tool};
use clawban_integrations::t3::db::threads::ThreadRow;
use clawban_integrations::t3::requests::{Form, PendingRequest, Question, RequestKind};
use rune::{El, col, row, text};
use rune_kit::{Badge, BadgeVariant, Kit};

use super::source::Opened;
use super::{faint, scrolling, status_badge};

/// Longest text shown of a message or an output.
const LONGEST: usize = 600;

pub fn view(thread: &ThreadRow, about: &str, opened: &Opened, k: &Kit) -> El {
    let title = text(thread.title.as_str())
        .key("detail-title")
        .role("heading")
        .font(k.ty.body_medium)
        .color(k.c.text_base)
        .wrap();
    let status = opened.latest_run.unwrap_or(thread.status);
    let requests = opened.requests.iter().map(|request| waiting(request, k));
    let items: Vec<Item> = opened.items.iter().map(|item| item.item.clone()).collect();
    let mut blocks: Vec<El> = group(&items, &HashSet::new())
        .iter()
        .map(|block| match block {
            Block::Item(item) => item_row(item, k),
            Block::Activity(run) => activity(run, k),
        })
        .collect();
    if blocks.is_empty() {
        blocks.push(faint("Nothing has happened in this thread yet.", k).key("no-items"));
    }
    scrolling("detail")
        .grow(1.0)
        .min_w(0.0)
        .gap(14.0)
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(title)
                .child(faint(about, k).wrap())
                .child(status_badge(status, k)),
        )
        .children(requests)
        .child(
            col()
                .key("transcript")
                .role("list")
                .w_full()
                .gap(10.0)
                .children(blocks),
        )
}

/// A request that waits for the user, with the answers it takes.
fn waiting(request: &PendingRequest, k: &Kit) -> El {
    let kind = match request.kind {
        RequestKind::Approval => "Needs approval",
        RequestKind::Question => "Question",
        RequestKind::Secret => "Needs a secret",
        RequestKind::Link => "Needs a link",
    };
    let badge = Badge::new(kind).variant(BadgeVariant::Warning).build(k);
    let lines = match &request.form {
        Form::Approval(approval) => {
            let mut lines = vec![strong(approval.question(), k), plain(&approval.prompt, k)];
            lines.extend(approval.reason.as_deref().map(|why| muted(why, k)));
            lines.extend(approval.options.iter().map(|o| option(&o.label, None, k)));
            lines
        }
        Form::Questions(form) => form.questions.iter().map(|q| question(q, k)).collect(),
        Form::Secret(secret) => vec![strong(&secret.label, k), muted(&secret.reason, k)],
        Form::InT3 => vec![strong(&request.title, k)],
    };
    col()
        .key(format!("request-{}", request.id))
        .role("group")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(12.0)
        .radius(8.0)
        .fill(k.c.bg_deep)
        .child(row().child(badge.key("request-kind")))
        .children(lines)
        .child(faint("Answer it in T3 Code. This pane only reads.", k).wrap())
}

fn question(question: &Question, k: &Kit) -> El {
    let options = question.options.iter();
    col()
        .key(format!("question-{}", question.id))
        .w_full()
        .gap(4.0)
        .child(strong(&question.text, k))
        .children(options.map(|o| option(&o.label, o.detail.as_deref(), k)))
}

fn option(label: &str, detail: Option<&str>, k: &Kit) -> El {
    let words = match detail {
        Some(detail) => format!("• {label}: {detail}"),
        None => format!("• {label}"),
    };
    plain(&words, k)
}

/// A run of work: its folded line, and the steps in it.
fn activity(run: &[&Item], k: &Kit) -> El {
    let summary = ActivitySummary::of(run);
    let failed = (summary.failed > 0).then(|| format!("{} failed", summary.failed));
    let line: Vec<_> = [Some(summary.text), summary.detail, failed]
        .into_iter()
        .flatten()
        .collect();
    let first = run.first().map(|item| item.id.to_string());
    col()
        .key(format!("activity-{}", first.unwrap_or_default()))
        .role("listitem")
        .w_full()
        .gap(6.0)
        .child(faint(line.join(" · "), k).key("activity-line").wrap())
        .child(
            col()
                .w_full()
                .gap(6.0)
                .pl(12.0)
                .children(run.iter().map(|item| item_row(item, k))),
        )
}

fn item_row(item: &Item, k: &Kit) -> El {
    let (who, lines) = match &item.kind {
        ItemKind::Message {
            is_user,
            text,
            images,
            from_agent,
        } => {
            let note = Note::parse(text, *from_agent);
            let who = match &note {
                Some(note) => note.kind.label(),
                None if *is_user => "You",
                None => "Agent",
            };
            let body = note.as_ref().map_or(text.as_str(), |note| &note.body);
            let images = images
                .iter()
                .map(|image| muted(&format!("Image: {}", image.name), k));
            (who, std::iter::once(plain(body, k)).chain(images).collect())
        }
        ItemKind::Reasoning(thought) => ("Thinking", vec![muted(thought, k)]),
        ItemKind::Tool(tool) => ("Tool", tool_lines(tool, item.status, k)),
        ItemKind::Request(asked) => ("Request", vec![plain(asked, k)]),
        ItemKind::Notice { text, is_error } => {
            let color = if *is_error {
                k.c.danger.fg
            } else {
                k.c.text_muted
            };
            let who = if *is_error { "Error" } else { "Notice" };
            (who, vec![muted(text, k).color(color)])
        }
    };
    let who = match item.status {
        ItemStatus::Waiting => format!("{who} · waiting"),
        status if item.streaming || status.is_live() => format!("{who} · under way"),
        ItemStatus::Failed => format!("{who} · failed"),
        _ => who.to_owned(),
    };
    col()
        .key(item.id.to_string())
        .role("listitem")
        .w_full()
        .gap(2.0)
        .child(faint(who, k).key("who"))
        .children(lines)
}

/// The call, and what it said when it failed.
fn tool_lines(tool: &Tool, status: ItemStatus, k: &Kit) -> Vec<El> {
    let mut lines = vec![plain(&tool.summary, k)];
    let output = tool.output.as_deref().filter(|_| status.is_bad());
    lines.extend(output.map(|output| muted(output, k)));
    lines
}

fn strong(words: &str, k: &Kit) -> El {
    text(cut(words))
        .font(k.ty.ui_medium)
        .color(k.c.text_base)
        .wrap()
}

fn plain(words: &str, k: &Kit) -> El {
    text(cut(words)).font(k.ty.ui).color(k.c.text_base).wrap()
}

fn muted(words: &str, k: &Kit) -> El {
    text(cut(words))
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap()
}

fn cut(words: &str) -> String {
    match words.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &words[..end]),
        None => words.to_owned(),
    }
}
