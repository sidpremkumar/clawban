//! What the list keeps, and what it does when something is pressed.

#[cfg(test)]
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Weak};

use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::CardId;
use clawban_domain::pr::list::{Counts, PrFilter, PrItem, visible};
use clawban_domain::pr::{PrDetails, PullRequestRef, link};
use clawban_domain::time::{Span, Timestamp};
use clawban_engine::query::View;
use clawban_integrations::github::Client;
use clawban_integrations::process::SystemRunner;
use clawban_kit::theme::Theme;
use rune::{TextEdit, Tx};

use super::fixtures::Demo;
use super::github::{Ask, FromGitHub, Pulls, Reading, RepoPulls};
use super::kept::{Kept, Made};
use super::labels::Labels;
use super::parts::Row;
use super::review::reviewable;
use crate::shell::command::Command;
use crate::shell::state::AppState;

/// How many rows are drawn, and how many more each press of "Show more" adds.
pub const STEP: usize = 40;
/// What was read is read again when the screen opens after this long.
const STALE: Span = Span::minutes(2);

pub const LIST: &str = "prs-list";
pub const FIELD: &str = "prs-filter";
/// Before the link of a pull request, in the key of its row.
pub const ROW: &str = "pr-row";

/// The card of a pull request that no agent of a board opened.
pub const NO_CARD: CardId = CardId::from_bytes([0; 16]);

/// The pull requests of one repo that the filter and the search keep, most urgent first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// "owner/repo", or a link that names none.
    pub repo: String,
    pub rows: Vec<Row>,
    pub is_cut: bool,
}

/// Everything the screen draws of the pull requests.
pub struct Listing {
    /// Every one known, in no order that matters.
    pub all: Made<Vec<PrItem>>,
    pub counts: Counts,
    pub sections: Vec<Section>,
    /// Those the Review button offers: the ones the search keeps.
    pub to_review: Vec<PrItem>,
}

/// What the pull requests known are put together from.
struct Sources {
    /// The boards and cards as they were. Kept alive by the engine only, for as long as they are the newest.
    view: Weak<View>,
    read: Option<Rc<Reading>>,
    known: Rc<HashMap<String, PrDetails>>,
    ignores_cards: bool,
}

impl PartialEq for Sources {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.view, &other.view)
            && self.ignores_cards == other.ignores_cards
            && self.read == other.read
            && self.known == other.known
    }
}

/// What the listing is made from.
struct Narrowed {
    /// Of all pull requests.
    revision: u64,
    filter: PrFilter,
    query: String,
    /// Not what is listed, but how it is drawn: a row is only built again for another listing.
    theme: Rc<Theme>,
}

impl PartialEq for Narrowed {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision
            && self.filter == other.filter
            && self.query == other.query
            && Rc::ptr_eq(&self.theme, &other.theme)
    }
}

/// What was made of the pull requests last.
#[derive(Default)]
pub(super) struct Lists {
    all: Kept<Sources, Vec<PrItem>>,
    listing: Kept<Narrowed, Listing>,
    /// Those the search in "Review which PR?" keeps, by the listing's revision and that search.
    picks: Kept<(u64, String), Vec<Row>>,
    /// How many rows were built.
    #[cfg(test)]
    pub built: Cell<usize>,
}

impl Lists {
    /// How often each was made: all, the listing and the picks.
    #[cfg(test)]
    pub fn counts(&self) -> [u64; 3] {
        [self.all.count(), self.listing.count(), self.picks.count()]
    }
}

pub struct Prs {
    pub filter: PrFilter,
    pub query: TextEdit,
    /// GitHub is being asked.
    pub is_reading: bool,
    pub read: Option<Rc<Reading>>,
    read_at: Option<Timestamp>,
    /// What the engine's own polling last heard, for what isn't read yet.
    known: Rc<HashMap<String, PrDetails>>,
    pub(super) lists: Lists,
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
    pub(super) labels: Labels,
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
            known: Rc::default(),
            lists: Lists::default(),
            limit: STEP,
            at: 0,
            picking: false,
            pick_query: TextEdit::default(),
            hovered: None,
            is_on_card: false,
            source: None,
            labels: Labels::default(),
            scene: None,
            ignores_cards: false,
        }
    }
}

impl Prs {
    pub(super) fn details(&self, url: &str) -> Option<&PrDetails> {
        let read = self.read.iter().flat_map(|read| read.details());
        let mut read = read.filter(|pr| pr.url == url);
        read.next().or_else(|| self.known.get(url))
    }

