//! What the list keeps, and what it does when something is pressed.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::CardId;
use clawban_domain::pr::labels::Label;
use clawban_domain::pr::list::{PrFilter, PrItem, visible};
use clawban_domain::pr::{PrDetails, PullRequestRef, link};
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::github::Client;
use clawban_integrations::process::SystemRunner;
use rune::{TextEdit, Tx};

use super::fixtures::Demo;
use super::github::{Ask, FromGitHub, Pulls, Reading, RepoPulls};
use super::review::reviewable;
use crate::shell::command::Command;
use crate::shell::state::AppState;

/// How many rows are drawn, and how many more each press of "Show more" adds.
pub const STEP: usize = 40;
/// What was read is read again when the screen opens after this long.
const STALE: Span = Span::minutes(2);

pub const LIST: &str = "prs-list";
pub const FIELD: &str = "prs-filter";

/// A pull request on the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its card is [`NO_CARD`] when no agent of a board opened it.
    pub item: PrItem,
    pub labels: Vec<Label>,
}

pub const NO_CARD: CardId = CardId::from_bytes([0; 16]);

/// The pull requests of one repo that the filter and the search keep, most urgent first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// "owner/repo", or a link that names none.
    pub repo: String,
    pub items: Vec<Listed>,
    pub is_cut: bool,
}

pub struct Prs {
    pub filter: PrFilter,
    pub query: TextEdit,
    /// GitHub is being asked.
    pub is_reading: bool,
    pub read: Option<Reading>,
    read_at: Option<Timestamp>,
    /// What the engine's own polling last heard, for what isn't read yet.
    known: HashMap<String, PrDetails>,
    pub limit: usize,
    /// The row the arrow keys are on, from the top.
    pub at: usize,
    /// "Review which PR?" is open.
    pub picking: bool,
    pub pick_query: TextEdit,
    /// The pull request the pointer rests on, or whose card it is on.
    pub hovered: Option<String>,
    pub is_on_card: bool,
    pub source: Option<Arc<dyn Pulls>>,
    /// A scene's own: made once the screen is up, after what it does as it opens.
    pub scene: Option<fn(&mut Prs)>,
    /// A scene's own: as if no card had a pull request.
    pub ignores_cards: bool,
}

impl Default for Prs {
    fn default() -> Self {
        Self {
            filter: PrFilter::Open,
            query: TextEdit::default(),
            is_reading: false,
            read: None,
            read_at: None,
            known: HashMap::new(),
            limit: STEP,
            at: 0,
            picking: false,
            pick_query: TextEdit::default(),
            hovered: None,
            is_on_card: false,
            source: None,
            scene: None,
            ignores_cards: false,
        }
    }
}

impl Prs {
    fn details(&self, url: &str) -> Option<&PrDetails> {
        let read = self.read.iter().flat_map(Reading::details);
        let mut read = read.filter(|pr| pr.url == url);
        read.next().or_else(|| self.known.get(url))
    }

    fn repos(&self) -> &[RepoPulls] {
        self.read.as_ref().map_or(&[], |read| &read.repos)
    }

    /// Nothing is known of any pull request, and it is being asked for.
    pub fn is_first_read(&self) -> bool {
        self.is_reading && self.read.is_none() && self.known.is_empty()
    }
}

impl AppState {
    pub(super) fn prs(&self) -> Option<&Prs> {
        self.screens.get::<Prs>()
    }

    pub(super) fn prs_mut(&mut self) -> &mut Prs {
        let Some(prs) = self.screens.get_mut() else {
            unreachable!("the screen's `init` put it there");
        };
        prs
    }

    /// The cards' pull requests, each once.
    fn linked_pulls(&self) -> Vec<(CardId, PullRequestRef)> {
        let ignores_cards = self.prs().is_some_and(|prs| prs.ignores_cards);
        let Some(view) = self.view().filter(|_| !ignores_cards) else {
            return Vec::new();
        };
        let mut out: Vec<(CardId, PullRequestRef)> = Vec::new();
        let mut seen = HashSet::new();
        for (card, agent) in view
            .boards()
            .into_iter()
            .flat_map(|board| view.cards_on(board.id))
            .filter_map(|card| Some((card, card.agent.as_ref()?)))
        {
            for pr in &agent.pull_requests {
                if seen.insert(pr.url.clone()) {
                    out.push((card.id, pr.clone()));
                }
            }
        }
        out
    }

