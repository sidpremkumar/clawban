//! The plan's fingerprint: a SHA-256 over what the user approved, the same on every machine and in every version.
//!
//! It covers the decisions, the stages (tag, title, brief, dependencies, write scopes, size), the acceptance
//! criteria and the approved amendments. It leaves out everything the build changes: cards, proof, evidence, notes,
//! escapes, times and ids.

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::acceptance::AcceptanceItem;
use super::amendment::{AcceptanceSupersession, MissionAmendment, StageBriefUpdate};
use super::dag;
use super::model::Mission;
use super::plan::stage_tag;
use super::text::{first, normalized, same};

/// The canonical form that a plan's digest is made from.
pub const VERSION: u32 = 1;

// Fields are hashed in this order, which has to stay alphabetical: that's what the canonical form is.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Projection {
    acceptance: Vec<Acceptance>,
    applied_amendments: Vec<Amendment>,
    decisions: Vec<Decision>,
    digest_version: u32,
    stages: Vec<Stage>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Acceptance {
    id: String,
    proof_signal: String,
    stage_tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    superseded_by: Option<String>,
    text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Amendment {
    affected_stages: Vec<String>,
    reason: String,
    seq: u32,
    summary: String,
    #[serde(rename = "supersedesAC", skip_serializing_if = "Vec::is_empty")]
    supersedes: Vec<AcceptanceSupersession>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    updated_briefs: Vec<Brief>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Brief {
    brief: String,
    stage_tag: String,
}

#[derive(Serialize)]
struct Decision {
    answer: String,
    number: u32,
    question: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Stage {
    brief: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    deps: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<&'static str>,
    tag: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    write_scopes: Option<Vec<String>>,
}

/// The digest of the plan as first approved.
pub fn original(mission: &Mission) -> String {
    hash(&project(mission, &[]))
}

/// The digest of the plan with every approved amendment applied, in order. The same as [`original`] until one is.
pub fn effective(mission: &Mission) -> String {
    hash(&project(mission, &mission.approved_amendments()))
}

/// The first eight hex digits, to show.
pub fn short(digest: &str) -> String {
    first(digest.strip_prefix("sha256:").unwrap_or(digest), 8)
}

fn hash(projection: &Projection) -> String {
    // Plain structs of strings and numbers always serialize; an empty digest would say otherwise.
    let json = serde_json::to_vec(projection).unwrap_or_default();
    let bytes: [u8; 32] = Sha256::digest(json).into();
    bytes
        .iter()
        .fold("sha256:".to_owned(), |out, b| format!("{out}{b:02x}"))
}

fn project(mission: &Mission, approved: &[&MissionAmendment]) -> Projection {
    let mut decisions: Vec<Decision> = mission
        .decisions
        .iter()
        .map(|d| Decision {
            answer: normalized(&d.answer),
            number: d.number,
            question: normalized(&d.question),
        })
        .collect();
    decisions.sort_by_key(|d| d.number);
    let mut stages: Vec<Stage> = mission
        .stages
        .iter()
        .enumerate()
        .map(|(i, s)| Stage {
            brief: normalized(&s.brief),
            deps: s
                .deps
                .as_ref()
                .map(|_| dag::dependency_tags(&mission.stages, i)),
            size: s.size.map(super::plan::StageSize::as_str),
            tag: stage_tag(i),
            title: normalized(&s.title),
            write_scopes: s
                .write_scopes
                .as_ref()
                .map(|all| all.iter().map(|w| normalized(w)).collect()),
        })
        .collect();
    let mut acceptance: Vec<Acceptance> = mission
        .acceptance
        .iter()
        .filter(|a| !is_replacement(a, approved))
        .map(|a| Acceptance {
            id: normalized(&a.id),
            proof_signal: normalized(&a.proof_signal),
            stage_tag: normalized(&a.stage_tag).to_uppercase(),
            superseded_by: a.superseded_by.as_deref().map(normalized),
            text: normalized(&a.text),
        })
        .collect();
    let applied = approved
        .iter()
        .map(|a| replay(a, &mut stages, &mut acceptance))
        .collect();
    Projection {
        acceptance,
        applied_amendments: applied,
        decisions,
        digest_version: VERSION,
        stages,
    }
}

/// An approved amendment brought this criterion in; replaying them adds it back, in order, whatever order they were
/// approved in.
fn is_replacement(item: &AcceptanceItem, approved: &[&MissionAmendment]) -> bool {
    approved
        .iter()
        .flat_map(|a| &a.supersedes)
        .any(|s| same(s.replacement_id.trim(), item.id.trim()))
}

fn replay(
    amendment: &MissionAmendment,
    stages: &mut [Stage],
    acceptance: &mut Vec<Acceptance>,
) -> Amendment {
    let supersedes: Vec<AcceptanceSupersession> = amendment
        .supersedes
        .iter()
        .map(|s| AcceptanceSupersession {
            id: normalized(&s.id),
            proof_signal: normalized(&s.proof_signal),
            replacement_id: normalized(&s.replacement_id),
            replacement_text: normalized(&s.replacement_text),
            stage_tag: normalized(&s.stage_tag).to_uppercase(),
        })
        .collect();
    for s in &supersedes {
        if let Some(old) = acceptance.iter_mut().find(|a| same(&a.id, &s.id)) {
            old.superseded_by = Some(s.replacement_id.clone());
        }
        if !acceptance.iter().any(|a| same(&a.id, &s.replacement_id)) {
            acceptance.push(Acceptance {
                id: s.replacement_id.clone(),
                proof_signal: s.proof_signal.clone(),
                stage_tag: s.stage_tag.clone(),
                superseded_by: None,
                text: s.replacement_text.clone(),
            });
        }
    }
    let updated_briefs: Vec<Brief> = amendment
        .updated_briefs
        .iter()
        .map(|StageBriefUpdate { stage_tag, brief }| Brief {
            brief: normalized(brief),
            stage_tag: normalized(stage_tag).to_uppercase(),
        })
        .collect();
    for update in &updated_briefs {
        if let Some(stage) = stages.iter_mut().find(|s| s.tag == update.stage_tag) {
            stage.brief.clone_from(&update.brief);
        }
    }
    Amendment {
        affected_stages: amendment
            .affected_stages
            .iter()
            .map(|t| normalized(t).to_uppercase())
            .collect(),
        reason: normalized(&amendment.reason),
        seq: amendment.seq,
        summary: normalized(&amendment.summary),
        supersedes,
        updated_briefs,
    }
}
