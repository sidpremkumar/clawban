//! Whether a plan's stages hold together: dependencies that exist and don't go round, valid write scopes and sizes,
//! and no two stages free to run at once that could write the same file.

use std::collections::BTreeSet;

use super::dag;
use super::plan::{MissionStage, StageDraft, StageSize, stage_tag};
use super::scope::{self, RepoFile, Scope};
use super::strings::refusals::{PlanError, PlanIssue};
use crate::ids::StageId;

/// The files a repo tracks. What reads them is outside this crate, and should have read them already: this is asked
/// while a plan is being submitted.
pub trait RepoFiles {
    /// Every file tracked at the head of the board's repo, relative to its root. `None` when it has no repo, or it
    /// couldn't be read.
    fn tracked(&self) -> Option<Vec<String>>;
}

/// A board without a repo.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoRepo;

impl RepoFiles for NoRepo {
    fn tracked(&self) -> Option<Vec<String>> {
        None
    }
}

impl RepoFiles for Vec<String> {
    fn tracked(&self) -> Option<Vec<String>> {
        Some(self.clone())
    }
}

/// The stages to keep, each with the id `id_of` its index, or every problem with them.
pub fn validate(
    drafts: &[StageDraft],
    repo: &dyn RepoFiles,
    id_of: impl Fn(usize) -> StageId,
) -> Result<Vec<MissionStage>, PlanError> {
    let mut issues: Vec<PlanIssue> = Vec::new();
    let ordered = drafts.iter().any(|d| d.deps.is_some());
    let before: Vec<Vec<usize>> = drafts
        .iter()
        .enumerate()
        .map(|(i, d)| resolve(d.deps.as_deref(), i, drafts.len(), &mut issues))
        .collect();
    issues.extend(dag::cycles(&before).into_iter().map(PlanIssue::Cycle));

    let ids: Vec<StageId> = (0..drafts.len()).map(id_of).collect();
    let mut stages: Vec<MissionStage> = Vec::with_capacity(drafts.len());
    let mut scopes: Vec<Vec<Scope>> = Vec::with_capacity(drafts.len());
    for (i, draft) in drafts.iter().enumerate() {
        let size = check_size(draft, i, &mut issues);
        let checked = check_scopes(draft, i, &mut issues);
        let shown: Vec<String> = checked.iter().map(Scope::shown).collect();
        stages.push(MissionStage {
            deps: ordered.then(|| before[i].iter().map(|d| ids[*d]).collect()),
            write_scopes: (!shown.is_empty()).then_some(shown),
            size,
            ..MissionStage::new(ids[i], draft.title.trim(), draft.brief.trim())
        });
        scopes.push(checked);
    }
    if ordered {
        check_overlaps(&scopes, &dag::ancestors(&before), repo, &mut issues);
    }
    if issues.is_empty() {
        Ok(stages)
    } else {
        Err(PlanError::Invalid(issues))
    }
}

/// The indices of the stages `deps` names, each once.
fn resolve(
    deps: Option<&[String]>,
    stage: usize,
    count: usize,
    issues: &mut Vec<PlanIssue>,
) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for raw in deps.unwrap_or(&[]) {
        let name = raw.trim();
        let index = name
            .strip_prefix(['S', 's'])
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1))
            .filter(|i| *i < count);
        match index {
            Some(i) if out.contains(&i) => {}
            Some(i) => out.push(i),
            None => issues.push(PlanIssue::UnknownDependency {
                stage,
                name: name.to_owned(),
                count,
            }),
        }
    }
    out
}

fn check_size(draft: &StageDraft, stage: usize, issues: &mut Vec<PlanIssue>) -> Option<StageSize> {
    let raw = draft.size.as_deref()?;
    let name = raw.trim().to_uppercase();
    let size = StageSize::parse(&name);
    if size.is_none() && !name.is_empty() {
        issues.push(PlanIssue::UnknownSize {
            stage,
            size: raw.to_owned(),
        });
    }
    size
}

fn check_scopes(draft: &StageDraft, stage: usize, issues: &mut Vec<PlanIssue>) -> Vec<Scope> {
    let mut out: Vec<Scope> = Vec::new();
    for raw in draft.write_scopes.as_deref().unwrap_or(&[]) {
        match Scope::parse(raw) {
            Ok(scope) => out.push(scope),
            Err(issue) => issues.push(PlanIssue::Scope { stage, issue }),
        }
    }
    issues.extend(
        scope::conflicting_new(&out)
            .into_iter()
            .map(|(a, b)| PlanIssue::ConflictingNew { stage, a, b }),
    );
    out
}

fn check_overlaps(
    scopes: &[Vec<Scope>],
    ancestors: &[BTreeSet<usize>],
    repo: &dyn RepoFiles,
    issues: &mut Vec<PlanIssue>,
) {
    let files = repo.tracked().map(RepoFile::all);
    for i in 0..scopes.len() {
        for j in i + 1..scopes.len() {
            if ancestors[j].contains(&i) || ancestors[i].contains(&j) {
                continue;
            }
            let found = scope::overlap(
                &scopes[i],
                &stage_tag(i),
                &scopes[j],
                &stage_tag(j),
                files.as_deref(),
            );
            issues.extend(found.err().map(PlanIssue::Overlap));
        }
    }
}
