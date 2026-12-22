//! Messages to a coordinator while a mission is planned and approved.

use super::super::amendment::{AmendmentStatus, MissionAmendment};
use super::super::dag;
use super::super::decisions::MissionDecision;
use super::super::digest;
use super::super::dispatch::{self, MaxParallel};
use super::super::model::Mission;
use super::super::phase::MissionAutonomy;
use super::super::plan::stage_tag;
use super::super::review::{MissionReview, MissionVerdict};
use super::super::text::list;
use super::{plural, tags};
use crate::board::BoardContext;
use crate::card::Card;

/// "D1 Ask on conflict; D2 50".
pub(super) fn decisions(mission: &Mission) -> String {
    let all: Vec<String> = mission
        .decisions
        .iter()
        .map(|d| format!("{} {}", d.tag(), d.answer))
        .collect();
    all.join("; ")
}

/// The user turned the proposal into a plan.
pub fn started(m: &Mission) -> String {
    format!(
        "[Clawban] The user started planning mission \"{}\" ({}). Autonomy: {}. You are in the Plan phase: don't create \
         cards or start agents for it yet. Ask one decision at a time with `clawban_mission_ask`, and keep what you \
         assume in `clawban_update_mission` agent_defaults. When the decisions are in, submit the plan as stages with \
         `clawban_submit_plan`; the cards are made only when the user approves it.",
        m.title,
        m.goal,
        m.autonomy.label().to_lowercase()
    )
}

/// The captain's one line about a mission that has its own mate.
pub fn started_with_mate(m: &Mission) -> String {
    format!(
        "[Clawban] Mission \"{}\" started planning with its own mate.",
        m.title
    )
}

/// The same, on the board's message board.
pub const STARTED_ON_BOARD: &str = "Mission started; it has its own mate.";

/// The user said not now.
pub fn declined(m: &Mission) -> String {
    format!(
        "[Clawban] The user said not now to mission \"{}\". Drop it; don't propose it again unless they ask.",
        m.title
    )
}

/// The user answered a question.
pub fn answered(m: &Mission, d: &MissionDecision) -> String {
    format!(
        "[Clawban] Decision {} on mission \"{}\" (the user's words): {} -> {}",
        d.tag(),
        m.title,
        d.question,
        d.answer
    )
}

/// The user asked for the mission's canvas, which it doesn't have yet.
pub fn canvas_request(m: &Mission) -> String {
    let id = m.id;
    format!(
        "[Clawban] The user asked for a canvas for mission \"{}\" (id {id}). Publish it with `clawban_canvas_publish` \
         {{mission: \"{id}\", title, description, html}}: the goal in one line, a diagram of the stages and how they \
         connect, the decisions so far, what's assumed, and where each stage stands. Keep it current from now on, and \
         reply in one line.",
        m.title
    )
}

/// The user asked for the board's canvas, or for the one it has to be brought up to date (`refresh`).
pub fn board_canvas_request(on: BoardContext<'_>, refresh: bool) -> String {
    let main = on.main_canvas();
    let id = main.map_or_else(String::new, |c| format!("id: \"{}\", ", c.id));
    let how = format!(
        "`clawban_canvas_publish` {{board: \"{}\", {id}title, description, favorite: true, html}}",
        on.board.name
    );
    if let Some(main) = main.filter(|_| refresh) {
        return format!(
            "[Clawban] The user asked you to bring the board's canvas \"{}\" up to date. Read it with \
             `clawban_canvas_get` {{id: \"{}\"}}, check `clawban_board_status`, and publish it again with {how}: what's \
             running, what waits on the user, what's blocked, where each mission stands. Reply in one line.",
            main.title, main.id
        );
    }
    format!(
        "[Clawban] The user asked for a canvas for the board: the page shown beside the board chat. Publish it with \
         {how}: the board's goal in one line, what's running, what waits on the user, what's blocked and by what, where \
         each mission stands, with a diagram of the plan. Keep it current after every `[Clawban]` event from now on, \
         and reply in one line."
    )
}

