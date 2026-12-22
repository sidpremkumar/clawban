//! What the queue shows and in which order, and what the review bar offers first.

use std::collections::{BTreeMap, HashSet};

use clawban_domain::board::review::{BoardReviewAction, ReviewBuddy, ReviewConfig, ReviewPr};
use clawban_domain::card::Card;
use clawban_domain::pr::ids::PrId;
use clawban_domain::pr::{PrMergeable, PrReview, PrState};
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::github::review::queue::Section;
use clawban_integrations::github::review::{
    ChangedFile, CheckOutcome, MergeState, PrDetail, PrSummary, ReviewState, Reviewer,
};
use clawban_store::settings::ReviewAction;

/// `None` for a name GitHub can't have, which only a changed boards file holds.
pub fn id_of(pr: &ReviewPr) -> Option<PrId> {
    PrId::parse(&pr.name())
}

/// Merged and closed pull requests never belong in a queue, even when a search or a pin still finds them.
pub fn open_only(prs: Vec<PrSummary>) -> Vec<PrSummary> {
    let is_open = |pr: &PrSummary| pr.state == PrState::Open;
    prs.into_iter().filter(is_open).collect()
}

/// A search finds the user's own pull requests too. They stay out unless added by hand, or asked for.
pub fn without_own(prs: Vec<PrSummary>, viewer: &str, config: &ReviewConfig) -> Vec<PrSummary> {
    if config.shows_own || viewer.is_empty() {
        return prs;
    }
    let pinned: HashSet<String> = config.pinned.iter().map(ReviewPr::name).collect();
    let is_own = |pr: &PrSummary| {
        let author = pr.author.as_ref();
        author.is_some_and(|author| author.login.eq_ignore_ascii_case(viewer))
    };
    let stays = |pr: &PrSummary| !is_own(pr) || pinned.contains(&pr.id.to_string());
    prs.into_iter().filter(stays).collect()
}

/// The queue without what the user hid.
pub fn visible<'a>(prs: &'a [PrSummary], config: &ReviewConfig) -> Vec<&'a PrSummary> {
    let hidden: HashSet<String> = config.hidden.iter().map(ReviewPr::name).collect();
    let is_shown = |pr: &&PrSummary| {
        !hidden.contains(&pr.id.to_string())
            && !config.hidden_repos.contains(&pr.id.repo.to_string())
    };
    prs.iter().filter(is_shown).collect()
}

/// The user's repos first, in their order, then the rest from A to Z.
pub fn ordered_repos(config: &ReviewConfig, repos: &[String]) -> Vec<String> {
    let first = config.repo_order.iter().filter(|r| repos.contains(r));
    let mut out: Vec<String> = first.cloned().collect();
    let mut rest: Vec<String> = repos.iter().filter(|r| !out.contains(r)).cloned().collect();
    rest.sort_by_key(|repo| repo.to_lowercase());
    out.extend(rest);
    out
}

/// `repo` taken out of `order` and put just above `target`, or at the end when that isn't there.
pub fn moving(repo: &str, target: &str, order: &[String]) -> Vec<String> {
    let mut list: Vec<String> = order.iter().filter(|r| *r != repo).cloned().collect();
    let at = list.iter().position(|r| r == target).unwrap_or(list.len());
    list.insert(at, repo.to_owned());
    list
}

/// Changed since the user last looked at it, or never looked at. Nothing is before the queue was first read.
pub fn is_updated(config: &ReviewConfig, pr: &PrSummary) -> bool {
    let Some(seen) = &config.seen else {
        return false;
    };
    seen.get(&pr.id.to_string())
        .is_none_or(|at| pr.updated_at.is_some_and(|now| now > *at))
}

/// The user talks about it with someone: in its own thread, or with a buddy that was told about it.
pub fn has_chat(config: &ReviewConfig, pr: &PrId) -> bool {
    let name = pr.to_string();
    config.threads.contains_key(&name) || config.buddies.iter().any(|b| b.prs.contains(&name))
}

pub fn live_buddies(config: &ReviewConfig) -> impl Iterator<Item = &ReviewBuddy> {
    config.buddies.iter().filter(|b| b.retired_at.is_none())
}