    /// Every pull request known, in no order that matters.
    pub(super) fn all_pulls(&self) -> Vec<Listed> {
        let Some(prs) = self.prs() else {
            return Vec::new();
        };
        let linked = self.linked_pulls();
        let cards: HashMap<&str, CardId> = linked
            .iter()
            .map(|(card, pr)| (pr.url.as_str(), *card))
            .collect();
        let mut out = Vec::new();
        for repo in prs.repos() {
            out.extend(repo.pulls.iter().map(|details| {
                Listed {
                    item: PrItem {
                        card: cards.get(details.url.as_str()).copied().unwrap_or(NO_CARD),
                        pr: PullRequestRef {
                            number: details.number,
                            url: details.url.clone(),
                            state: Some(details.state),
                            repository: Some(repo.repo.to_string()),
                        },
                        details: Some(details.clone()),
                    },
                    labels: repo
                        .labels
                        .get(&details.number)
                        .cloned()
                        .unwrap_or_default(),
                }
            }));
        }
        let open: HashSet<String> = out.iter().map(|pr| pr.item.pr.url.clone()).collect();
        let rest = linked.iter().filter(|(_, pr)| !open.contains(&pr.url));
        out.extend(rest.map(|(card, pr)| Listed {
            item: PrItem {
                card: *card,
                details: prs.details(&pr.url).cloned(),
                pr: pr.clone(),
            },
            labels: Vec::new(),
        }));
        out
    }

    /// What the list shows, by repo: the boards' own repos first, with or without pull requests.
    pub(super) fn pull_sections(&self, all: &[Listed]) -> Vec<Section> {
        let Some(prs) = self.prs() else {
            return Vec::new();
        };
        let query = prs.query.text.trim();
        let mut sections: Vec<Section> = Vec::new();
        for repo in prs.repos().iter().filter(|_| query.is_empty()) {
            sections.push(Section {
                repo: repo.repo.to_string(),
                items: Vec::new(),
                is_cut: repo.is_cut,
            });
        }
        let labels: HashMap<&str, &Vec<Label>> = all
            .iter()
            .map(|pr| (pr.item.pr.url.as_str(), &pr.labels))
            .collect();
        let items: Vec<PrItem> = all.iter().map(|pr| pr.item.clone()).collect();
        for item in visible(&items, prs.filter, query) {
            let repo = link::repository(&item.pr).unwrap_or_else(|| item.pr.url.clone());
            let labels = labels.get(item.pr.url.as_str());
            let labels = labels.map(|labels| (*labels).clone()).unwrap_or_default();
            let listed = Listed { item, labels };
            match sections.iter_mut().find(|section| section.repo == repo) {
                Some(section) => section.items.push(listed),
                None => sections.push(Section {
                    repo,
                    items: vec![listed],
                    is_cut: false,
                }),
            }
        }
        sections
    }

    /// The links the rows stand for, top to bottom.
    pub(super) fn listed_urls(&self) -> Vec<String> {
        let limit = self.prs().map_or(0, |prs| prs.limit);
        let sections = self.pull_sections(&self.all_pulls());
        let items = sections.into_iter().flat_map(|section| section.items);
        items.take(limit).map(|pr| pr.item.pr.url).collect()
    }

    /// The pull requests the Review button offers: those the search keeps.
    pub(super) fn pulls_to_review(&self, all: &[Listed]) -> Vec<PrItem> {
        let query = self.prs().map_or("", |prs| prs.query.text.trim());
        let items: Vec<PrItem> = all.iter().map(|pr| pr.item.clone()).collect();
        reviewable(&visible(&items, PrFilter::All, query))
    }

    fn pulls_source(&mut self) -> Arc<dyn Pulls> {
        if let Some(source) = &self.prs_mut().source {
            return source.clone();
        }
        let source: Arc<dyn Pulls> = if self.place.is_demo() {
            Arc::new(Demo)
        } else {
            let runner = Arc::new(SystemRunner::new());
            Arc::new(FromGitHub {
                client: Arc::new(Client::new(runner.clone(), self.place.clock.clone())),
                runner,
            })
        };
        self.prs_mut().source = Some(source.clone());
        source
    }

