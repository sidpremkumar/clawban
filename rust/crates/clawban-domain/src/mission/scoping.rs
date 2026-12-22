//! How far the planning looked before the plan was written: four lenses, each searched or honestly not.

use serde::{Deserialize, Serialize};

use super::strings::refusals::ScopingError;
use super::text;

const MAX_CITATIONS: usize = 20;
const CITATION_LIMIT: usize = 300;
const REASON_LIMIT: usize = 400;

named_enum! {
    /// Where a change could reach.
    pub enum ScopeLens {
        Code = "code",
        ProductSurfaces = "product_surfaces",
        RelatedFeatures = "related_features",
        History = "history",
    }
}

named_enum! {
    /// What looking through a lens came to.
    pub enum ScopeStatus {
        Covered = "covered",
        NothingFound = "nothing_found",
        NotSearched = "not_searched",
    }
}

/// What one lens covered.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeCoverage {
    pub lens: ScopeLens,
    pub status: ScopeStatus,
    /// Files, issues or pages read.
    #[serde(default)]
    pub citations: Vec<String>,
    /// Why it wasn't searched, or not fully.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_reason: Option<String>,
}

/// A lens's coverage as the planner sent it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScopingDraft {
    pub lens: String,
    pub status: String,
    pub citations: Vec<String>,
    pub limit_reason: Option<String>,
}

/// The coverage to keep, in the lenses' order: each lens at most once, a covered one with a citation and an
/// unsearched one with its reason.
pub fn accept(drafts: &[ScopingDraft]) -> Result<Vec<ScopeCoverage>, ScopingError> {
    if drafts.len() > ScopeLens::ALL.len() {
        return Err(ScopingError::TooMany(drafts.len()));
    }
    let mut out: Vec<ScopeCoverage> = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let lens = ScopeLens::parse(draft.lens.trim()).ok_or(ScopingError::UnknownLens)?;
        if out.iter().any(|c| c.lens == lens) {
            return Err(ScopingError::Repeated(lens));
        }
        let status =
            ScopeStatus::parse(draft.status.trim()).ok_or(ScopingError::UnknownStatus(lens))?;
        let citations = text::entries(&draft.citations, MAX_CITATIONS, CITATION_LIMIT);
        let limit_reason =
            text::filled(draft.limit_reason.as_deref()).map(|r| text::first(&r, REASON_LIMIT));
        match status {
            ScopeStatus::Covered if citations.is_empty() => {
                return Err(ScopingError::NoCitation(lens));
            }
            ScopeStatus::NotSearched if limit_reason.is_none() => {
                return Err(ScopingError::NoReason(lens));
            }
            _ => {}
        }
        out.push(ScopeCoverage {
            lens,
            status,
            citations,
            limit_reason,
        });
    }
    out.sort_by_key(|c| c.lens);
    Ok(out)
}

/// The coverage to show for each lens that has any. Saved data may repeat a lens: the last entry wins.
pub fn by_lens(all: &[ScopeCoverage]) -> Vec<&ScopeCoverage> {
    ScopeLens::ALL
        .iter()
        .filter_map(|lens| all.iter().rfind(|c| c.lens == *lens))
        .collect()
}
