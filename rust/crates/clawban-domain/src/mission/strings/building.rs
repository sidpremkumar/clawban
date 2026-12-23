//! Messages to a coordinator while a mission is built.

use super::super::build::{NextWave, StageStatus, pull_request};
use super::super::checks::{CheckKind, RunBy};
use super::super::dag;
use super::super::dispatch::{self, Batch, MaxParallel};
use super::super::model::Mission;
use super::super::phase::MissionAutonomy;
use super::super::plan::{MissionStage, stage_tag};
use super::super::proof::ProofSource;
use super::super::site::Site;
use super::super::text::first;
use super::{plural, tags};
use crate::chat::fence::Fence;
use crate::pr::PullRequestRef;

/// What to do about a stage's proof: it went stale, it's there, or it has to be recorded.
pub fn proof_line(stage: &MissionStage, tag: &str, open_head: Option<&str>) -> String {
    if let Some(diff) = stage.stale_diff(open_head) {
        return format!(
            "Proof stale for {tag} ({diff}; commits were pushed after proof was recorded). Re-verify in the running app \
             and update `## Proof` on the PR or call `clawban_stage_proof`. "
        );
    }
    match stage.shown_proof().map(|p| p.source) {
        Some(ProofSource::PullRequest) => {
            "Its proof was taken from the PR description. ".to_owned()
        }
        Some(ProofSource::Coordinator) => "Its proof is recorded. ".to_owned(),
        None => format!(
            "No proof is recorded for {tag} yet: record it now with `clawban_stage_proof` (stage {tag}: the steps run in \
             the running app, what was seen, and a screenshot path; ask its agent if you don't have them). The user \
             sees it missing on the Build card. "
        ),
    }
}

/// What a checkpoint is about, besides the stage.
#[derive(Clone, Copy, Debug)]
pub struct Checkpoint<'a> {
    pub pull: Option<&'a PullRequestRef>,
    pub merged: bool,
    /// The wave the user is asked to press Continue for.
    pub next: Option<&'a NextWave>,
    pub statuses: &'a [StageStatus],
    /// The head of the stage's pull request while it's open.
    pub open_head: Option<&'a str>,
}

/// A stage's pull request is up, or already merged: see to its proof, then stop, wait or go on.
pub fn checkpoint(m: &Mission, i: usize, at: &Checkpoint<'_>) -> String {
    let (tag, stage) = (stage_tag(i), &m.stages[i]);
    let mut s = format!(
        "[Clawban] Mission \"{}\": {tag} \"{}\" ",
        m.title, stage.title
    );
    s += &match at.pull {
        Some(pull) => format!(
            "has PR #{} {} ({}). ",
            pull.number,
            if at.merged { "merged" } else { "up" },
            pull.url
        ),
        None if at.merged => "is merged. ".to_owned(),
        None => "has its PR up. ".to_owned(),
    };
    s += &proof_line(stage, &tag, at.open_head);
    s += &what_next(m, i, &tag, at);
    s + " Never merge; merging is the user's call."
}

fn what_next(m: &Mission, i: usize, tag: &str, at: &Checkpoint<'_>) -> String {
    let numbers = dag::wave_numbers(&m.stages);
    let wave = numbers[i];
    let dependents = dag::dependents(&m.stages, i);
    let unfinished: Vec<usize> = (0..m.stages.len())
        .filter(|k| *k != i && numbers[*k] == wave)
        .filter(|k| at.statuses.get(*k).is_some_and(|s| !s.has_delivered()))
        .collect();
    let pauses = m.autonomy == MissionAutonomy::PauseEachStage;
    let for_them = if at.merged {
        ""
    } else {
        " to review and merge"
    };
    let after = |otherwise: &str| {
        if !dependents.is_empty() {
            tags(&dependents)
        } else if i + 1 < m.stages.len() {
            stage_tag(i + 1)
        } else {
            otherwise.to_owned()
        }
    };
    if let Some(next) = at.next.filter(|_| pauses) {
        let first = tags(&next.stages[..1]);
        let (short, name) = if next.is_shared() {
            (format!("W{}", next.number), format!("Wave {}", next.number))
        } else {
            (first.clone(), first)
        };
        let target = next.label();
        return format!(
            "Autonomy is pause after each stage: STOP here and tell the user {tag} is ready for them{for_them}. Clawban \
             asks them in the chat with a \"Continue to {name}\" card and a notification, so point them at that card; \
             never just tell them to go press Continue. If they tell you in the chat to go on, call \
             `clawban_update_mission` {{continue: \"{short}\"}} for them (one Continue authorizes {target}). Don't start \
             {target} until it's pressed (you'll get a [Clawban] message)."
        );
    }
    if !unfinished.is_empty() {
        return format!(
            "Tell the user {tag}'s PR is ready for them to merge. Wave {wave} still has {} in progress; don't start \
             dependent stages until their prerequisites merge.",
            tags(&unfinished)
        );
    }
    if dependents.is_empty() && numbers.iter().all(|n| *n <= wave) {
        return "That is the last stage: tell the user it is ready for them to merge. The closing checks start once \
                every stage is merged."
            .to_owned();
    }
    if pauses {
        return format!(
            "Autonomy is pause after each stage: STOP here and tell the user {tag} is ready for them{for_them}. Don't \
             start {} until the user presses Continue.",
            after("the next wave")
        );
    }
    let (verb, them) = if dependents.len() > 1 {
        ("build", "them")
    } else {
        ("builds", "it")
    };
    format!(
        "Autonomy is run to the end: tell the user {tag}'s PR is ready for them to merge. {} {verb} on {tag}, so don't \
         start {them} yet; Clawban tells you when {tag} is merged.",
        after("dependent stages")
    )
}