pub fn retired_buddies(config: &ReviewConfig) -> impl Iterator<Item = &ReviewBuddy> {
    config.buddies.iter().filter(|b| b.retired_at.is_some())
}

/// The buddy whose chat is on show.
pub fn shown_buddy(config: &ReviewConfig) -> Option<&ReviewBuddy> {
    let id = config.active_buddy.as_ref()?;
    config.buddies.iter().find(|buddy| buddy.id == *id)
}

/// "🔍 Scout".
pub fn buddy_title(buddy: &ReviewBuddy) -> String {
    format!("{} {}", buddy.emoji, buddy.name)
}

/// One repo's rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group<'a> {
    pub repo: String,
    pub prs: Vec<&'a PrSummary>,
}

const fn rank(section: Section) -> u8 {
    match section {
        Section::ToReview => 0,
        Section::ChangesRequested => 1,
        Section::Approved => 2,
        Section::Drafts => 3,
        Section::Done => 4,
    }
}

/// The queue by repo. In a repo those not reviewed come first, then by what they wait for, then the newest. Nothing the
/// user does in the list moves a row.
pub fn groups<'a>(prs: &[&'a PrSummary], config: &ReviewConfig, query: &str) -> Vec<Group<'a>> {
    let query = query.trim().to_lowercase();
    let is_match = |pr: &PrSummary| {
        let author = pr.author.as_ref().map(|a| a.login.to_lowercase());
        query.is_empty()
            || pr.title.to_lowercase().contains(&query)
            || pr.id.to_string().to_lowercase().contains(&query)
            || author.is_some_and(|login| login.contains(&query))
    };
    let mut by_repo: BTreeMap<String, Vec<&PrSummary>> = BTreeMap::new();
    for pr in prs.iter().filter(|pr| is_match(pr)) {
        by_repo.entry(pr.id.repo.to_string()).or_default().push(pr);
    }
    let repos: Vec<String> = by_repo.keys().cloned().collect();
    let ordered = ordered_repos(config, &repos).into_iter();
    ordered
        .map(|repo| {
            let mut prs = by_repo.remove(&repo).unwrap_or_default();
            prs.sort_by_key(|pr| {
                let newest = std::cmp::Reverse(pr.updated_at);
                (pr.is_reviewed_by_viewer, rank(Section::of(pr)), newest)
            });
            Group { repo, prs }
        })
        .collect()
}

/// The pull requests the board's cards have, the card that changed last first, each once.
pub fn of_cards<'a>(cards: impl IntoIterator<Item = &'a Card>) -> Vec<ReviewPr> {
    let mut cards: Vec<&Card> = cards.into_iter().collect();
    cards.sort_by_key(|card| std::cmp::Reverse(card.updated_at));
    let mut out: Vec<ReviewPr> = Vec::new();
    let agents = cards.iter().filter_map(|card| card.agent.as_ref());
    for pr in agents.flat_map(|agent| &agent.pull_requests) {
        let id = PrId::parse(&pr.url).map(ReviewPr::from);
        out.extend(id.filter(|id| !out.contains(id)));
    }
    out
}

/// "Mar 5"
fn day(at: Timestamp) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let text = at.to_string();
    let mut parts = text.split(['-', 'T']).skip(1);
    let month = parts.next().and_then(|m| m.parse::<usize>().ok());
    let day = parts.next().and_then(|d| d.parse::<u8>().ok());
    let month = month.and_then(|m| MONTHS.get(m.checked_sub(1)?));
    month
        .zip(day)
        .map_or(text.clone(), |(month, day)| format!("{month} {day}"))
}

/// How long ago something was, as far as the queue tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Age {
    Now,
    Minutes(i64),
    Hours(i64),
    Days(i64),
    /// So long that the date is given.
    Old,
}

impl Age {
    pub fn of(at: Timestamp, now: Timestamp) -> Self {
        let seconds = now.since(at).as_seconds();
        match seconds {
            ..60 => Self::Now,
            60..3600 => Self::Minutes(seconds / 60),
            3600..86_400 => Self::Hours(seconds / 3600),
            86_400..604_800 => Self::Days(seconds / 86_400),
            _ => Self::Old,
        }
    }
}

