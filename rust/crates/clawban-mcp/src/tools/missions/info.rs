//! A mission as the tools show it.

use std::collections::BTreeMap;

use clawban_domain::board::link::DeepLink;
use clawban_domain::mission::acceptance::AcceptanceItem;
use clawban_domain::mission::amendment::MissionAmendment;
use clawban_domain::mission::build::{pull_request, stage_card, status};
use clawban_domain::mission::checks::{CheckKind, MissionCheck, RunBy};
use clawban_domain::mission::dag::{dependency_tags, wave_numbers};
use clawban_domain::mission::model::Mission;
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::mission::plan::{MissionStage, stage_tag};
use clawban_domain::mission::proof::{open_head, stale_acceptance};
use clawban_domain::mission::review::{LensVerdict, MissionReview, ReviewLens};
use clawban_domain::mission::scoping::ScopeCoverage;
use clawban_domain::mission::site::Site;
use clawban_domain::mission::strings::checking;
use clawban_domain::pr::PullRequestRef;
use serde::Serialize;

use crate::tools::show::iso;

/// Said for a stage nobody has shown working.
const NO_PROOF: &str = "missing";

#[derive(Serialize)]
pub(crate) struct MissionInfo {
    id: String,
    title: String,
    goal: String,
    phase: &'static str,
    autonomy: &'static str,
    link: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    milestone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    base_branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    canvas: Option<String>,
    decisions: Vec<Decision>,
    agent_defaults: Vec<String>,
    waiting_on_user: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_revision: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expected_lenses: Option<Vec<&'static str>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stages: Vec<Stage>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    replanning: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    checks: Option<Vec<Check>>,
    /// What each check looks for.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sweeps: Vec<Sweep>,
    #[serde(skip_serializing_if = "Option::is_none")]
    review: Option<Review>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scoping: Option<Vec<Scoping>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    acceptance: Option<Vec<Acceptance>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_plan_digest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    effective_plan_digest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    frozen_at: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    amendments: Vec<Amendment>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    escapes: Vec<Escape>,
}

#[derive(Serialize)]
struct Decision {
    id: String,
    question: String,
    answer: String,
}

#[derive(Default, Serialize)]
struct Stage {
    id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    brief: Option<String>,
    wave: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    deps: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    write_scopes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    card: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    card_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pr: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pr_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prs: Option<Vec<Pull>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proof: Option<String>,
    /// Said when it follows the pull request's description.
    #[serde(skip_serializing_if = "Option::is_none")]
    proof_source: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proof_head_sha: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proof_pr_url: Option<String>,
    #[serde(flatten)]
    stale: Option<Stale>,
}

/// Commits were pushed after the proof.
#[derive(Serialize)]
struct Stale {
    proof_stale: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_head_sha: Option<String>,
}

impl Stale {
    fn at(head: Option<&str>) -> Self {
        Self {
            proof_stale: true,
            current_head_sha: head.map(str::to_owned),
        }
    }
}

#[derive(Serialize)]
struct Pull {
    number: u64,
    url: String,
    state: &'static str,
}

#[derive(Serialize)]
struct Check {
    check: &'static str,
    name: &'static str,
    state: &'static str,
    summary: String,
    findings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    by: Option<&'static str>,
}

#[derive(Serialize)]
struct Sweep {
    check: &'static str,
    means: &'static str,
}

#[derive(Serialize)]
struct Review {
    verdict: &'static str,
    raw_verdict: &'static str,
    summary: String,
    findings: Vec<String>,
    by: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_revision: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    lenses: Vec<Lens>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    disagreements: Vec<String>,
}

#[derive(Serialize)]
struct Lens {
    lens: &'static str,
    label: &'static str,
    verdict: &'static str,
    summary: String,
    findings: Vec<String>,
}

#[derive(Serialize)]
struct Scoping {
    lens: &'static str,
    status: &'static str,
    citations: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit_reason: Option<String>,
}

#[derive(Serialize)]
struct Acceptance {
    id: String,
    text: String,
    stage: String,
    proof_signal: String,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    superseded_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    evidence: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proof_head_sha: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    verified_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    effective_status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stale_diff: Option<String>,
    #[serde(flatten)]
    stale: Option<Stale>,
}

#[derive(Serialize)]
struct Amendment {
    seq: u32,
    reason: String,
    affected_stages: Vec<String>,
    summary: String,
    status: &'static str,
    proposed_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    approved_at: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    supersedes_ac: Vec<Supersession>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    updated_briefs: Vec<Brief>,
}

#[derive(Serialize)]
struct Supersession {
    id: String,
    replacement_id: String,
    replacement_text: String,
    stage_tag: String,
    proof_signal: String,
}

#[derive(Serialize)]
struct Brief {
    stage: String,
    brief: String,
}