/// ` (card …)`, once the stage has one.
fn card_of(stage: &MissionStage) -> String {
    stage
        .card_id
        .map_or_else(String::new, |id| format!(" (card {id})"))
}

/// "S2 \"Export\" (card …); S3 …".
fn named_with_cards(m: &Mission, stages: &[usize]) -> String {
    let all: Vec<String> = stages
        .iter()
        .map(|k| {
            let stage = &m.stages[*k];
            format!("{} \"{}\"{}", stage_tag(*k), stage.title, card_of(stage))
        })
        .collect();
    all.join("; ")
}

/// A stage merged, so these may start now.
pub fn merged(m: &Mission, i: usize, batch: &Batch, max: MaxParallel) -> String {
    let (tag, stage) = (stage_tag(i), &m.stages[i]);
    let mut s = format!(
        "[Clawban] Mission \"{}\": {tag} \"{}\" is merged. ",
        m.title, stage.title
    );
    if stage.shown_proof().is_none() {
        s += &proof_line(stage, &tag, None);
    }
    match batch.start.as_slice() {
        [] => {}
        [k] => {
            let next = &m.stages[*k];
            s += &format!(
                "Start {} \"{}\"'s agent now with `clawban_start_agent`{}. ",
                stage_tag(*k),
                next.title,
                card_of(next)
            );
        }
        many => {
            s += &format!(
                "Start these {} non-overlapping stages in parallel now with `clawban_start_agent` (isolated worktrees): \
                 {}. ",
                many.len(),
                named_with_cards(m, many)
            );
        }
    }
    if !batch.queued.is_empty() {
        s += &format!(
            "Remaining authorized stage{} ({}) wait for a parallel slot (cap {max}) and will refill \
             automatically as siblings merge — no extra Continue needed. ",
            plural(batch.queued.len()),
            tags(&batch.queued)
        );
    }
    s + "It must show the change working in the running app before its PR and put that in the PR's `## Proof` section, \
         which Clawban records; if it doesn't, record it with `clawban_stage_proof`. Clawban tells you when its PR is up. \
         Never merge."
}

