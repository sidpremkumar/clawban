//! Pull requests a coordinator asked Clawban to watch: what counts as news, when to tell it, and the message. Reading
//! them and sending the message is the engine's.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::ids::{PrId, RepoId};
use super::{PrChecks, PrDetails, PrMergeable, PrReview, PrState};
use crate::chat::fence::Fence;
use crate::chat::text::one_line;
use crate::ids::{CardId, ThreadId};
use crate::time::{Span, Timestamp};

/// A pull request a board's coordinator asked Clawban to watch until it merges or closes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrWatch {
    /// `https://github.com/owner/repo/pull/N`.
    pub url: String,
    pub number: u64,
    /// The coordinator thread that asked, and that hears about it.
    #[serde(rename = "threadID")]
    pub thread_id: ThreadId,
    pub since: Timestamp,
    /// What the watcher promised, in its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What the watcher was last told. `None`: nothing is known yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reported: Option<PrWatchSnapshot>,
    /// The card on this board whose pull request it is.
    #[serde(rename = "cardID", default, skip_serializing_if = "Option::is_none")]
    pub card_id: Option<CardId>,
}

/// The parts of a pull request a watcher hears about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrWatchSnapshot {
    pub state: PrState,
    pub is_draft: bool,
    pub review: PrReview,
    pub checks: PrChecks,
    pub conflicting: bool,
    pub in_merge_queue: bool,
}

impl From<&PrDetails> for PrWatchSnapshot {
    fn from(d: &PrDetails) -> Self {
        Self {
            state: d.state,
            is_draft: d.is_draft,
            review: d.review,
            checks: d.checks,
            conflicting: d.mergeable == PrMergeable::Conflicting,
            in_merge_queue: d.in_merge_queue,
        }
    }
}

impl PrWatchSnapshot {
    /// Open, not a draft, approved (or no review needed), checks passing (or none), no conflicts and not queued:
    /// someone can press merge.
    pub fn is_ready_to_merge(&self) -> bool {
        self.state == PrState::Open
            && !self.is_draft
            && matches!(self.review, PrReview::Approved | PrReview::None)
            && matches!(self.checks, PrChecks::Passing | PrChecks::None)
            && !self.conflicting
            && !self.in_merge_queue
    }
}

/// How long a state must hold before it is told. Right after a push GitHub briefly reports only the first checks, all
/// green, before the rest register.
pub const SETTLE: Span = Span::seconds(90);
/// The longest a message to the captain waits for its chat to go quiet.
pub const MAX_HOLD: Span = Span::minutes(10);
/// How long to wait after a message couldn't be sent.
pub const RETRY: Span = Span::minutes(2);
/// Watches end by themselves after this.
pub const EXPIRY: Span = Span::days(14);
/// Most watches on one board.
pub const LIMIT: usize = 30;

/// Something that happened to a watched pull request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WatchChange {
    Merged,
    Closed,
    Approved,
    ChangesRequested,
    ChecksPassing,
    ChecksFailing,
    Conflicts,
    Queued,
    ReadyToMerge,
}

impl WatchChange {
    pub const fn text(self) -> &'static str {
        match self {
            Self::Merged => "merged",
            Self::Closed => "closed without merging",
            Self::Approved => "approved",
            Self::ChangesRequested => "changes requested",
            Self::ChecksPassing => "checks passing",
            Self::ChecksFailing => "checks failing",
            Self::Conflicts => "merge conflicts",
            Self::Queued => "entered the merge queue",
            Self::ReadyToMerge => "ready to merge",
        }
    }
}

/// What a watcher should hear, from what it was last told to now. When it knows nothing yet, only what needs someone
/// to act is news; that a pull request still waits isn't.
pub fn changes(old: Option<&PrWatchSnapshot>, new: &PrWatchSnapshot) -> Vec<WatchChange> {
    let was = |state| old.is_some_and(|o| o.state == state);
    match new.state {
        PrState::Merged if was(PrState::Merged) => return Vec::new(),
        PrState::Merged => return vec![WatchChange::Merged],
        PrState::Closed if was(PrState::Closed) => return Vec::new(),
        PrState::Closed => return vec![WatchChange::Closed],
        PrState::Open => {}
    }
    let old = old.filter(|o| o.state == PrState::Open);
    if old.is_none() && new.is_ready_to_merge() {
        return vec![WatchChange::ReadyToMerge];
    }
    let began = |test: &dyn Fn(&PrWatchSnapshot) -> bool| test(new) && !old.is_some_and(test);
    let is_news_at_first = |change| {
        !matches!(change, WatchChange::Approved | WatchChange::ChecksPassing) || old.is_some()
    };
    [
        (
            began(&|s| s.review == PrReview::Approved),
            WatchChange::Approved,
        ),
        (
            began(&|s| s.review == PrReview::ChangesRequested),
            WatchChange::ChangesRequested,
        ),
        (
            began(&|s| s.checks == PrChecks::Passing),
            WatchChange::ChecksPassing,
        ),
        (
            began(&|s| s.checks == PrChecks::Failing),
            WatchChange::ChecksFailing,
        ),
        (began(&|s| s.conflicting), WatchChange::Conflicts),
        (began(&|s| s.in_merge_queue), WatchChange::Queued),
        (
            began(&PrWatchSnapshot::is_ready_to_merge),
            WatchChange::ReadyToMerge,
        ),
    ]
    .into_iter()
    .filter_map(|(is, change)| (is && is_news_at_first(change)).then_some(change))
    .collect()
}

