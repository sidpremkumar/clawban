//! Watching pull requests for a board's captain or minion.

use std::collections::HashSet;

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::chat::text::one_line;
use clawban_domain::ids::ThreadId;
use clawban_domain::pr::PrState;
use clawban_domain::pr::ids::PrId;
use clawban_domain::pr::watch::{self, PrWatch, PrWatchSnapshot};
use clawban_engine::command::{BoardCommand, WatchEdit};
use clawban_engine::query::Seen;
use serde::{Deserialize, Serialize};

use super::lookup::given;
use super::refusal::Refusal;
use super::show::iso;
use super::{Answer, Ask, Tool, ToolError};
use crate::authz::Who;

pub(super) struct WatchPr;

#[derive(Deserialize)]
pub(super) struct WatchArgs {
    board: Option<String>,
    pr: Option<PullArg>,
    repo: Option<String>,
    why: Option<String>,
    stop: Option<bool>,
}

/// A link, `owner/repo#12`, or the number.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "pr must be a GitHub URL, owner/repo#123 or a number."
)]
enum PullArg {
    Number(u64),
    Text(String),
}

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Watching {
    All {
        board: String,
        watching: Vec<Watched>,
    },
    Now {
        url: String,
        number: u64,
        watching: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        state: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    Over {
        url: String,
        state: &'static str,
    },
    Stopped {
        url: String,
    },
}

#[derive(Serialize)]
pub(super) struct Watched {
    url: String,
    number: u64,
    since: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<String>,
}

fn watched(watch: &PrWatch) -> Watched {
    Watched {
        url: watch.url.clone(),
        number: watch.number,
        since: iso(watch.since),
        why: watch.why.clone(),
        state: watch.last_reported.as_ref().map(watch::summary),
    }
}

fn has(card: &Card, pull: &PrId) -> bool {
    let of_agent = card.agent.iter().flat_map(|a| &a.pull_requests);
    of_agent
        .into_iter()
        .any(|p| PrId::parse(&p.url).as_ref() == Some(pull))
}

impl Ask<'_> {
    /// The caller's own thread on `board`, by the part it plays there.
    pub(super) fn own_thread<'b>(&'b self, board: &'b Board) -> Option<&'b ThreadId> {
        let captain = board.captain.as_ref().map(|c| &c.thread.thread_id);
        match self.guard.caller.who {
            Who::MissionMate { mission, .. } => {
                let mission = self.view.mission(mission);
                let on_board = mission.filter(|(on, _)| on.id == board.id);
                let mate = on_board.and_then(|(_, m)| m.mate.as_ref());
                mate.map(|m| &m.thread.thread_id).or(captain)
            }
            Who::Captain { .. } => captain,
            Who::Minion { .. } => board.minion.as_ref().map(|m| &m.thread.thread_id),
            Who::User | Who::Card { .. } => None,
        }
    }

    /// The thread that hears about the pull request.
    fn watcher(&self, board: &Board) -> Result<ThreadId, Refusal> {
        if let Some(thread) = self.own_thread(board) {
            return Ok(thread.clone());
        }
        if let Some(thread) = self.thread {
            let missions = self.view.facts(board, Seen::at(self.engine.now()));
            return if board.with(&missions).is_coordinator(thread) {
                Ok(thread.clone())
            } else {
                Err(Refusal::NotACoordinator(board.name.clone()))
            };
        }
        let captain = board.captain.as_ref();
        captain
            .map(|c| c.thread.thread_id.clone())
            .ok_or_else(|| Refusal::NobodyToTell(board.name.clone()))
    }
}

impl Tool for WatchPr {
    type Args = WatchArgs;
    type Output = Watching;

