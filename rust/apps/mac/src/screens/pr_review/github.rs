//! Reading the queue and its pull requests from GitHub through `gh`. Only reads, and never on the UI thread. What the
//! user posts goes through [`super::act`].

use std::sync::Arc;

use clawban_domain::pr::ids::{PrId, RepoId};
use clawban_integrations::github::pr::Listed;
use clawban_integrations::github::review::linear::LinearReview;
use clawban_integrations::github::review::queue::{self, Queue};
use clawban_integrations::github::review::{
    ChangedFile, Person, PrDetail, assignable_users, detail, files,
};
use clawban_integrations::github::{Client, GhError};

/// Where pull requests come from. The demo and tests have their own. Each call blocks until GitHub answered.
pub trait Reads: Send + Sync {
    /// Why it isn't worth asking now, unless the user wants it.
    fn paused(&self) -> Option<GhError> {
        None
    }

    fn queue(&self, searches: &[String], pinned: &[PrId]) -> Result<Queue, GhError>;
    fn detail(&self, pr: &PrId) -> Result<PrDetail, GhError>;
    fn files(&self, pr: &PrId) -> Result<Listed<ChangedFile>, GhError>;
    /// Who can be asked for a review.
    fn people(&self, repo: &RepoId) -> Result<Vec<Person>, GhError>;
    /// The pull request behind one of Linear's review links.
    fn linear_pull(&self, link: &LinearReview) -> Result<PrId, GhError>;
}

pub struct FromGitHub(pub Arc<Client>);

impl Reads for FromGitHub {
    fn paused(&self) -> Option<GhError> {
        self.0.paused()
    }

    fn queue(&self, searches: &[String], pinned: &[PrId]) -> Result<Queue, GhError> {
        queue::load(&self.0, searches, pinned)
    }

    fn detail(&self, pr: &PrId) -> Result<PrDetail, GhError> {
        detail(&self.0, pr)
    }

    fn files(&self, pr: &PrId) -> Result<Listed<ChangedFile>, GhError> {
        files(&self.0, pr)
    }

    fn people(&self, repo: &RepoId) -> Result<Vec<Person>, GhError> {
        assignable_users(&self.0, repo)
    }

    fn linear_pull(&self, link: &LinearReview) -> Result<PrId, GhError> {
        link.find(&self.0)
    }
}