    /// Wherever something is known of a pull request.
    pub(super) fn details_mut(&mut self, url: &str) -> impl Iterator<Item = &mut PrDetails> {
        let read = self.read.iter_mut().map(Rc::make_mut);
        let read = read.flat_map(Reading::details_mut);
        read.chain(Rc::make_mut(&mut self.known).values_mut())
            .filter(move |pr| pr.url == url)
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
    fn all_pulls(&self, prs: &Prs) -> Vec<PrItem> {
        let linked = self.linked_pulls();
        let cards: HashMap<&str, CardId> = linked
            .iter()
            .map(|(card, pr)| (pr.url.as_str(), *card))
            .collect();
        let mut out = Vec::new();
        for repo in prs.repos() {
            out.extend(repo.pulls.iter().map(|details| PrItem {
                card: cards.get(details.url.as_str()).copied().unwrap_or(NO_CARD),
                pr: PullRequestRef {
                    number: details.number,
                    url: details.url.clone(),
                    state: Some(details.state),
                    repository: Some(repo.repo.to_string()),
                },
                details: Some(details.clone()),
            }));
        }
        let open: HashSet<String> = out.iter().map(|item| item.pr.url.clone()).collect();
        let rest = linked.iter().filter(|(_, pr)| !open.contains(&pr.url));
        out.extend(rest.map(|(card, pr)| PrItem {
            card: *card,
            details: prs.details(&pr.url).cloned(),
            pr: pr.clone(),
        }));
        out
    }

    /// What there is to draw. It is only made again when GitHub, the cards, the filter, the search or the theme changed.
    pub(super) fn listed_pulls(&self, prs: &Prs) -> Made<Listing> {
        let view = self.view();
        let sources = Sources {
            view: view.as_ref().map(Arc::downgrade).unwrap_or_default(),
            read: prs.read.clone(),
            known: Rc::clone(&prs.known),
            ignores_cards: prs.ignores_cards,
        };
        let all = prs.lists.all.get(sources, || self.all_pulls(prs));
        let query = prs.query.text.trim();
        let narrowed = Narrowed {
            revision: all.revision,
            filter: prs.filter,
            query: query.to_owned(),
            theme: self.theme(),
        };
        prs.lists.listing.get(narrowed, || Listing {
            counts: Counts::of(&all),
            sections: prs.sections(&all, query),
            to_review: reviewable(&visible(&all, PrFilter::All, query)),
            all: all.clone(),
        })
    }

    /// The links the rows stand for, top to bottom.
    pub(super) fn listed_urls(&self) -> Vec<String> {
        let Some(prs) = self.prs() else {
            return Vec::new();
        };
        let listing = self.listed_pulls(prs);
        let rows = listing.sections.iter().flat_map(|section| &section.rows);
        let urls = rows.take(prs.limit).map(|row| row.item.pr.url.clone());
        urls.collect()
    }
}

impl Prs {
    /// The pull requests to choose from in "Review which PR?".
    pub(super) fn picks(&self, listing: &Made<Listing>) -> Made<Vec<Row>> {
        let query = &self.pick_query.text;
        let from = (listing.revision, query.to_string());
        let find = || {
            Row::all(
                "prs-pick",
                visible(&listing.to_review, PrFilter::All, query),
            )
        };
        self.lists.picks.get(from, find)
    }

    /// What the list shows, by repo: the boards' own repos first, with or without pull requests.
    fn sections(&self, all: &[PrItem], query: &str) -> Vec<Section> {
        let mut sections: Vec<Section> = Vec::new();
        for repo in self.repos().iter().filter(|_| query.is_empty()) {
            sections.push(Section {
                repo: repo.repo.to_string(),
                rows: Vec::new(),
                is_cut: repo.is_cut,
            });
        }
        for item in visible(all, self.filter, query) {
            let repo = link::repository(&item.pr).unwrap_or_else(|| item.pr.url.clone());
            let row = Row::new(ROW, item);
            match sections.iter_mut().find(|section| section.repo == repo) {
                Some(section) => section.rows.push(row),
                None => sections.push(Section {
                    repo,
                    rows: vec![row],
                    is_cut: false,
                }),
            }
        }
        sections
    }
}

impl AppState {
    /// The client the engine's monitor reads GitHub with, so a pause found by either holds for both. Without an outside
    /// there is no monitor, and nobody to share with.
    pub fn github_client(&self) -> Arc<Client> {
        let outside = self.engine().and_then(|e| e.ports().outside.clone());
        outside.map_or_else(
            || {
                let runner = Arc::new(SystemRunner::new());
                Arc::new(Client::new(runner, self.place.clock.clone()))
            },
            |outside| outside.github(),
        )
    }

    fn pulls_source(&mut self) -> Arc<dyn Pulls> {
        if let Some(source) = &self.prs_mut().source {
            return source.clone();
        }
        let source: Arc<dyn Pulls> = if self.place.is_demo() {
            Arc::new(Demo)
        } else {
            let runner = Arc::new(SystemRunner::new());
            let client = self.github_client();
            Arc::new(FromGitHub { client, runner })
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
        self.prs_mut().known = Rc::new(known.collect());
    }

    /// Asks GitHub for the list. Unless the user asked, not while there is no use.
    pub(super) fn read_pulls(&mut self, is_asked: bool, tx: &mut Tx) {
        if self.prs_mut().is_reading {
            return;
        }
        let source = self.pulls_source();
        if let Some(why) = source.paused().filter(|_| !is_asked) {
            let prs = self.prs_mut();
            Rc::make_mut(prs.read.get_or_insert_default()).trouble = Some(why);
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
            let before = prs.read.take().map(Rc::unwrap_or_clone);
            prs.read = Some(Rc::new(read.over(before)));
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
    pub(super) fn point_at_pull(&mut self, url: &str, is_on: bool, tx: &mut Tx) {
        if is_on {
            // Its menu then has them.
            self.read_pull_labels(url, tx);
        }
        let prs = self.prs_mut();
        if is_on {
            prs.hovered = Some(url.to_owned());
        } else if prs.hovered.as_deref() == Some(url) && !prs.is_on_card {
            prs.hovered = None;
        }
    }
}
