//! What the names in a chat lead to: the issues and pull requests of the board's cards, and Clawban's own links.

use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Card;
use clawban_domain::ids::BoardId;
use clawban_engine::query::View;
use clawban_kit::markdown::{LinkIndex, LinkedCard, LinkedPullRequest};
use rune::Tx;

use crate::shell::command::Command;
use crate::shell::state::AppState;

fn linked(card: &Card) -> LinkedCard {
    let issue = card.linear_issue();
    let pulls = card.agent.iter().flat_map(|agent| &agent.pull_requests);
    LinkedCard {
        link: DeepLink::Card(card.id).to_string(),
        issue: issue.map(|issue| (issue.identifier.clone(), issue.url.clone())),
        pull_requests: pulls
            .filter_map(|pr| {
                Some(LinkedPullRequest {
                    number: u32::try_from(pr.number).ok()?,
                    url: pr.url.clone(),
                    repository: pr.repository.clone(),
                })
            })
            .collect(),
    }
}

/// What a chat on `board` can link to.
pub fn index(view: &View, board: BoardId) -> LinkIndex {
    let cards: Vec<_> = view.cards_on(board).map(linked).collect();
    LinkIndex::new(&cards, view.linear_workspaces(&[])).on_board(board.to_string())
}

impl AppState {
    /// Opens a link in a message: Clawban's own here, a pull request where the user has them open, the rest in the app
    /// that takes it.
    pub fn open_chat_link(&mut self, url: &str, tx: &mut Tx) {
        if let Some(link) = DeepLink::parse(url) {
            self.run(Command::OpenLink(link), tx);
        } else if !url.starts_with("clawban:") {
            // Anything that isn't a pull request is opened as it is.
            self.open_pull_request_by_settings(url, tx);
        }
    }
}
