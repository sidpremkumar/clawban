mod agents;
mod badge;
mod digests;
mod mail;
mod origins;
mod pulls;
mod rules;
mod said;
mod tidy;
mod watches;

use std::ops::Deref;

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::pr::events::Outcome;
use clawban_domain::pr::watch::PrWatch;
use clawban_domain::pr::{PrChecks, PrDetails, PrReview, PrState};
use clawban_domain::time::Span;

use crate::command::{CardCommand, InboxCommand};
use crate::monitor::fakes::{Watch, with_pulls};
use crate::notify::inbox::Triage;
use crate::notify::nudges::Nudges;
use crate::outbox::{Dispatcher, Outbox, file};
use crate::testing::{T0, agent, pr};

/// A board with captain "captain" and usually minion "minion", and a card whose agent works in "t-1".
struct Crew {
    watch: Watch,
    post: Dispatcher,
    board: BoardId,
    card: CardId,
}

impl Deref for Crew {
    type Target = Watch;
    fn deref(&self) -> &Watch {
        &self.watch
    }
}

impl Crew {
    fn with(agent: CardAgent, has_minion: bool) -> Self {
        let watch = Watch::new();
        let board = watch.t3_board();
        watch.set_captain(board, "captain");
        if has_minion {
            watch.set_minion(board, "minion");
        }
        let card = watch.add(board, ColumnRole::InProgress, "Fix the export");
        watch.set_agent(card, agent);
        Self {
            post: Dispatcher::new(watch.tools.clone(), file::path(&watch.root())),
            watch,
            board,
            card,
        }
    }

    fn new(status: AgentStatus) -> Self {
        Self::with(agent("t-1", status), true)
    }

    /// Without a minion, so the captain hears of the cards.
    fn solo(status: AgentStatus) -> Self {
        Self::with(agent("t-1", status), false)
    }

    /// The agent is done and opened pull request 42.
    fn with_pull(has_minion: bool) -> Self {
        let pulls = [pr(42, PrState::Open)];
        Self::with(
            with_pulls("t-1", AgentStatus::Completed, &pulls),
            has_minion,
        )
    }

    fn hands_off(&self, on: bool) {
        self.run(CardCommand::SetHandsOff(self.card, on));
    }

    fn look(&self) {
        self.monitor.refresh(self.card);
    }

    /// The agent is seen to be so.
    fn turns(&self, status: AgentStatus) {
        self.eyes.status("t-1", status);
        self.look();
    }

    /// GitHub said this about a pull request.
    fn github(&self, pull: PrDetails) {
        let url = pull.url.clone();
        self.eyes.news(pull);
        self.monitor.read_pulls(&[url], true);
    }

    /// Everything the coordinators are told now.
    fn told(&self) -> Vec<(String, String)> {
        self.post.flush();
        self.hands.take_sent()
    }

    /// The one message there is now, and whom it is for.
    #[track_caller]
    fn one(&self) -> (String, String) {
        let [message] = self.told().try_into().unwrap();
        message
    }

    /// The notifications since the last look: title and body.
    fn notices(&self) -> Vec<(String, String)> {
        let posted = self.fakes.notifier.posted();
        let ids: Vec<_> = posted.iter().map(|n| n.id.clone()).collect();
        self.engine.ports().notifier.clear(&ids);
        posted.into_iter().map(|n| (n.title, n.body)).collect()
    }

    fn titles(&self) -> Vec<String> {
        self.notices().into_iter().map(|(title, _)| title).collect()
    }

    fn file_item(&self, item: InboxItem) {
        let (board, item) = (self.board, Box::new(item));
        self.run(InboxCommand::Add { board, item });
    }

    #[track_caller]
    fn item(&self, id: &str) -> InboxItem {
        let board = self.watch.board(self.board);
        let item = board.inbox.iter().find(|item| item.id == id.into());
        item.cloned().unwrap()
    }

    fn watches_pull(&self, watch: PrWatch) {
        let board = self.board;
        self.put(|work| {
            work.boards.get_mut(board).unwrap().watched_prs.push(watch);
        });
    }

    fn watched(&self) -> Vec<PrWatch> {
        self.watch.board(self.board).watched_prs
    }

    /// T3 answers this to the next `times` sends.
    fn fail(&self, times: usize) {
        for _ in 0..times {
            self.hands.fail(RuntimeError::Failed("T3 is down".into()));
        }
    }

    fn outbox(&self) -> Outbox {
        self.tools.mail.lock().outbox.clone()
    }

    /// The events about pull requests, and what became of them.
    fn log(&self) -> Vec<(String, Outcome)> {
        let mail = self.tools.mail.lock();
        let events = mail.log.events();
        events.map(|e| (e.what.clone(), e.outcome)).collect()
    }

    fn triage(&self) -> Triage {
        Triage::new(self.tools.clone())
    }

    fn nudges(&self) -> Nudges {
        Nudges::new(self.tools.clone())
    }
}

fn item(id: &str, kind: InboxKind, summary: &str) -> InboxItem {
    InboxItem::new(id.into(), kind, summary, "The whole story", T0)
}

fn details(checks: PrChecks, review: PrReview) -> PrDetails {
    PrDetails {
        checks,
        review,
        ..PrDetails::open(42, pr(42, PrState::Open).url, "Fix export")
    }
}

fn waits_for_review(checks: PrChecks) -> PrDetails {
    details(checks, PrReview::ReviewRequired)
}

fn merged() -> PrDetails {
    PrDetails {
        state: PrState::Merged,
        ..waits_for_review(PrChecks::Passing)
    }
}

const fn mins(count: i64) -> Span {
    Span::minutes(count)
}
