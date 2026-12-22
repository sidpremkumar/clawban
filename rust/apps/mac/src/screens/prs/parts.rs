//! The marks a pull request is drawn with, here, on the board and in PR Review.

use clawban_domain::color::HexColor;
use clawban_domain::pr::labels::Label;
use clawban_domain::pr::list::{PrFilter, PrItem};
use clawban_domain::pr::status::ShownState;
use clawban_domain::pr::{PrChecks, PrDetails, PrReview};
use clawban_kit::board::PrState;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Chip, status_dot};
use rune::{El, el, row};
use std::rc::Rc;

/// A pull request in a list, and the key of its row there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub key: Rc<str>,
    pub item: PrItem,
}

impl Row {
    pub fn new(list: &str, item: PrItem) -> Self {
        let key = format!("{list}-{}", item.pr.url).into();
        Self { key, item }
    }

    pub fn all(list: &str, items: Vec<PrItem>) -> Vec<Self> {
        let rows = items.into_iter().map(|item| Self::new(list, item));
        rows.collect()
    }
}

/// The kit's name for a state, which knows its icon and colour.
pub const fn drawn(state: ShownState) -> PrState {
    match state {
        ShownState::Open => PrState::Open,
        ShownState::Draft => PrState::Draft,
        ShownState::Merged => PrState::Merged,
        ShownState::Closed => PrState::Closed,
        ShownState::Unknown => PrState::Unknown,
    }
}

pub fn state_mark(theme: &Theme, state: ShownState) -> El {
    let state = drawn(state);
    glyph(theme, state.icon(), TypeRole::Meta, state.ink(theme))
        .shrink_by(0.0)
        .help(state.label())
}

pub fn known_title(details: Option<&PrDetails>) -> Option<&str> {
    details.map(|d| d.title.as_str()).filter(|t| !t.is_empty())
}

pub fn review_chip(theme: &Theme, review: PrReview) -> Option<El> {
    let p = &theme.p;
    let chip = match review {
        PrReview::Approved => Chip::new("Approved").tint(p.green).icon(&icons::CHECKMARK),
        PrReview::ChangesRequested => Chip::new("Changes")
            .tint(p.amber)
            .icon(&icons::ARROW_UTURN_LEFT),
        PrReview::ReviewRequired => Chip::new("Review").tint(p.amber).icon(&icons::EYE),
        PrReview::None => return None,
    };
    Some(chip.build(theme))
}

/// Its place in the merge queue, while it is there.
pub fn queue_chip(theme: &Theme, details: &PrDetails) -> Option<El> {
    let words = details.queue_position.map_or_else(
        || "In merge queue".to_owned(),
        |at| format!("In merge queue #{at}"),
    );
    let chip = Chip::new(words).tint(theme.p.purple).icon(&icons::MERGE);
    details.in_merge_queue.then(|| chip.build(theme))
}

/// It merges by itself once it can, and isn't in the queue yet.
pub fn auto_merge_chip(theme: &Theme, details: &PrDetails) -> Option<El> {
    let chip = Chip::new("Auto-merge").icon(&icons::BOLT);
    (details.auto_merge && !details.in_merge_queue).then(|| chip.build(theme))
}

/// What GitHub says about a pull request, as a row has it: the queue, its review, its checks and its size.
pub fn facts(theme: &Theme, details: &PrDetails, state: ShownState) -> Vec<El> {
    let mut facts = Vec::new();
    if state == ShownState::Open {
        facts.extend(queue_chip(theme, details));
        facts.extend(review_chip(theme, details.review));
        facts.extend(auto_merge_chip(theme, details));
    }
    if state.is_live() {
        facts.push(checks_dot(theme, details.checks));
    }
    if let (Some(added), Some(removed)) = (details.additions, details.deletions) {
        facts.push(size(theme, added, removed));
    }
    facts
}

/// The colour of a filter's tab.
pub fn tint(theme: &Theme, filter: PrFilter) -> ThemeColor {
    let p = &theme.p;
    match filter {
        PrFilter::All => p.blue,
        PrFilter::Open => p.green,
        PrFilter::NeedsReview => p.amber,
        PrFilter::Failing => p.red,
        PrFilter::Merged => p.purple,
        PrFilter::Closed => p.text_dim,
    }
}

pub const fn checks_words(checks: PrChecks) -> &'static str {
    match checks {
        PrChecks::Passing => "Checks passing",
        PrChecks::Failing => "Checks failing",
        PrChecks::Pending => "Checks pending",
        PrChecks::None => "No checks",
    }
}

pub fn checks_dot(theme: &Theme, checks: PrChecks) -> El {
    let p = &theme.p;
    let color = match checks {
        PrChecks::Passing => Some(p.green),
        PrChecks::Failing => Some(p.red),
        PrChecks::Pending => Some(p.amber),
        PrChecks::None => None,
    };
    let dot = color.map_or_else(
        || {
            el().size(7.0, 7.0)
                .radius(3.5)
                .border(1.0, p.text_faint.color())
        },
        |color| status_dot(color, 7.0),
    );
    let words = checks_words(checks);
    row()
        .size(12.0, 12.0)
        .shrink_by(0.0)
        .center()
        .role("img")
        .label(words)
        .help(words)
        .child(dot)
}

/// "+12 −3"
pub fn size(theme: &Theme, added: u64, removed: u64) -> El {
    let mono = |text: String, color: ThemeColor| {
        theme
            .text(text, TypeRole::Mono, color.with_alpha(0.9))
            .shrink_by(0.0)
    };
    row()
        .gap(3.0)
        .shrink_by(0.0)
        .child(mono(format!("+{added}"), theme.p.green))
        .child(mono(format!("−{removed}"), theme.p.red_text))
}

/// A label's colour, light or dark enough to be read on the canvas.
pub fn label_color(theme: &Theme, color: Option<HexColor>) -> ThemeColor {
    let [r, g, b] = color.map_or([0.53; 3], |c| c.rgb.map(|part| f64::from(part) / 255.0));
    let towards = if theme.p.dark {
        ThemeColor::WHITE
    } else {
        ThemeColor::BLACK
    };
    ThemeColor::rgb(r, g, b).ensuring_contrast(theme.p.canvas, 4.5, towards)
}

pub fn label_chip(theme: &Theme, label: &Label) -> El {
    let tint = label_color(theme, label.color);
    row()
        .shrink_by(0.0)
        .px(6.0)
        .py(2.0)
        .radius(radius::SM)
        .fill(tint.faded(if theme.p.dark { 0.14 } else { 0.12 }))
        .border(0.5, tint.faded(0.28))
        .child(
            theme
                .text(&label.name, TypeRole::Micro, tint)
                .max_lines(1)
                .truncate()
                .max_w(140.0),
        )
}