    /// The screen came up.
    pub(super) fn open_pulls(&mut self, tx: &mut Tx) {
        self.know_pulls();
        let now = self.now();
        let prs = self.prs_mut();
        prs.at = 0;
        prs.hovered = None;
        prs.picking = false;
        let is_fresh = prs.read_at.is_some_and(|at| now.since(at) < STALE);
        if !is_fresh {
            self.read_pulls(false, tx);
        }
        let prs = self.prs_mut();
        if let Some(change) = prs.scene.take() {
            change(prs);
        }
    }

    /// Takes over what the engine's polling heard.
    pub(super) fn know_pulls(&mut self) {
        let services = self
            .engine()
            .and_then(clawban_engine::engine::Engine::services);
        let Some(desk) = services else { return };
        let known = self.linked_pulls().into_iter();
        let known = known.filter_map(|(_, pr)| Some((pr.url.clone(), desk.monitor.pull(&pr.url)?)));
        self.prs_mut().known = known.collect();
    }

    /// Asks GitHub for the list. Unless the user asked, not while there is no use.
    pub(super) fn read_pulls(&mut self, is_asked: bool, tx: &mut Tx) {
        if self.prs_mut().is_reading {
            return;
        }
        let source = self.pulls_source();
        if let Some(why) = source.paused().filter(|_| !is_asked) {
            let prs = self.prs_mut();
            prs.read.get_or_insert_default().trouble = Some(why);
            return;
        }
        let view = self.view();
        let boards = view.as_ref().map(|view| view.boards()).unwrap_or_default();
        let mut folders: Vec<String> = Vec::new();
        for board in boards.iter().filter(|board| !board.is_completed()) {
            let t3 = board.t3.as_ref().map(|t3| &t3.workspace_root);
            let rex = board.rex.as_ref().map(|rex| &rex.repo_path);
            let new = [t3, rex].into_iter().flatten();
            for folder in new {
                if !folder.is_empty() && !folders.contains(folder) {
                    folders.push(folder.clone());
                }
            }
        }
        let linked = self.linked_pulls().into_iter();
        let ask = Ask {
            folders,
            linked: linked.map(|(_, pr)| pr.url).collect(),
        };
        self.prs_mut().is_reading = true;
        let done = |app: &mut Self, read: Reading, _: &mut Tx| {
            let now = app.now();
            let prs = app.prs_mut();
            prs.is_reading = false;
            // What failed is asked again the next time the screen opens.
            prs.read_at = read.trouble.is_none().then_some(now);
            prs.read = Some(read.over(prs.read.take()));
        };
        self.in_background(move || source.read(&ask), done, tx);
    }

    pub(super) fn filter_pulls(&mut self, filter: PrFilter) {
        let prs = self.prs_mut();
        prs.filter = filter;
        prs.limit = STEP;
        prs.at = 0;
    }

    /// Takes the filter and the search off.
    pub(super) fn clear_pull_filter(&mut self, tx: &mut Tx) {
        self.filter_pulls(PrFilter::All);
        self.prs_mut().query = TextEdit::default();
        tx.focus(FIELD, false);
    }

    /// Shows the card on its board, with its panel open.
    pub(super) fn show_pull_card(&mut self, card: CardId, tx: &mut Tx) {
        let view = self.view();
        let board = view
            .as_ref()
            .and_then(|view| Some(view.card(card)?.board_id));
        if let Some(board) = board {
            self.run(Command::OpenLink(DeepLink::Board(board)), tx);
            self.run(Command::OpenCard(card), tx);
        }
    }

    /// Opens these where the settings say, and closes the picker.
    pub(super) fn review_pulls(&mut self, urls: &[String], tx: &mut Tx) {
        for url in urls {
            self.open_pull_request_by_settings(url, tx);
        }
        self.close_pull_picker();
    }

    pub(super) fn close_pull_picker(&mut self) {
        let prs = self.prs_mut();
        prs.picking = false;
        prs.pick_query = TextEdit::default();
    }

    /// The pointer came to rest on a row, or left it.
    pub(super) fn point_at_pull(&mut self, url: &str, is_on: bool) {
        let prs = self.prs_mut();
        if is_on {
            prs.hovered = Some(url.to_owned());
        } else if prs.hovered.as_deref() == Some(url) && !prs.is_on_card {
            prs.hovered = None;
        }
    }
}