#[derive(Serialize)]
struct Escape {
    stage: String,
    kind: &'static str,
    description: String,
    recorded_at: String,
}

fn stage(i: usize, wave: usize, mission: &Mission, site: &Site<'_>) -> Stage {
    let stage = &mission.stages[i];
    let card = stage_card(stage, site);
    let pull = pull_request(card);
    let mut info = Stage {
        id: stage_tag(i),
        title: stage.title.clone(),
        wave,
        deps: stage
            .deps
            .as_ref()
            .map(|_| dependency_tags(&mission.stages, i)),
        write_scopes: stage.scopes().to_vec(),
        size: stage.size.map(|size| size.as_str()),
        card: stage.card_id.map(|id| id.to_string()),
        status: Some(status(card, site).as_str()),
        pr: pull.map(|pull| pull.number),
        pr_url: pull.map(|pull| pull.url.clone()),
        ..Stage::default()
    };
    if matches!(mission.phase, MissionPhase::Build | MissionPhase::Checks) {
        let head = open_head(stage, card, site);
        prove(&mut info, stage);
        let proof = stage.proof.as_ref();
        info.proof_head_sha = proof.and_then(|proof| proof.head_sha.clone());
        info.proof_pr_url = proof.and_then(|proof| proof.pr_url.clone());
        info.stale = stage.stale_diff(head).map(|_| Stale::at(head));
    }
    info
}

fn prove(info: &mut Stage, stage: &MissionStage) {
    let proof = stage.shown_proof().map(|proof| proof.text.clone());
    info.proof = Some(proof.unwrap_or_else(|| NO_PROOF.to_owned()));
    info.proof_source = stage.proof_from_pr().then_some("pr");
}

impl Check {
    fn of(check: &MissionCheck) -> Self {
        Self {
            check: check.kind.as_str(),
            name: check.kind.label(),
            state: check.state.as_str(),
            summary: check.summary.clone(),
            findings: check.findings.clone(),
            by: check.by.map(RunBy::as_str),
        }
    }
}

impl Review {
    fn of(review: &MissionReview) -> Self {
        let lens = |lens: &LensVerdict| Lens {
            lens: lens.lens.as_str(),
            label: lens.lens.label(),
            verdict: lens.verdict.as_str(),
            summary: lens.summary.clone(),
            findings: lens.findings.clone(),
        };
        Self {
            verdict: review.effective_verdict().as_str(),
            raw_verdict: review.verdict.as_str(),
            summary: review.summary.clone(),
            findings: review.findings.clone(),
            by: review.by.as_str(),
            plan_revision: review.plan_revision,
            lenses: review.lenses.iter().map(lens).collect(),
            disagreements: review.disagreements.clone(),
        }
    }
}

impl Scoping {
    fn of(cover: &ScopeCoverage) -> Self {
        Self {
            lens: cover.lens.as_str(),
            status: cover.status.as_str(),
            citations: cover.citations.clone(),
            limit_reason: cover.limit_reason.clone(),
        }
    }
}

impl Acceptance {
    /// `stale` is how far the pull request moved on since, by criterion.
    fn of(
        item: &AcceptanceItem,
        stale: &BTreeMap<String, String>,
        mission: &Mission,
        site: &Site<'_>,
    ) -> Self {
        let diff = stale.get(&item.id.to_uppercase()).cloned();
        let mut stages = mission.stages.iter().enumerate();
        let is_its = |i: usize| stage_tag(i).eq_ignore_ascii_case(&item.stage_tag);
        let stage = stages.find(|(i, _)| is_its(*i)).map(|(_, stage)| stage);
        let head = stage.and_then(|stage| open_head(stage, stage_card(stage, site), site));
        Self {
            id: item.id.clone(),
            text: item.text.clone(),
            stage: item.stage_tag.clone(),
            proof_signal: item.proof_signal.clone(),
            status: item.status.as_str(),
            superseded_by: item.superseded_by.clone(),
            evidence: item.evidence.clone(),
            proof_head_sha: item.proof_head_sha.clone(),
            verified_at: item.verified_at.map(iso),
            effective_status: diff.as_ref().map(|_| "stale"),
            stale: diff.as_ref().map(|_| Stale::at(head)),
            stale_diff: diff,
        }
    }
}

impl Amendment {
    fn of(amendment: &MissionAmendment) -> Self {
        let superseded = amendment.supersedes.iter().map(|s| Supersession {
            id: s.id.clone(),
            replacement_id: s.replacement_id.clone(),
            replacement_text: s.replacement_text.clone(),
            stage_tag: s.stage_tag.clone(),
            proof_signal: s.proof_signal.clone(),
        });
        let briefs = amendment.updated_briefs.iter().map(|b| Brief {
            stage: b.stage_tag.clone(),
            brief: b.brief.clone(),
        });
        Self {
            seq: amendment.seq,
            reason: amendment.reason.clone(),
            affected_stages: amendment.affected_stages.clone(),
            summary: amendment.summary.clone(),
            status: amendment.status.as_str(),
            proposed_at: iso(amendment.proposed_at),
            approved_at: amendment.approved_at.map(iso),
            supersedes_ac: superseded.collect(),
            updated_briefs: briefs.collect(),
        }
    }
}