/// The user pressed Continue: start what is ready, and wait for merges for the rest.
pub fn continued(
    m: &Mission,
    wave: &NextWave,
    statuses: &[StageStatus],
    active: &[usize],
    max: MaxParallel,
) -> String {
    let is_merged = |i: usize| statuses[i] == StageStatus::Merged;
    if let ([i], [before], false) = (
        wave.stages.as_slice(),
        wave.prerequisites.as_slice(),
        wave.is_shared(),
    ) {
        return continued_one(m, *i, *before, is_merged(*before));
    }
    let number = wave.number;
    let (ready, waiting): (Vec<usize>, Vec<usize>) = wave.stages.iter().partition(|i| {
        dag::prerequisites(&m.stages, **i)
            .iter()
            .all(|p| is_merged(*p))
    });
    let batch = dispatch::batch(&ready, m, active, max);
    let mut s = format!(
        "[Clawban] The user pressed Continue on mission \"{}\" for Wave {number} ({}). This authorizes the entire Wave \
         {number} (no separate Continue needed for siblings). ",
        m.title,
        tags(&wave.stages)
    );
    let start = named_with_cards(m, &batch.start);
    match batch.start.len() {
        0 => {}
        1 => s += &format!("Start {start}'s agent now with `clawban_start_agent`. "),
        n => {
            s += &format!(
                "Start up to {n} ready non-overlapping stages in parallel now with `clawban_start_agent` (isolated \
                 worktrees): {start}. "
            );
        }
    }
    if !batch.queued.is_empty() {
        s += &format!(
            "Queued authorized Wave {number} stage{} ({}) wait for a parallel slot (cap {max}) and will refill \
             as siblings merge. ",
            plural(batch.queued.len()),
            tags(&batch.queued)
        );
    }
    if !waiting.is_empty() {
        let mut before: Vec<usize> = waiting
            .iter()
            .flat_map(|i| dag::direct_prerequisites(&m.stages, *i))
            .filter(|p| !is_merged(*p))
            .collect();
        before.sort_unstable();
        before.dedup();
        s += &format!(
            "{} wait{} on {} to merge first (merging is the user's call); Clawban tells you as {}. ",
            tags(&waiting),
            if waiting.len() == 1 { "s" } else { "" },
            tags(&before),
            if before.len() == 1 {
                "it merges"
            } else {
                "they merge"
            }
        );
    }
    s + "Show the change working in the running app before each PR, in the PR's `## Proof` section (Clawban records it; if \
         it isn't there, record it with `clawban_stage_proof`). Never merge."
}

/// The same for a wave of one stage that builds on one other.
fn continued_one(m: &Mission, i: usize, before: usize, before_merged: bool) -> String {
    let (tag, prev, stage) = (stage_tag(i), stage_tag(before), &m.stages[i]);
    let start = format!("`clawban_start_agent`{}", card_of(stage));
    let mut s = format!(
        "[Clawban] The user pressed Continue on mission \"{}\" for {tag} \"{}\". ",
        m.title, stage.title
    );
    s += &if before_merged {
        format!("{prev} is merged: start {tag}'s agent now with {start}. ")
    } else {
        format!(
            "{tag} builds on {prev}, and {prev}'s PR hasn't merged yet. Start {tag}'s agent with {start} only after \
             {prev} has merged. Until then tell the user {tag} is waiting on that merge (merging is their call). Clawban \
             tells you once {prev} merges. "
        )
    };
    s + "Show the change working in the running app before its PR, in the PR's `## Proof` section (Clawban records it; if \
         it isn't there, record it with `clawban_stage_proof`). Never merge."
}

/// Every stage merged; Clawban has asked `runner` for the closing checks.
pub fn all_merged(m: &Mission, runner: RunBy) -> String {
    format!(
        "[Clawban] Every stage of mission \"{}\" is merged; it moves to Checks. Clawban has asked the {} {}to run the \
         closing checks: {} (they are checks, not PRs; don't open cards or PRs for them \
         yourself). Tell the user the build is merged and the checks are running.",
        m.title,
        runner.shown(),
        super::checking::you(runner),
        CheckKind::ALL
            .iter()
            .map(|k| k.label().to_lowercase())
            .collect::<Vec<_>>()
            .join(" and ")
    )
}

/// One line per stage for the closing checks: its card, its pull request and its proof, which is the agent's own
/// words and so fenced.
pub fn stage_lines(m: &Mission, site: &Site<'_>, fence: Option<&Fence>) -> Vec<String> {
    const PROOF_LIMIT: usize = 300;
    let line = |(i, stage): (usize, &MissionStage)| {
        let mut s = format!("{} \"{}\"{}", stage_tag(i), stage.title, card_of(stage));
        let card = super::super::build::stage_card(stage, site);
        s += &pull_request(card).map_or_else(
            || ", no PR recorded".to_owned(),
            |pull| format!(", PR #{} {}", pull.number, pull.url),
        );
        let Some(proof) = stage.shown_proof() else {
            return s + ", no proof recorded";
        };
        let words = first(&proof.text, PROOF_LIMIT);
        let words = fence.map_or(words.clone(), |f| f.inline(&words));
        s + if stage.proof_from_pr() {
            ", proof (from PR): "
        } else {
            ", proof: "
        } + &words
    };
    m.stages.iter().enumerate().map(line).collect()
}