/// The stages as a coordinator and a reviewer read them, with wave, dependencies, size and files when the plan has
/// them.
pub fn stage_list(m: &Mission) -> String {
    let numbers = dag::wave_numbers(&m.stages);
    let has_metadata = dag::has_metadata(&m.stages);
    let line = |(i, stage): (usize, &super::super::plan::MissionStage)| {
        let mut line = format!("{} {}", stage_tag(i), stage.title);
        if has_metadata {
            line = format!("[W{}] {line}", numbers[i]);
        }
        let mut about: Vec<String> = Vec::new();
        let deps = dag::dependency_tags(&m.stages, i);
        if !deps.is_empty() {
            about.push(format!("deps: {}", list(deps)));
        }
        about.extend(stage.size.map(|s| format!("size: {}", s.as_str())));
        if !stage.scopes().is_empty() {
            about.push(format!("scopes: {}", list(stage.scopes())));
        }
        if !about.is_empty() {
            line = format!("{line} ({})", about.join("; "));
        }
        line
    };
    let lines: Vec<String> = m.stages.iter().enumerate().map(line).collect();
    lines.join("; ")
}

/// Asks the minion to review the plan through all five lenses. It didn't write it, so it reads it cold.
pub fn vet_request(m: &Mission) -> String {
    let revision = m.plan_revision.unwrap_or(1);
    let mut s = format!(
        "[Clawban] Vet the plan for mission \"{}\" (plan_revision {revision}) before the user approves it. You didn't \
         write it, so read it cold, as a reviewer looking for what would make the build go wrong. Goal: {}.",
        m.title, m.goal
    );
    if let Some(plan) = m.plan.as_deref().filter(|p| !p.is_empty()) {
        s += &format!(" Plan: {plan}");
    }
    if !m.decisions.is_empty() {
        s += &format!(" The user's decisions (binding): {}.", decisions(m));
    }
    if !m.agent_defaults.is_empty() {
        s += &format!(" Assumed, not decided: {}.", m.agent_defaults.join("; "));
    }
    s += &format!(" Stages (one card and one PR each): {}.", stage_list(m));
    s += &format!(
        " Read every stage's brief, deps, write_scopes, scoping, acceptance criteria, and `plan_revision` by calling \
         `clawban_review_plan` with only `mission`. Vet all 5 lenses (you may fan out to parallel read-only subagents, \
         one per lens, then synthesize): `product` (goal fit, scope, acceptance criteria), `architecture` (stage DAG \
         order, dependencies, write_scopes, failure modes), `design` (UX clarity, empty/error/loading states, \
         hierarchy), `devex` (testability, debuggability, verification commands, maintainability), and `security` \
         (auth, trust boundaries, input/prose fencing, secrets, abuse cases). Then call `clawban_review_plan` once with \
         `plan_revision: {revision}`, overall `verdict` (`pass`, `needs_work`, or `blocked`), a one-line `summary`, \
         `lenses` (all 5 unique lenses, each `{{lens, verdict, summary, findings}}`), and `disagreements` (any tradeoffs \
         or conflicts between lenses, e.g. \"Security vs DevEx: ...\"). The effective verdict takes the max severity \
         across overall `verdict` and every lens (`blocked > needs_work > pass`). `blocked` is for a plan that would \
         build the wrong thing or break something; don't edit the plan yourself."
    );
    s
}

/// What the reviewer found.
pub fn reviewed(m: &Mission, r: &MissionReview) -> String {
    let effective = r.effective_verdict();
    let revision = r
        .plan_revision
        .map_or_else(String::new, |n| format!(" (rev {n})"));
    let mut s = format!(
        "[Clawban] The {} vetted the plan for \"{}\"{revision}: {}.",
        r.by.shown(),
        m.title,
        effective.label()
    );
    if effective != r.verdict {
        s += &format!(
            " (Rolled up from {} by max lens severity.)",
            r.verdict.label()
        );
    }
    s += &format!(" {}", r.summary);
    if !r.lenses.is_empty() {
        let each = r
            .lenses
            .iter()
            .map(|l| format!("{} {}", l.lens.short_label(), l.verdict.label()));
        s += &format!(" Lenses: {}.", list(each));
        let findings: Vec<String> = r
            .lenses
            .iter()
            .flat_map(|l| {
                l.findings
                    .iter()
                    .map(|f| format!("[{}] {f}", l.lens.short_label()))
            })
            .collect();
        if !findings.is_empty() {
            s += &format!(" Lens findings: {}", findings.join(" | "));
        }
    }
    if !r.findings.is_empty() {
        s += &format!(" Findings: {}", r.findings.join(" | "));
    }
    if !r.disagreements.is_empty() {
        s += &format!(" Disagreements: {}", r.disagreements.join(" | "));
    }
    s += if effective == MissionVerdict::Pass {
        " The user sees it on the approve card."
    } else {
        " The user sees it on the approve card. Fix what you agree with and resubmit with `clawban_submit_plan`, or tell \
         the user why you'd keep it."
    };
    s
}

