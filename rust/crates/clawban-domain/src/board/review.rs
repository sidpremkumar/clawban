//! What makes a board a pull request review board: where its queue comes from and how the user left it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::coordinator::CoordinatorThread;
use crate::ids::BuddyId;
use crate::pr::ids::PrId;
use crate::time::Timestamp;

/// A pull request by name: `owner/repo#12`.
pub type PrName = String;

/// A pull request, as a review board saves it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReviewPr {
    /// `owner/repo`.
    pub repo: String,
    pub number: u64,
}

impl ReviewPr {
    /// `owner/repo#12`.
    pub fn name(&self) -> PrName {
        format!("{}#{}", self.repo, self.number)
    }
}

impl From<PrId> for ReviewPr {
    fn from(id: PrId) -> Self {
        Self {
            repo: id.repo.to_string(),
            number: id.number,
        }
    }
}

/// The two boards the sidebar offers. There is at most one of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReviewPreset {
    /// Pull requests that wait on the user.
    NeedsReview,
    /// The user's own open ones.
    Mine,
}

const REVIEW_REQUESTED: &str = "is:pr is:open review-requested:@me";

impl ReviewPreset {
    /// The name of its board.
    pub const fn board_name(self) -> &'static str {
        match self {
            Self::NeedsReview => "Needs My Review",
            Self::Mine => "My PRs",
        }
    }

    /// The SF Symbol of its board.
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::NeedsReview => "eye",
            Self::Mine => "person.crop.circle",
        }
    }

    /// The GitHub search that fills its queue.
    pub const fn query(self) -> &'static str {
        match self {
            Self::NeedsReview => REVIEW_REQUESTED,
            Self::Mine => "is:pr is:open author:@me",
        }
    }

    /// The review settings its board starts with.
    pub fn config(self) -> ReviewConfig {
        ReviewConfig {
            queries: vec![self.query().to_owned()],
            shows_own: self == Self::Mine,
            preset: Some(self),
            ..ReviewConfig::default()
        }
    }

    /// The one a board from before there were presets stands for.
    pub fn fitting(config: &ReviewConfig) -> Self {
        let any = |text: &str| config.queries.iter().any(|q| q.contains(text));
        if any("author:@me") && !any("review-requested") {
            Self::Mine
        } else {
            Self::NeedsReview
        }
    }
}

/// A button of a board's own in the review footer, from before they were kept once for the Mac.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BoardReviewAction {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    pub command: String,
}

/// A named thread that reviews several pull requests and remembers them.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewBuddy {
    pub id: BuddyId,
    pub name: String,
    pub emoji: String,
    pub thread: CoordinatorThread,
    /// Every pull request it has been told about.
    #[serde(default)]
    pub prs: Vec<PrName>,
    pub created_at: Timestamp,
    /// Out of the lists until the user brings it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_at: Option<Timestamp>,
}

/// The review settings and view state of a board. A board that has them is a review board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewConfig {
    /// GitHub searches that fill the queue.
    pub queries: Vec<String>,
    /// Added by hand, on top of the searches.
    #[serde(default)]
    pub pinned: Vec<ReviewPr>,
    /// `owner/repo` of the repositories left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_repos: Vec<String>,
    /// Keep the user's own pull requests when a search finds them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shows_own: bool,
    /// Pull requests left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<ReviewPr>,
    /// The one on show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<ReviewPr>,
    /// The board shows its cards instead.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shows_kanban: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chat_hidden: bool,
    /// The thread of each pull request, started with the first message.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub threads: BTreeMap<PrName, CoordinatorThread>,
    /// The board's own buttons; they count until the user saves a list in Settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<BoardReviewAction>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<ReviewPreset>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buddies: Vec<ReviewBuddy>,
    /// The buddy whose chat is on show; `None` shows the pull request's own thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_buddy: Option<BuddyId>,
    /// Files marked viewed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub viewed: BTreeMap<PrName, Vec<String>>,
    /// Repositories the user put first, in order; the rest follow by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repo_order: Vec<String>,
    /// Repositories folded in the queue.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collapsed_repos: Vec<String>,
    /// When each pull request had last changed when it was looked at. `None` until the queue is first read: nothing
    /// is flagged as new before that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<BTreeMap<PrName, Timestamp>>,
}

impl Default for ReviewConfig {
    fn default() -> Self {
        Self {
            queries: vec![REVIEW_REQUESTED.to_owned()],
            pinned: Vec::new(),
            hidden_repos: Vec::new(),
            shows_own: false,
            hidden: Vec::new(),
            selected: None,
            shows_kanban: false,
            chat_hidden: false,
            threads: BTreeMap::new(),
            actions: None,
            preset: None,
            buddies: Vec::new(),
            active_buddy: None,
            viewed: BTreeMap::new(),
            repo_order: Vec::new(),
            collapsed_repos: Vec::new(),
            seen: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_from_before_presets_fits_the_one_its_searches_mean() {
        let with = |queries: &[&str]| ReviewConfig {
            queries: queries.iter().map(|q| (*q).to_owned()).collect(),
            ..ReviewConfig::default()
        };
        let mine = with(&["is:pr author:@me"]);
        assert_eq!(ReviewPreset::fitting(&mine), ReviewPreset::Mine);
        for config in [
            with(&["is:pr author:@me", "review-requested:@me"]),
            with(&["repo:demo/trailhead"]),
        ] {
            assert_eq!(ReviewPreset::fitting(&config), ReviewPreset::NeedsReview);
        }
        assert!(ReviewPreset::Mine.config().shows_own);
    }

    #[test]
    fn a_config_with_only_its_searches_reads_and_saves_small() {
        let json = r#"{"queries":["is:pr is:open"],"pinned":[]}"#;
        let config: ReviewConfig = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&config).unwrap(), json);
        let id = PrId::parse("demo/trailhead#7").unwrap();
        assert_eq!(ReviewPr::from(id).name(), "demo/trailhead#7");
    }
}
