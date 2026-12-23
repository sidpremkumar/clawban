//! Pull requests: which to read, what follows when GitHub says something new, finding the ones agents in Rex open, and
//! labelling them.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::session::Workspace as WorksIn;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::pr::labels::{is_labelable, is_picked, missing_message, prs_to_label};
use clawban_domain::pr::{PrDetails, PrState};
use clawban_domain::time::Span;
use clawban_integrations::github::GhError;
use clawban_integrations::github::cache::Changed;
use clawban_integrations::github::labels::LabelError;

use super::agent::Event;
use super::{Monitor, Progress, Reach};
use crate::automation::labels::{End, Job};
use crate::command::{BoardCommand, BoardField, CardCommand, Command};
use crate::events::Change;
use crate::outbound::OutboundError;
use crate::query::View;

/// Between two searches for the pull requests of a repo's branches.
pub(super) const SEARCH: Span = Span::seconds(30);

/// How "Label existing PRs" went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelReport {
    pub labelled: usize,
    pub failed: usize,
    /// Labels GitHub doesn't have.
    pub missing: Vec<String>,
    /// Why GitHub couldn't be asked.
    pub unavailable: Option<GhError>,
}

/// Every pull request worth reading, each once: the open ones first, so that after a launch what is on screen is there
/// before old merged ones.
pub fn to_read(view: &View) -> Vec<String> {
    let is_over = |state| matches!(state, Some(PrState::Merged | PrState::Closed));
    let agents = view.cards_with_agents().filter_map(|c| c.agent.as_ref());
    let pulls = agents.flat_map(|agent| &agent.pull_requests);
    let (over, open): (Vec<_>, Vec<_>) = pulls.partition(|pull| is_over(pull.state));
    let boards = view.workspace().boards.iter();
    let boards = boards.filter(|board| !board.is_completed());
    let watched = boards.flat_map(|board| &board.watched_prs);
    let urls = open.into_iter().map(|pull| &pull.url);
    let urls = urls.chain(watched.map(|watch| &watch.url));
    let urls = urls.chain(over.into_iter().map(|pull| &pull.url));
    let mut seen = HashSet::new();
    let urls = urls.filter(|url| seen.insert(url.as_str()));
    urls.cloned().collect()
}

/// Those whose agent is at work, which are read more often.
pub fn being_worked_on(view: &View) -> HashSet<String> {
    let agents = view.cards_with_agents().filter_map(|c| c.agent.as_ref());
    let working = agents.filter(|agent| agent.status.is_active());
    let pulls = working.flat_map(|agent| &agent.pull_requests);
    pulls.map(|pull| pull.url.clone()).collect()
}

impl Monitor {
    /// Reads the pull requests whose time has come. It can take a while, so it has a thread of its own.
    pub fn poll_pulls(&self) -> Vec<Progress> {
        self.read_pulls(&to_read(&self.engine.view()), false)
    }

    pub(crate) fn read_pulls(&self, urls: &[String], force: bool) -> Vec<Progress> {
        if urls.is_empty() {
            return Vec::new();
        }
        let working = being_worked_on(&self.engine.view());
        let read = self.eyes.refresh_pulls(urls, &working, force);
        let pause = self.eyes.github_pause();
        self.note_health(|health| {
            health.github = pause.map_or(Reach::Answers, Reach::Silent);
        });
        self.pulls_changed(&read.changed)
    }

    /// GitHub says something new about some pull requests.
    fn pulls_changed(&self, changes: &[Changed]) -> Vec<Progress> {
        let boards: BTreeSet<_> = {
            let view = self.engine.view();
            let cards = changes.iter().flat_map(|c| view.cards_with_pr(&c.new.url));
            cards.map(|card| card.board_id).collect()
        };
        for board in boards {
            self.engine.announce(Change::PullsChanged(board));
        }
        let mut progress = Vec::new();
        for change in changes {
            self.herald.pull_changed(change);
            let cards: Vec<_> = {
                let view = self.engine.view();
                view.cards_with_pr(&change.new.url).map(|c| c.id).collect()
            };
            // One card after the other: two pull requests can be the same agent's.
            for card in cards {
                let event = Event::PullSays(Box::new(change.new.clone()));
                progress.extend(self.happened(card, &event));
            }
        }
        progress
    }

