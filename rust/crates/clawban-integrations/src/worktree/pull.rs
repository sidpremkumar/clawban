//! Whether a worktree's work is in a merged pull request of the project.

use std::time::Duration;

use clawban_domain::pr::{PrDetails, PrState};

use super::parse::{self, GhPr};
use super::safety::{Checks, Report, VerifiedPr, said};
use super::violation::Violation;
use crate::git::is_valid_ref;
use crate::process::{Invocation, Tool};

const GH: Duration = Duration::from_secs(10);

impl Checks<'_> {
    /// Finds the pull request. Says whether it is merged with exactly the commit the worktree is at: then nothing in it
    /// is unpushed, even when it was squashed and its branch deleted.
    pub(super) fn pull_request(&self, report: &mut Report) -> bool {
        let Some(branch) = &report.branch else {
            report.violations.push(Violation::NoBranch);
            return false;
        };
        let pr = match self.find_pr(branch) {
            Ok(pr) => pr,
            Err(violation) => {
                report.violations.push(violation);
                return false;
            }
        };
        let violation = match pr.state.as_str() {
            "CLOSED" => Some(Violation::ClosedUnmerged {
                url: pr.url.clone(),
            }),
            "MERGED" => match (&pr.head, &report.head) {
                (None, _) => Some(Violation::NoMergedHead),
                (_, None) => Some(Violation::HeadUnknown(
                    "Worktree has no HEAD commit.".into(),
                )),
                (Some(merged), Some(head)) if merged.eq_ignore_ascii_case(head) => None,
                (Some(merged), Some(head)) => Some(Violation::OtherHead {
                    worktree: head.clone(),
                    merged: merged.clone(),
                }),
            },
            state => Some(Violation::NotMerged {
                state: state.to_owned(),
            }),
        };
        report.pr = Some(pr);
        let is_merged = violation.is_none();
        report.violations.extend(violation);
        is_merged
    }

    fn find_pr(&self, branch: &str) -> Result<VerifiedPr, Violation> {
        let many = |count| Violation::ManyPrs {
            count,
            branch: branch.to_owned(),
        };
        let known = self.target.known_prs.iter();
        let known: Vec<&PrDetails> = known
            .filter(|pr| pr.head_ref_name.as_deref() == Some(branch))
            .collect();
        if known.len() > 1 {
            return Err(many(known.len()));
        }
        // What is known of a merged one doesn't say which repository its branch is in, so GitHub is asked.
        let known = known.first();
        if let Some(pr) = known.filter(|pr| pr.state != PrState::Merged) {
            return Ok(VerifiedPr {
                url: Some(pr.url.clone()),
                state: pr.state.as_str().to_uppercase(),
                head: pr.head_sha.clone(),
                merged_at: pr.merged_at,
            });
        }
        let mut prs = self.prs_of(branch)?;
        if let Some(known) = known {
            let is_known = |url: &str| url.trim().eq_ignore_ascii_case(known.url.trim());
            prs.retain(|pr| pr.url.as_deref().is_some_and(is_known));
        }
        let from = prs.first().map(GhPr::head_repo);
        // Anybody can have a branch with the same name in a fork.
        prs.retain(GhPr::is_from_own_repo);
        if prs.len() > 1 {
            return Err(many(prs.len()));
        }
        let pr = prs.pop().ok_or_else(|| {
            let branch = branch.to_owned();
            match from {
                Some(from) => Violation::ForeignPr { branch, from },
                None => Violation::NoPr { branch },
            }
        })?;
        let trimmed = |text: Option<String>| {
            let text = text?.trim().to_owned();
            (!text.is_empty()).then_some(text)
        };
        Ok(VerifiedPr {
            merged_at: pr.merged_at(),
            state: pr.state.trim().to_uppercase(),
            head: trimmed(pr.head_ref_oid),
            url: trimmed(pr.url),
        })
    }

    /// The project's pull requests from a branch with this name, those from forks too.
    fn prs_of(&self, branch: &str) -> Result<Vec<GhPr>, Violation> {
        if !is_valid_ref(branch) {
            let why = format!("Unsafe branch name \"{branch}\".");
            return Err(Violation::PrUnknown(why));
        }
        let args = ["pr", "list", "--head", branch, "--state", "all"];
        let fields = "state,headRefOid,mergedAt,url,headRepository,headRepositoryOwner";
        let more = ["--limit", "100", "--json", fields];
        let run = Invocation::new(Tool::Gh, args.into_iter().chain(more))
            .in_folder(self.repo)
            .timeout(GH);
        let json = said(self.runner, &run, "gh pr list").map_err(Violation::PrUnknown)?;
        parse::gh_prs(&json)
            .ok_or_else(|| Violation::PrUnknown("Malformed JSON from gh pr list.".to_owned()))
    }
}