/// `items`, unless there are none.
fn some<T, U>(items: &[T], show: impl Fn(&T) -> U) -> Option<Vec<U>> {
    (!items.is_empty()).then(|| items.iter().map(show).collect())
}

impl MissionInfo {
    pub(super) fn of(m: &Mission, site: &Site<'_>) -> Self {
        let waves = wave_numbers(&m.stages);
        let stages = waves.iter().enumerate();
        let stale = stale_acceptance(m, site);
        let has_checks = matches!(m.phase, MissionPhase::Checks | MissionPhase::Done);
        let decisions = m.decisions.iter().map(|decision| Decision {
            id: decision.tag(),
            question: decision.question.clone(),
            answer: decision.answer.clone(),
        });
        let escapes = m.escapes.iter().map(|escape| Escape {
            stage: escape.stage_tag.clone(),
            kind: escape.kind.as_str(),
            description: escape.description.clone(),
            recorded_at: iso(escape.recorded_at),
        });
        Self {
            id: m.id.to_string(),
            title: m.title.clone(),
            goal: m.goal.clone(),
            phase: m.phase.as_str(),
            autonomy: m.autonomy.as_str(),
            link: DeepLink::Mission(m.id).to_string(),
            milestone: m.milestone.clone(),
            base_branch: m.base_branch.clone(),
            notes: m.notes.clone(),
            canvas: m.canvas_id.as_ref().map(ToString::to_string),
            decisions: decisions.collect(),
            agent_defaults: m.agent_defaults.clone(),
            waiting_on_user: m.questions.iter().map(|q| q.question.clone()).collect(),
            plan: m.plan.clone(),
            plan_revision: m.plan_revision,
            expected_lenses: None,
            stages: stages.map(|(i, wave)| stage(i, *wave, m, site)).collect(),
            replanning: m.is_replanning(),
            checks: (has_checks || !m.checks.is_empty())
                .then(|| m.checks.iter().map(Check::of).collect()),
            sweeps: Vec::new(),
            review: m.review.as_ref().map(Review::of),
            scoping: some(&m.scoping, Scoping::of),
            acceptance: some(&m.acceptance, |a| Acceptance::of(a, &stale, m, site)),
            original_plan_digest: m.original_plan_digest.clone(),
            effective_plan_digest: m.effective_plan_digest.clone(),
            frozen_at: m.frozen_at.map(iso),
            amendments: m.amendments.iter().map(Amendment::of).collect(),
            escapes: escapes.collect(),
        }
    }

    /// With what its reviewer reads: every brief, and what the review has to cover.
    pub(super) fn to_review(m: &Mission, site: &Site<'_>) -> Self {
        let mut info = Self::of(m, site);
        info.plan_revision.get_or_insert(0);
        info.expected_lenses = Some(ReviewLens::ALL.iter().map(|lens| lens.as_str()).collect());
        info.scoping.get_or_insert_default();
        info.acceptance.get_or_insert_default();
        for (shown, stage) in info.stages.iter_mut().zip(&m.stages) {
            shown.brief = Some(stage.brief.clone());
            shown.status = None;
        }
        info
    }

    /// With what the closing checks read: every stage's pull requests, and what each check looks for.
    pub(super) fn to_check(m: &Mission, site: &Site<'_>) -> Self {
        let mut info = Self::of(m, site);
        for (shown, stage) in info.stages.iter_mut().zip(&m.stages) {
            let card = stage_card(stage, site);
            let agent = card.and_then(|card| card.agent.as_ref());
            let pulls = agent.map_or(&[][..], |agent| &agent.pull_requests);
            let pull = |pull: &PullRequestRef| Pull {
                number: pull.number,
                url: pull.url.clone(),
                state: pull.state.map_or("unknown", |state| state.as_str()),
            };
            shown.card_title = card.map(|card| card.title.clone());
            shown.prs = Some(pulls.iter().map(pull).collect());
        }
        let sweep = |kind: &CheckKind| Sweep {
            check: kind.as_str(),
            means: checking::meaning(*kind),
        };
        info.sweeps = CheckKind::ALL.iter().map(sweep).collect();
        info
    }

    /// Something in it was written by others: a pull request's description.
    pub(super) fn has_outside_words(&self) -> bool {
        self.stages.iter().any(|stage| stage.proof_source.is_some())
    }
}
