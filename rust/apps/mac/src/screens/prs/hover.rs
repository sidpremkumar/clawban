//! The card that shows while the pointer rests on a pull request: its title and what GitHub says about it.

use clawban_domain::pr::list::PrItem;
use clawban_domain::pr::status::{ShownState, shown_state};
use clawban_domain::pr::{PrChecks, PrDetails, PrMergeable, PrReview, PullRequestRef, link};
use clawban_domain::time::Timestamp;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::Chip;
use clawban_kit::ui::icons::{self, glyph};
use rune::{Align, El, Icon, Side, Tx, col, row};

use super::parts::{drawn, known_title, state_mark};
use crate::shell::state::AppState;

/// One fact: its words, its colour if it has one, and its icon.
#[derive(Clone, Debug)]
pub struct Fact {
    pub text: String,
    pub tint: Option<ThemeColor>,
    icon: Option<&'static Icon>,
}

/// The facts worth a glance: state, checks, review, conflicts, and how it will merge.
pub fn facts(theme: &Theme, d: &PrDetails, state: ShownState) -> Vec<Fact> {
    let p = &theme.p;
    let fact = |text: &str, tint, icon| Fact {
        text: text.to_owned(),
        tint: Some(tint),
        icon: Some(icon),
    };
    let drawn = drawn(state);
    let mut out = vec![Fact {
        text: drawn.label().to_owned(),
        tint: Some(drawn.ink(theme)),
        icon: None,
    }];
    if !state.is_live() {
        return out;
    }
    out.extend(match d.checks {
        PrChecks::Passing => Some(fact("Checks passing", p.green, &icons::CHECK_CIRCLE)),
        PrChecks::Failing => Some(fact("Checks failing", p.red_text, &icons::XMARK_CIRCLE)),
        PrChecks::Pending => Some(fact("Checks running", p.amber_text, &icons::CLOCK)),
        PrChecks::None => None,
    });
    out.extend(match d.review {
        PrReview::Approved => Some(fact("Approved", p.green, &icons::CHECKMARK)),
        PrReview::ChangesRequested => {
            Some(fact("Changes requested", p.red_text, &icons::BUBBLE_TEXT))
        }
        PrReview::ReviewRequired => Some(fact("Review required", p.amber_text, &icons::PERSON)),
        PrReview::None => None,
    });
    if d.mergeable == PrMergeable::Conflicting {
        out.push(fact("Conflicts", p.red_text, &icons::WARNING));
    }
    if d.in_merge_queue {
        let text = d.queue_position.map_or_else(
            || "In merge queue".to_owned(),
            |place| format!("In queue · {place}"),
        );
        out.push(fact(&text, p.purple, &icons::MERGE));
    } else if d.auto_merge {
        out.push(Fact {
            text: "Auto-merge".to_owned(),
            tint: None,
            icon: Some(&icons::BOLT),
        });
    }
    out
}

/// "+120 −8", and when it was merged.
pub fn footer(d: &PrDetails, state: ShownState, now: Timestamp) -> Option<String> {
    let mut parts = Vec::new();
    if let (Some(added), Some(removed)) = (d.additions, d.deletions) {
        parts.push(format!("+{added} −{removed}"));
    }
    if let Some(at) = d.merged_at.filter(|_| state == ShownState::Merged) {
        parts.push(format!("merged {} ago", now.since(at).compact()));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The card, under the row with this key.
pub fn card(app: &AppState, theme: &Theme, item: &PrItem, row_key: String) -> El {
    face(app, theme, &item.pr, item.details.as_ref())
        .key("prs-hover-card")
        .on_hover_change(|app: &mut AppState, is_on: bool, _: &mut Tx| {
            let prs = app.prs_mut();
            prs.is_on_card = is_on;
            if !is_on {
                prs.hovered = None;
            }
        })
        .anchored(row_key, Side::Bottom, Align::Start, 4.0)
        .raise()
}

/// What the card says, wherever it hangs.
pub fn face(app: &AppState, theme: &Theme, pr: &PullRequestRef, details: Option<&PrDetails>) -> El {
    let p = &theme.p;
    let state = shown_state((pr, details));
    let repo = link::repository(pr).unwrap_or_default();
    let name = format!("{repo} #{}", pr.number);
    let mut body = col()
        .role("tooltip")
        .label(name.clone())
        .w(300.0)
        .gap(8.0)
        .padding(12.0)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, p.hairline_strong.color())
        .shadow(4.0, 16.0, p.shadow(0.35))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(5.0)
                .child(state_mark(theme, state))
                .child(
                    theme
                        .text(name, TypeRole::Mono, p.text_dim)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                ),
        );
    if let Some(title) = known_title(details) {
        let title = theme.text(title, TypeRole::Title, p.text);
        body = body.child(title.wrap().max_lines(3).w_full());
    }
    let Some(d) = details else {
        return body;
    };
    let chips = facts(theme, d, state).into_iter().map(|fact| {
        let chip = Chip {
            text: fact.text,
            tint: fact.tint,
            icon: fact.icon,
            mono: false,
        };
        chip.build(theme)
    });
    body = body.child(row().w_full().flex_wrap().gap(5.0).children(chips));
    if let Some(branch) = d.head_ref_name.as_ref().filter(|b| !b.is_empty()) {
        body = body.child(
            row()
                .w_full()
                .center_y()
                .gap(4.0)
                .child(glyph(theme, &icons::BRANCH, TypeRole::Micro, p.text_dim))
                .child(
                    theme
                        .text(branch, TypeRole::Mono, p.text_dim)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                ),
        );
    }
    let footer = footer(d, state, app.now());
    body.children(footer.map(|line| theme.text(line, TypeRole::Mono, p.text_faint)))
}
