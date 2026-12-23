//! What the queue on the left lists, its repos and their pull requests, and the tree of a pull request's files. Each is made
//! again only when what it is of changed.

#[cfg(test)]
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use clawban_domain::ids::BoardId;
use clawban_domain::pr::ids::PrId;
use clawban_engine::query::View;
use clawban_integrations::github::review::{ChangedFile, PrSummary};
use clawban_integrations::github::tree::{self, Node};
use clawban_store::settings::Settings;

use super::rules;
use super::state::{Reviews, Shown};
use crate::shell::kept::{Kept, Made, Same};
use crate::shell::state::AppState;

/// What was made of the queue last.
#[derive(Default)]
pub struct Lists {
    last: Kept<Sources, Listing>,
    /// How many lines were built.
    #[cfg(test)]
    pub built: Cell<usize>,
    /// How often the queue was filtered apart from that.
    #[cfg(test)]
    pub filtered: Cell<usize>,
}

impl Lists {
    /// How often the queue was filtered, grouped and sorted.
    #[cfg(test)]
    pub fn count(&self) -> u64 {
        self.last.count()
    }
}

type Files = Vec<ChangedFile>;

/// The tree of a pull request's files.
#[derive(Default)]
pub struct Trees {
    /// By the files as they were read, and what is typed to find some.
    nodes: Kept<(Same<Files>, String), Vec<Node>>,
    folders: Kept<Same<Files>, HashMap<String, Vec<String>>>,
}

impl Trees {
    /// What the filter leaves of the files.
    pub fn nodes(&self, files: &Arc<Files>, filter: &str) -> Made<Vec<Node>> {
        let from = (Same::of(files), filter.to_owned());
        let build = |from: &(_, String)| tree::build(&tree::filtered(files, &from.1));
        self.nodes.get(from, build)
    }

    /// The files under each folder, whatever the filter leaves.
    pub fn folders(&self, files: &Arc<Files>) -> Made<HashMap<String, Vec<String>>> {
        self.folders.get(Same::of(files), |_| {
            let mut out: HashMap<String, Vec<String>> = HashMap::new();
            for path in files.iter().map(|file| &file.path) {
                for (end, _) in path.match_indices('/') {
                    let folder = out.entry(path[..end].to_owned()).or_default();
                    folder.push(path.clone());
                }
            }
            out
        })
    }

    /// How often each was made.
    #[cfg(test)]
    pub fn counts(&self) -> [u64; 2] {
        [self.nodes.count(), self.folders.count()]
    }
}

/// What the queue is put together from.
#[derive(PartialEq)]
struct Sources {
    prs: Rc<Vec<PrSummary>>,
    /// The boards as they were: what the user hid, folded, ordered and saw is on the board.
    view: Same<View>,
    board: BoardId,
    query: String,
    /// The bots whose threads are counted.
    settings: Same<Settings>,
}

/// The queue as it is drawn.
#[derive(Default)]
pub struct Listing {
    /// How many there are without the search.
    pub count: usize,
    /// The first of those, in GitHub's order.
    pub first: Option<PrId>,
    /// The repos in their order.
    pub repos: Rc<[String]>,
    pub lines: Vec<Line>,
}

pub struct Line {
    /// By its place, as if it had none: a row that moves is drawn where it now is.
    pub key: Rc<str>,
    /// Stands for all it says but the time. Selecting a pull request changes the board, and then only what looks different
    /// is built again.
    pub stamp: u64,
    pub of: Of,
}

#[derive(Hash)]
pub enum Of {
    Repo(RepoLine),
    Pull(Box<PullLine>),
}

#[derive(Hash)]
pub struct RepoLine {
    pub repo: String,
    pub count: usize,
    pub new: usize,
    pub is_folded: bool,
}

#[derive(Hash)]
pub struct PullLine {
    pub pr: PrSummary,
    pub is_new: bool,
    pub has_chat: bool,
}

impl Listing {
    fn of(shown: &Shown, prs: &[PrSummary], query: &str, bots: &[String]) -> Self {
        let config = &shown.config;
        let queue = rules::visible(prs, config);
        let groups = rules::groups(&queue, config, query);
        let repos: Rc<[String]> = groups.iter().map(|group| group.repo.clone()).collect();
        let mut lines = Vec::new();
        let mut add = |of: Of| {
            let mut stamp = DefaultHasher::new();
            of.hash(&mut stamp);
            match &of {
                Of::Repo(_) => repos.hash(&mut stamp),
                Of::Pull(_) => bots.hash(&mut stamp),
            }
            lines.push(Line {
                key: format!("review-line-{}", lines.len()).into(),
                stamp: stamp.finish(),
                of,
            });
        };
        for group in groups {
            let is_new = |pr: &&PrSummary| rules::is_updated(config, pr);
            let is_folded = config.collapsed_repos.contains(&group.repo);
            add(Of::Repo(RepoLine {
                count: group.prs.len(),
                new: group.prs.iter().copied().filter(is_new).count(),
                is_folded,
                repo: group.repo,
            }));
            for pr in group.prs.into_iter().filter(|_| !is_folded) {
                add(Of::Pull(Box::new(PullLine {
                    pr: pr.clone(),
                    is_new: rules::is_updated(config, pr),
                    has_chat: rules::has_chat(config, &pr.id),
                })));
            }
        }
        Self {
            count: queue.len(),
            first: queue.first().map(|pr| pr.id.clone()),
            repos,
            lines,
        }
    }
}

impl AppState {
    /// What there is to draw of a board's queue. It is only made again when GitHub, the board or the search changed.
    pub(super) fn listed_queue(&self, reviews: &Reviews, shown: &Shown) -> Made<Listing> {
        let queue = reviews.queues.get(&shown.board);
        let settings = self.settings();
        let sources = Sources {
            prs: queue.map(|queue| Rc::clone(&queue.prs)).unwrap_or_default(),
            view: shown.view.clone(),
            board: shown.board,
            query: reviews.search.text.to_string(),
            settings: Same::of(&settings),
        };
        reviews.lists.last.get(sources, |from| {
            Listing::of(shown, &from.prs, &from.query, &settings.review.bots)
        })
    }
}