fn age(at: Timestamp, now: Timestamp, suffix: &str) -> String {
    match Age::of(at, now) {
        Age::Now => "now".to_owned(),
        Age::Minutes(count) => format!("{count}m{suffix}"),
        Age::Hours(count) => format!("{count}h{suffix}"),
        Age::Days(count) => format!("{count}d{suffix}"),
        Age::Old => day(at),
    }
}

/// "now", "5m ago", "3h ago", "2d ago", then the date.
pub fn short_ago(at: Timestamp, now: Timestamp) -> String {
    age(at, now, " ago")
}

/// "now", "2m", "3h", "4d", then the date.
pub fn compact_ago(at: Timestamp, now: Timestamp) -> String {
    age(at, now, "")
}

/// "1m 5s"
pub fn took(span: Span) -> String {
    let seconds = span.as_seconds();
    if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

/// The one filled button of the review bar, so that no two compete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cta {
    SubmitReview,
    Merge,
    Review,
    None,
}

/// GitHub won't take a merge as things are.
pub fn is_merge_blocked(pr: &PrDetail) -> bool {
    let state = pr.merge_state;
    matches!(
        state,
        MergeState::Blocked | MergeState::Behind | MergeState::Dirty
    ) || pr.mergeable == PrMergeable::Conflicting
}

fn is_open(pr: &PrDetail) -> bool {
    pr.summary.state == PrState::Open
}

fn is_ready_to_merge(pr: &PrDetail) -> bool {
    is_open(pr)
        && pr.summary.review == PrReview::Approved
        && pr.count(CheckOutcome::Failed) == 0
        && !is_merge_blocked(pr)
}

pub fn cta(pr: &PrDetail, is_form_open: bool, drafts: usize) -> Cta {
    if !is_open(pr) {
        Cta::None
    } else if is_form_open || drafts > 0 {
        Cta::SubmitReview
    } else if is_ready_to_merge(pr) {
        Cta::Merge
    } else {
        Cta::Review
    }
}

/// What the reviewers said, counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Verdicts {
    pub approved: usize,
    pub changes: usize,
    pub requested: usize,
    pub commented: usize,
}

impl Verdicts {
    pub fn of(reviewers: &[Reviewer]) -> Self {
        let mut out = Self::default();
        for reviewer in reviewers {
            let count = match reviewer.review {
                None => &mut out.requested,
                Some(ReviewState::Approved) => &mut out.approved,
                Some(ReviewState::ChangesRequested) => &mut out.changes,
                Some(_) => &mut out.commented,
            };
            *count += 1;
        }
        out
    }

    pub const fn total(self) -> usize {
        self.approved + self.changes + self.requested + self.commented
    }
}

/// The review bar's buttons: the list saved in Settings, else the board's own older one.
pub fn actions(shared: Option<&Vec<ReviewAction>>, config: &ReviewConfig) -> Vec<ReviewAction> {
    let own = |action: &BoardReviewAction| ReviewAction {
        id: action.id.clone(),
        title: action.title.clone(),
        symbol: action.symbol.clone(),
        command: action.command.clone(),
    };
    shared.cloned().unwrap_or_else(|| {
        let older = config.actions.iter().flatten();
        older.map(own).collect()
    })
}

/// Diffs unfold by themselves until this many lines are on show.
const FIRST_LINES: u64 = 600;
/// A longer one never does.
const LONG: u64 = 300;

/// The files whose diff is unfolded at first: from the top, until there are enough lines. A viewed one stays folded.
pub fn open_at_first(files: &[ChangedFile], viewed: &HashSet<String>) -> HashSet<String> {
    let mut left = FIRST_LINES;
    let mut open = HashSet::new();
    for file in files.iter().filter(|file| !viewed.contains(&file.path)) {
        // Its header and the lines around a change count too.
        let size = file.additions + file.deletions + 12;
        if size <= LONG && size <= left {
            left -= size;
            open.insert(file.path.clone());
        }
    }
    open.extend(files.first().map(|file| file.path.clone()));
    open
}