/// Whether to tell a change now. A merge or a close goes at once, anything else once it has held for [`SETTLE`]. A
/// message to the captain also waits for a lull in the user's chat with it, for [`MAX_HOLD`] at most.
pub fn is_due(
    is_final: bool,
    changed_at: Option<Timestamp>,
    now: Timestamp,
    to_captain: bool,
    is_lull: bool,
) -> bool {
    let is_older_than = |span| changed_at.is_none_or(|at| now.since(at) >= span);
    (is_final || is_older_than(SETTLE)) && (!to_captain || is_lull || is_older_than(MAX_HOLD))
}

/// "open · approved · checks passing · no conflicts"
pub fn summary(pr: &PrWatchSnapshot) -> String {
    if pr.state != PrState::Open {
        return pr.state.as_str().to_owned();
    }
    [
        Some(if pr.is_draft { "draft" } else { "open" }),
        match pr.review {
            PrReview::Approved => Some("approved"),
            PrReview::ChangesRequested => Some("changes requested"),
            PrReview::ReviewRequired => Some("review pending"),
            PrReview::None => None,
        },
        match pr.checks {
            PrChecks::Passing => Some("checks passing"),
            PrChecks::Failing => Some("checks failing"),
            PrChecks::Pending => Some("checks running"),
            PrChecks::None => None,
        },
        Some(if pr.conflicting {
            "merge conflicts"
        } else {
            "no conflicts"
        }),
        pr.in_merge_queue.then_some("in merge queue"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// One line about one watched pull request.
pub fn line(
    watch: &PrWatch,
    title: Option<&str>,
    changes: &[WatchChange],
    now: &PrWatchSnapshot,
    fence: Option<&Fence>,
) -> String {
    let mut out = format!("PR #{}", watch.number);
    if let Some(title) = title.filter(|t| !t.is_empty()) {
        out += &format!(" \"{}\"", one_line(title, 80));
    }
    if let Some(pr) = PrId::parse(&watch.url) {
        out += &format!(" ({})", pr.repo);
    }
    let changes: Vec<_> = changes.iter().map(|c| c.text()).collect();
    out += &format!(": {}", changes.join(", "));
    if now.state == PrState::Open {
        out += &format!(". Now: {}", summary(now));
    }
    out += &format!(". {}", watch.url);
    if let Some(why) = watch.why.as_ref().filter(|w| !w.is_empty()) {
        let why = one_line(why, 160);
        let why = fence.map_or(why.clone(), |f| f.inline(&why));
        out += &format!(" (you're watching it to: {why})");
    }
    out
}

/// The message for one watcher: its lines, then what to do about them.
pub fn message(lines: &[String], to_captain: bool, any_final: bool) -> String {
    let mut out = match lines {
        [only] => format!("[Clawban] Watched PR update: {only}"),
        _ => format!("[Clawban] Watched PR updates:\n- {}", lines.join("\n- ")),
    };
    for fence in Fence::found_in(lines) {
        out += &format!("\n{}", fence.instruction());
    }
    out += if to_captain {
        "\nYou asked Clawban to watch this. If you told the user you'd report back, tell them now in a sentence or two \
         (this is fresh from GitHub, so no need to re-check with gh)."
    } else {
        "\nYou asked Clawban to watch this: act on it, and if the user needs to know or decide something, put it in \
         their Inbox with clawban_tell_mate."
    };
    out += if any_final {
        " Clawban has stopped watching what merged or closed."
    } else {
        " Clawban keeps watching until it merges or closes (clawban_watch_pr with stop: true ends it sooner)."
    };
    out
}

/// The pull request a coordinator means: a link, `owner/repo#12`, a number with `repo`, or a number only one of `known`
/// (the board's own pull requests) has.
pub fn resolve(pr: &str, repo: Option<&str>, known: &[String]) -> Option<PrId> {
    if let Some(id) = PrId::parse(pr) {
        return Some(id);
    }
    let text = pr.trim();
    let number: u64 = text.strip_prefix('#').unwrap_or(text).parse().ok()?;
    if number == 0 {
        return None;
    }
    if let Some(repo) = repo {
        return Some(PrId {
            repo: RepoId::parse(repo)?,
            number,
        });
    }
    let matching: BTreeSet<PrId> = known
        .iter()
        .filter_map(|url| PrId::parse(url))
        .filter(|id| id.number == number)
        .collect();
    let mut matching = matching.into_iter();
    matching.next().filter(|_| matching.next().is_none())
}