/// Who is reviewing a plan that was just submitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vetting<'e> {
    /// The minion was asked.
    Minion,
    /// The minion couldn't be reached, for this reason.
    Unreachable(&'e str),
    /// There is no minion.
    Nobody,
}

/// The answer to submitting a plan.
pub fn submitted(m: &Mission, vetting: Vetting<'_>) -> String {
    let stages = m.stages.len();
    let waves = if dag::has_parallel_waves(&m.stages) {
        let count = dag::waves(&m.stages).len();
        format!(" across {count} wave{}", plural(count))
    } else {
        String::new()
    };
    let mut s = format!(
        "Submitted the plan for \"{}\" ({stages} stage{}{waves}). The user sees an approve card; no cards exist until \
         they approve. ",
        m.title,
        plural(stages)
    );
    s += &match vetting {
        Vetting::Minion => {
            "The minion is vetting it; you'll get a [Clawban] message with its verdict.".to_owned()
        }
        Vetting::Unreachable(why) => format!(
            "Couldn't reach the minion ({why}), so vet it yourself: reread it cold and call clawban_review_plan."
        ),
        Vetting::Nobody => {
            "This board has no minion, so vet it yourself: reread it cold as a reviewer and call \
                            clawban_review_plan."
                .to_owned()
        }
    };
    s
}

/// The plan is approved and its cards exist.
pub fn approved(m: &Mission, cards: &[Card], max: MaxParallel) -> String {
    let numbers = dag::wave_numbers(&m.stages);
    let has_metadata = dag::has_metadata(&m.stages);
    let line = |(i, card): (usize, &Card)| {
        let wave = if has_metadata {
            format!("[W{}] ", numbers.get(i).copied().unwrap_or(1))
        } else {
            String::new()
        };
        let deps = dag::dependency_tags(&m.stages, i);
        let deps = if deps.is_empty() {
            String::new()
        } else {
            format!(", deps: {}", list(deps))
        };
        format!(
            "{wave}{} \"{}\" (card {}{deps})",
            stage_tag(i),
            card.title,
            card.id
        )
    };
    let lines: Vec<String> = cards.iter().enumerate().map(line).collect();
    let first = dag::waves(&m.stages)
        .into_iter()
        .next()
        .map_or_else(Vec::new, |w| w.stages);
    let batch = dispatch::batch(&first, m, &[], max);
    let parallel = dag::has_parallel_waves(&m.stages);
    let pauses = m.autonomy == MissionAutonomy::PauseEachStage;
    let mut s = format!(
        "[Clawban] The user approved the plan for mission \"{}\". Its cards now exist: {}. Build phase: one PR per card",
        m.title,
        lines.join("; ")
    );
    s += &if parallel {
        format!(
            ", grouped into Waves (up to {max} non-overlapping stages in parallel in isolated worktrees). "
        )
    } else {
        ", in order. ".to_owned()
    };
    s += "Each card's agent must show the change working in the running app before it opens its PR; green tests alone \
          don't count. The agent puts what was shown in its PR description under `## Proof` and Clawban records it for \
          the stage; when a PR has none, record it with `clawban_stage_proof`. Clawban tells you when each stage's PR is \
          up. ";
    if batch.start.len() <= 1 {
        let start = batch
            .start
            .first()
            .map_or_else(|| "S1".to_owned(), |i| stage_tag(*i));
        if pauses {
            s += &format!(
                "Autonomy is pause after each stage: start {start}'s agent with `clawban_start_agent`, and when its PR \
                 is up, stop and tell the user before starting the next"
            );
            s += if parallel {
                " Wave (one Continue authorizes the whole next Wave)."
            } else {
                "."
            };
        } else {
            s += &format!(
                "Autonomy is run to the end: start {start}'s agent with `clawban_start_agent`, and wait for Clawban's \
                 merge message before starting each dependent stage."
            );
        }
    } else {
        let start = tags(&batch.start);
        let queued = if batch.queued.is_empty() {
            String::new()
        } else {
            format!(" ({} refill as slots open).", tags(&batch.queued))
        };
        s += &if pauses {
            format!(
                "Autonomy is pause after each stage: start Wave 1's ready non-overlapping stages ({start}) with \
                 `clawban_start_agent` in isolated worktrees{queued} When Wave 1's PRs are up, stop and wait for one \
                 Continue to authorize Wave 2."
            )
        } else {
            format!(
                "Autonomy is run to the end: start Wave 1's ready non-overlapping stages ({start}) with \
                 `clawban_start_agent` in isolated worktrees{queued} Wait for Clawban's merge message before starting \
                 dependent stages."
            )
        };
    }
    s += " Never merge; merging is the user's call. If the build shows the plan is wrong (not a style or error-path \
          issue), stop that card and ask the user the new decision with `clawban_mission_ask`.";
    s
}