    /// Looks for pull requests on the branches of agents in Rex, which doesn't say when one is opened.
    pub(super) fn search_branches(&self, agents: &[(CardId, CardAgent)]) -> Vec<Progress> {
        let mut folders: BTreeMap<String, Vec<(CardId, String)>> = BTreeMap::new();
        {
            let view = self.engine.view();
            for (id, _) in agents {
                let Some(card) = view.card(*id) else { continue };
                let agent = card.agent.as_ref().filter(|agent| !agent.settled);
                let branch = agent.and_then(|agent| agent.branch.clone());
                let works_in = WorksIn::of(card, view.board(card.board_id)).rex;
                let branch = branch.filter(|branch| !branch.is_empty());
                if let (Some(branch), Some(rex)) = (branch, works_in) {
                    let folder = folders.entry(rex.repo_path.clone()).or_default();
                    folder.push((*id, branch));
                }
            }
        }
        let now = self.engine.now();
        let mut progress = Vec::new();
        for (folder, cards) in folders {
            {
                let searched = &mut self.desk().searched;
                if searched
                    .get(&folder)
                    .is_some_and(|last| now.since(*last) < SEARCH)
                {
                    continue;
                }
                searched.insert(folder.clone(), now);
            }
            let branches: BTreeSet<_> = cards.iter().map(|(_, branch)| branch.clone()).collect();
            let branches: Vec<_> = branches.into_iter().collect();
            let found = self.eyes.find_pulls(&folder, &branches);
            for (card, branch) in cards {
                if let Some(pulls) = found.get(&branch) {
                    let event = Event::PullsFound(pulls.clone());
                    progress.extend(self.happened(card, &event));
                }
            }
        }
        self.follow_up(progress)
    }

    // Labels.

    /// Labels the pull requests that just appeared on a card.
    pub(super) fn label_new(&self, card: CardId, urls: &[String]) {
        let among: HashSet<_> = urls.iter().cloned().collect();
        self.label_those(card, Some(&among));
    }

    /// The card's labels changed: its open pull requests that have none yet get them.
    pub fn label_unlabelled(&self, card: CardId) {
        self.label_those(card, None);
    }

    fn label_those(&self, id: CardId, among: Option<&HashSet<String>>) {
        let view = self.engine.view();
        let Some(card) = view.card(id) else { return };
        let Some(board) = view.board(card.board_id) else {
            return;
        };
        let pulls = prs_to_label(card, board, among, |url| self.eyes.pull(url));
        let jobs = pulls.into_iter().map(|pull| Job {
            card: id,
            pull: pull.url.clone(),
        });
        self.label(jobs.collect());
    }

    /// "Label existing PRs": every open pull request on the board, labelled before or not.
    pub fn label_board(&self, board: BoardId) -> LabelReport {
        let view = self.engine.view();
        let Some(on) = view.board(board) else {
            return LabelReport::default();
        };
        let cards = view.all_cards().on(board).iter();
        let cards = cards.filter(|card| !card.agent_pr_labels(on).is_empty());
        let pulls = cards.flat_map(|card| {
            let pulls = card.agent.iter().flat_map(|agent| &agent.pull_requests);
            pulls.map(|pull| (card.id, pull))
        });
        let open = pulls.filter(|(_, pull)| {
            let details = self.eyes.pull(&pull.url);
            is_labelable((pull, details.as_ref()))
        });
        let jobs = open.map(|(card, pull)| Job {
            card,
            pull: pull.url.clone(),
        });
        self.label(jobs.collect())
    }

    pub(super) fn label(&self, jobs: Vec<Job>) -> LabelReport {
        let mut report = LabelReport::default();
        let care = self.engine.care();
        let jobs = self.desk().labelling.begin(jobs);
        for job in jobs {
            let end = care.once("a label", || self.label_one(&job, &mut report));
            let end = end.unwrap_or_else(|| {
                report.failed += 1;
                End::Failed(self.engine.now())
            });
            self.desk().labelling.end(&job, end);
        }
        report
    }

    fn label_one(&self, job: &Job, report: &mut LabelReport) -> End {
        let view = self.engine.view();
        let card = view.card(job.card);
        let Some((card, board)) = card.and_then(|c| Some((c, view.board(c.board_id)?))) else {
            return End::Settled;
        };
        let labels = card.agent_pr_labels(board);
        if labels.is_empty() {
            return End::Settled;
        }
        let error =
            |text| Command::from(BoardCommand::Edit(board.id, BoardField::PrLabelError(text)));
        let (commands, end) = match self.out.add_labels(&job.pull, &labels) {
            Ok(answer) => {
                if answer.done().is_none() {
                    return End::Settled;
                }
                report.labelled += 1;
                let labelled = CardCommand::MarkPrLabelled(job.card, job.pull.clone());
                (vec![labelled.into(), error(None)], End::Settled)
            }
            Err(OutboundError::Failed(LabelError::Missing(names))) => {
                report.failed += 1;
                let of_card = names
                    .iter()
                    .filter(|name| !is_picked(name, &board.pr_labels));
                let of_card: Vec<_> = of_card.cloned().collect();
                let text = missing_message(&names, &job.pull, &of_card);
                report.missing.extend(names);
                (vec![error(Some(text))], End::Settled)
            }
            Err(why) => {
                report.failed += 1;
                if let OutboundError::Failed(LabelError::Gh(why)) = why {
                    report.unavailable = Some(why);
                }
                (vec![], End::Failed(self.engine.now()))
            }
        };
        // The card or its board can be gone by now, and then there is nothing to note.
        let _ = self.engine.apply_all(commands);
        end
    }

    /// What GitHub last said about a pull request.
    pub fn pull(&self, url: &str) -> Option<PrDetails> {
        self.eyes.pull(url)
    }
}