    fn run(args: WatchArgs, ask: &Ask<'_>) -> Result<Answer<Watching>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let watcher = ask.watcher(board)?;
        let text = args.pr.map(|pr| match pr {
            PullArg::Number(number) => number.to_string(),
            PullArg::Text(text) => text,
        });
        let Some(text) = given(text.as_deref()) else {
            let own = board.watched_prs.iter().filter(|w| w.thread_id == watcher);
            let watching: Vec<_> = own.map(watched).collect();
            let said = if watching.is_empty() {
                format!("You aren't watching any PRs on \"{}\".", board.name)
            } else {
                let count = watching.len();
                format!("You're watching {count} PR(s) on \"{}\".", board.name)
            };
            let board = board.name.clone();
            return Ok(Answer::Fenced(said, Watching::All { board, watching }));
        };
        let cards = || ask.view.cards_on(board.id);
        let known = cards().flat_map(|c| c.agent.iter().flat_map(|a| &a.pull_requests));
        let known: Vec<_> = known.map(|p| p.url.clone()).collect();
        let pull = watch::resolve(text, args.repo.as_deref(), &known);
        let pull = pull.ok_or_else(|| Refusal::UnknownPull(text.to_owned()))?;
        let (url, number) = (pull.url(), pull.number);
        let is_it = |w: &&PrWatch| w.url == url && w.thread_id == watcher;
        let before = board.watched_prs.iter().find(is_it);
        if args.stop == Some(true) {
            let kept = board.watched_prs.iter().filter(|w| !is_it(w)).cloned();
            let said = if before.is_some() {
                let edit = WatchEdit::Keep(kept.collect());
                ask.engine.apply(BoardCommand::Watch(board.id, edit))?;
                format!("Stopped watching PR #{number}.")
            } else {
                format!("You weren't watching PR #{number}.")
            };
            return Ok(Answer::Fenced(said, Watching::Stopped { url }));
        }
        let card = cards().find(|c| has(c, &pull));
        if let Some(card) = card {
            ask.refuse_hands_off(card)?;
        }
        if before.is_none() && board.watched_prs.len() >= watch::LIMIT {
            return Err(Refusal::TooManyWatches(board.name.clone(), watch::LIMIT).into());
        }
        let why = args
            .why
            .map(|w| one_line(&w, 200))
            .filter(|w| !w.is_empty());
        // Looked at now, so the watcher hears only what changes from here on.
        let details = ask.engine.services().and_then(|desk| {
            let eyes = &desk.tools.eyes;
            eyes.refresh_pulls(std::slice::from_ref(&url), &HashSet::new(), true);
            eyes.pull(&url)
        });
        let snapshot = details.as_ref().map(PrWatchSnapshot::from);
        if let Some(last) = snapshot.filter(|s| s.state != PrState::Open) {
            if before.is_some() {
                let kept = board.watched_prs.iter().filter(|w| !is_it(w)).cloned();
                let edit = WatchEdit::Keep(kept.collect());
                ask.engine.apply(BoardCommand::Watch(board.id, edit))?;
            }
            let state = last.state.as_str();
            let said = format!("PR #{number} is already {state}: nothing to watch.");
            let data = Watching::Over { url, state };
            return Ok(Answer::Fenced(said, data));
        }
        let new = PrWatch {
            url: url.clone(),
            number,
            thread_id: watcher,
            since: before.map_or_else(|| ask.engine.now(), |w| w.since),
            why: why.or_else(|| before?.why.clone()),
            last_reported: snapshot.or_else(|| before?.last_reported),
            card_id: card.map(|c| c.id).or_else(|| before?.card_id),
        };
        ask.engine
            .apply(BoardCommand::Watch(board.id, WatchEdit::Add(new)))?;
        let already = if before.is_some() {
            " (already was)"
        } else {
            ""
        };
        let state = snapshot.as_ref().map(watch::summary);
        let stands = match (&snapshot, &state) {
            (Some(snapshot), Some(state)) => {
                let is_ready = snapshot.is_ready_to_merge();
                let ready = if is_ready { ": already ready to merge" } else { "" };
                format!("It's {state} now{ready}.")
            }
            _ => "Clawban hasn't read it from GitHub yet (gh may be missing or signed out); you'll hear what it finds."
                .to_owned(),
        };
        let said = format!(
            "Watching PR #{number}{already}. {stands} Clawban will message this thread when it changes in a way that \
             matters, until it merges or closes."
        );
        let data = Watching::Now {
            url,
            number,
            watching: true,
            state,
            title: details.map(|d| d.title),
        };
        Ok(Answer::Under("pull", said, data))
    }
}
