//! Finding the panes that run in Rex already, so that one can be put on a card.

use std::sync::{Mutex, PoisonError};
use std::thread;

use clawban_domain::agent_runtime::{RexAgentRef, RexCli};
use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::ids::{RexBlockId, RexSessionId, RexWindowId};

use super::cli_name;
use super::client::{Inspection, Program, RexClient, RexError};

/// How many questions Rex is asked at the same time.
const AT_ONCE: usize = 5;
/// Names that say nothing about what is in a pane.
const PLAIN_LABELS: [&str; 4] = ["shell", "terminal", "zsh", "bash"];

/// A pane that could be put on a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pane {
    pub session: RexSessionId,
    pub session_label: String,
    pub window: RexWindowId,
    pub window_label: String,
    pub block: RexBlockId,
    pub block_label: Option<String>,
    /// The program that runs in it, else what made it.
    pub creator: Option<String>,
    pub cli: RexCli,
    pub cwd: Option<String>,
}

impl Pane {
    /// Its own label, else its window's or its folder's name, whichever first says something.
    pub fn title(&self) -> &str {
        let says_something =
            |label: &&str| !label.is_empty() && !PLAIN_LABELS.contains(&&*label.to_lowercase());
        let block = self.block_label.as_deref().map(str::trim);
        let window = Some(self.window_label.trim()).filter(|label| {
            let lower = label.to_lowercase();
            !lower.starts_with("window:") && !lower.starts_with("window ")
        });
        let folder = || {
            let folder = self.cwd.as_deref()?.trim_end_matches('/');
            folder.rsplit('/').next().filter(|name| !name.is_empty())
        };
        block
            .filter(says_something)
            .or(window.filter(says_something))
            .or_else(folder)
            .unwrap_or(&self.session_label)
    }

    /// Whether `query` is in anything the user can see of it.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        [
            self.title(),
            &self.session_label,
            &self.window_label,
            self.block.as_str(),
            cli_name(self.cli),
            self.cwd.as_deref().unwrap_or_default(),
        ]
        .iter()
        .any(|text| text.to_lowercase().contains(&query))
    }
}

/// The CLI that `hints` name, or Claude Code when they name none.
pub fn guess_cli(hints: &[Option<&str>]) -> RexCli {
    let hints: Vec<String> = hints.iter().flatten().map(|h| h.to_lowercase()).collect();
    let says = |name: &str| hints.iter().any(|hint| hint.contains(name));
    if says("codex") {
        RexCli::Codex
    } else if says("agy") || says("antigravity") {
        RexCli::Agy
    } else {
        RexCli::Claude
    }
}

/// The board a pane is on already, as a card's agent or as a coordinator.
pub fn board_with<'a>(
    session: &RexSessionId,
    block: &RexBlockId,
    boards: impl IntoIterator<Item = &'a Board>,
    cards: impl IntoIterator<Item = &'a Card>,
) -> Option<&'a Board> {
    let is_it = |rex: Option<&RexAgentRef>| {
        rex.is_some_and(|rex| rex.session_id == *session && rex.block_id == *block)
    };
    let card = cards.into_iter().find(|card| {
        let agent = card.agent.as_ref();
        is_it(agent.and_then(|agent| agent.rex.as_ref()))
    });
    boards.into_iter().find(|board| match card {
        Some(card) => board.id == card.board_id,
        None => [
            board
                .captain
                .as_ref()
                .and_then(|captain| captain.thread.rex.as_ref()),
            board
                .minion
                .as_ref()
                .and_then(|minion| minion.thread.rex.as_ref()),
        ]
        .into_iter()
        .any(is_it),
    })
}

/// Every pane in Rex. Never starts Rex; a session that ends while it's looked at is left out.
pub fn panes(client: &RexClient) -> Result<Vec<Pane>, RexError> {
    let sessions = client.sessions()?;
    let inspections = at_once(&sessions, |session| {
        client.inspect_readable(&session.id).ok()
    });
    let blocks: Vec<_> = inspections
        .iter()
        .flatten()
        .flat_map(|inspection: &Inspection| {
            let windows = inspection.windows.iter();
            windows.flat_map(move |window| {
                let blocks = window.blocks.iter();
                blocks.map(move |block| (&inspection.session, window, block))
            })
        })
        .collect();
    let mut panes = at_once(&blocks, |(session, window, block)| {
        let program = client.program(&session.id, &block.id).ok();
        let program = program.unwrap_or_default();
        let Program {
            name, argv0, path, ..
        } = &program;
        let cli = guess_cli(&[
            name.as_deref(),
            argv0.as_deref(),
            path.as_deref(),
            block.creator.as_deref(),
            block.label.as_deref(),
            Some(&window.label),
        ]);
        Pane {
            session: session.id.clone(),
            session_label: session.label.clone(),
            window: window.id.clone(),
            window_label: window.label.clone(),
            block: block.id.clone(),
            block_label: block.label.clone(),
            creator: name.clone().or_else(|| block.creator.clone()),
            cli,
            cwd: program.cwd,
        }
    });
    let key = |pane: &Pane| {
        let labels = (pane.session_label.clone(), pane.window_label.clone());
        (labels, pane.block.clone())
    };
    panes.sort_by_cached_key(key);
    Ok(panes)
}

/// `of` each item, a few at a time.
fn at_once<T: Sync, R: Send>(items: &[T], of: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let results = Mutex::new(Vec::with_capacity(items.len()));
    let next = Mutex::new(items.iter());
    thread::scope(|scope| {
        for _ in 0..AT_ONCE.min(items.len()) {
            scope.spawn(|| {
                loop {
                    let item = next.lock().unwrap_or_else(PoisonError::into_inner).next();
                    let Some(item) = item else {
                        return;
                    };
                    let result = of(item);
                    let mut results = results.lock().unwrap_or_else(PoisonError::into_inner);
                    results.push(result);
                }
            });
        }
    });
    results.into_inner().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