/// The user sent the plan back, perhaps saying why.
pub fn kept_planning(m: &Mission, note: Option<&str>) -> String {
    let mut s = format!(
        "[Clawban] The user wants to keep planning mission \"{}\" instead of approving it. It's back in Plan; no cards \
         were made.",
        m.title
    );
    s += &note.filter(|n| !n.is_empty()).map_or_else(
        || " Ask them what's missing, one decision at a time.".to_owned(),
        |note| format!(" They said: {note}"),
    );
    s + " Resubmit with `clawban_submit_plan` when it's ready."
}

/// The user switched to this mission. The coordinator puts away the one it was on, then reads this one.
pub fn focus(m: &Mission, from: Option<&Mission>) -> String {
    let mut s = format!(
        "[Clawban] The user switched to mission \"{}\" (phase: {}).",
        m.title,
        m.phase.label()
    );
    if let Some(old) = from.filter(|old| old.id != m.id) {
        s += &format!(
            " First save where \"{}\" stands in its notes with `clawban_update_mission`.",
            old.title
        );
    }
    s += &format!(" Goal: {}.", m.goal);
    if !m.decisions.is_empty() {
        s += &format!(" Decisions so far: {}.", decisions(m));
    }
    if !m.questions.is_empty() {
        s += &format!(" {} question(s) still wait on the user.", m.questions.len());
    }
    if let Some(notes) = m.notes.as_deref().filter(|n| !n.is_empty()) {
        s += &format!(" Your notes: {notes}");
    }
    s
}

/// The user approved or rejected an amendment.
pub fn amendment_resolved(m: &Mission, a: &MissionAmendment) -> String {
    let (seq, title, stages) = (a.seq, &m.title, list(&a.affected_stages));
    if a.status != AmendmentStatus::Approved {
        return format!(
            "[Clawban] The user rejected Amendment #{seq} on mission \"{title}\" (stages: {stages}): {}. Keep the frozen \
             plan as-is or propose a revised amendment if needed.",
            a.summary
        );
    }
    let mut s = format!(
        "[Clawban] The user approved Amendment #{seq} on mission \"{title}\" (stages: {stages}): {}.",
        a.summary
    );
    if let Some(digest) = &m.effective_plan_digest {
        s += &format!(" Effective plan digest is now {}.", digest::short(digest));
    }
    if !a.supersedes.is_empty() {
        let pairs = a
            .supersedes
            .iter()
            .map(|r| format!("{} → {}", r.id, r.replacement_id));
        s += &format!(" Superseded ACs: {}.", list(pairs));
    }
    if !a.updated_briefs.is_empty() {
        let tags = list(a.updated_briefs.iter().map(|u| &u.stage_tag));
        s += &format!(" Updated frozen stage brief(s) and card notes for: {tags}.");
    }
    s
}

/// The title of the notification for a proposed amendment.
pub fn amendment_title(m: &Mission, a: &MissionAmendment) -> String {
    format!("Amendment #{} proposed for \"{}\"", a.seq, m.title)
}

/// The title of the notification for a question.
pub fn question_title(m: &Mission) -> String {
    format!("Decision for \"{}\"", m.title)
}
