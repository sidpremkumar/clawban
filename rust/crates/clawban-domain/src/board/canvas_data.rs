//! The live board a canvas's page reads as `clawban.board`: columns, cards, agents and pull requests. The page gets it
//! again whenever the board changes, so a status page stays current without being published again.

use serde::Serialize;

use super::Board;
use super::column::ColumnRole;
use super::link::DeepLink;
use crate::card::agent::{AgentStatus, CardAgent};
use crate::card::{Card, Priority};
use crate::pr::{PrChecks, PrDetails, PrReview, PrState, PullRequestRef};
use crate::time::Timestamp;

/// What the page reads. The names of its fields are what published pages go by.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasBoardData {
    id: String,
    name: String,
    link: String,
    columns: Vec<ColumnData>,
    counts: Counts,
    /// Milliseconds since 1970.
    updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct ColumnData {
    name: String,
    role: ColumnRole,
    count: usize,
    cards: Vec<CardData>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Counts {
    cards: usize,
    agents_working: usize,
    waiting_on_user: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct CardData {
    id: String,
    title: String,
    link: String,
    priority: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    identifier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    due: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    labels: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hands_off: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<AgentData>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentData {
    status: &'static str,
    /// The state in words.
    state: String,
    needs_input: bool,
    working: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<String>,
    prs: Vec<PullData>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct PullData {
    number: u64,
    url: String,
    state: &'static str,
    #[serde(flatten)]
    details: Option<PullDetails>,
}

/// What only GitHub knows.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct PullDetails {
    title: String,
    checks: PrChecks,
    review: PrReview,
    draft: bool,
}

impl PullData {
    fn new(pull: &PullRequestRef, known: &[PrDetails]) -> Self {
        let details = known.iter().find(|d| d.url == pull.url);
        let state = details.map(|d| d.state).or(pull.state);
        Self {
            number: pull.number,
            url: pull.url.clone(),
            state: state.map_or("unknown", PrState::as_str),
            details: details.map(|d| PullDetails {
                title: d.title.clone(),
                checks: d.checks,
                review: d.review,
                draft: d.is_draft,
            }),
        }
    }
}

impl AgentData {
    fn new(agent: &CardAgent, pulls: &[PrDetails]) -> Self {
        let prs = agent.pull_requests.iter();
        Self {
            status: AgentStatus::as_str(agent.status),
            // Whose turn it is depends on the column too, which the page has.
            state: agent.display_state(false),
            needs_input: agent.awaits_user(),
            working: agent.is_working(),
            branch: agent.branch.clone(),
            failure: agent.failure.clone(),
            prs: prs.map(|pull| PullData::new(pull, pulls)).collect(),
        }
    }
}

impl CanvasBoardData {
    /// `cards` are the board's, and `pulls` what GitHub last said about their pull requests. `day_of` gives the user's day
    /// at a moment as `yyyy-MM-dd`.
    pub fn new(
        board: &Board,
        cards: &[Card],
        pulls: &[PrDetails],
        day_of: impl Fn(Timestamp) -> String,
        now: Timestamp,
    ) -> Self {
        let card_data = |card: &Card| {
            let issue = card.linear_issue();
            let agent = card.agent.as_ref().filter(|_| !card.hands_off);
            CardData {
                id: card.id.to_string(),
                title: card.title.clone(),
                link: DeepLink::Card(card.id).to_string(),
                priority: match card.priority {
                    Priority::None => "none".to_owned(),
                    priority => priority.label().to_lowercase(),
                },
                identifier: issue.map(|issue| issue.identifier.clone()),
                url: issue.map(|issue| issue.url.clone()),
                due: card.due_date.map(&day_of),
                labels: card.labels.clone(),
                hands_off: card.hands_off,
                agent: agent.map(|agent| AgentData::new(agent, pulls)),
            }
        };
        let there = || cards.iter().filter(|card| !card.pending_archive);
        let shown = board.columns.iter().filter(|column| !column.hidden);
        let columns = shown.map(|column| {
            let on_it = there().filter(|card| card.column_id == column.id);
            let cards: Vec<_> = on_it.map(card_data).collect();
            ColumnData {
                name: column.name.clone(),
                role: column.role,
                count: cards.len(),
                cards,
            }
        });
        let agents = |is: fn(&CardAgent) -> bool| {
            let agents = there().filter_map(|card| card.agent.as_ref());
            agents.filter(|agent| is(agent)).count()
        };
        Self {
            id: board.id.to_string(),
            name: board.name.clone(),
            link: DeepLink::Board(board.id).to_string(),
            columns: columns.collect(),
            counts: Counts {
                cards: there().count(),
                agents_working: agents(CardAgent::is_working),
                waiting_on_user: agents(CardAgent::awaits_user),
            },
            updated_at: now.unix_millis(),
        }
    }

    /// The text to hand to the page, which is JavaScript too.
    pub fn json(&self) -> String {
        // Nothing in it can fail to be written: its keys are texts and its numbers are whole.
        serde_json::to_string(self).unwrap_or_else(|_| "null".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::board::column::Column;
    use crate::ids::{BoardId, CardId, ColumnId};

    const NOW: Timestamp = Timestamp::from_unix(1_000);

    fn board() -> Board {
        let column = |n, name: &str, role| Column::new(ColumnId::from_bytes([n; 16]), name, role);
        let mut hidden = column(2, "Someday", ColumnRole::Backlog);
        hidden.hidden = true;
        let columns = vec![column(1, "To Do", ColumnRole::Todo), hidden];
        Board::new(BoardId::from_bytes([9; 16]), "Trailhead", columns, NOW)
    }

    fn card(n: u8, title: &str, board: &Board) -> Card {
        let column = board.columns[0].id;
        Card::new(CardId::from_bytes([n; 16]), board.id, column, title, NOW)
    }

    fn read(board: &Board, cards: &[Card], pulls: &[PrDetails]) -> Value {
        let data = CanvasBoardData::new(board, cards, pulls, |_| "2026-12-24".to_owned(), NOW);
        serde_json::from_str(&data.json()).unwrap()
    }

    #[test]
    fn a_page_gets_the_columns_and_what_their_agents_do() {
        let board = board();
        let url = "https://github.com/example/trails/pull/7";
        let mut fix = card(1, "Fix \"export\"", &board);
        fix.due_date = Some(NOW);
        let mut agent = CardAgent::new("t-1", AgentStatus::Running, NOW);
        agent.pull_requests = vec![PullRequestRef {
            number: 7,
            url: url.to_owned(),
            state: None,
            repository: None,
        }];
        fix.agent = Some(agent);
        let mut gone = card(2, "Deleted", &board);
        gone.pending_archive = true;

        let cards = [fix, gone];
        let data = read(&board, &cards, &[]);
        assert_eq!(data["columns"].as_array().unwrap().len(), 1);
        assert_eq!(data["columns"][0]["role"], "todo");
        assert_eq!(data["columns"][0]["count"], 1);
        assert_eq!(
            data["counts"],
            json!({"cards": 1, "agentsWorking": 1, "waitingOnUser": 0})
        );
        assert_eq!(data["updatedAt"], 1_000_000);
        let shown = &data["columns"][0]["cards"][0];
        assert_eq!(shown["title"], "Fix \"export\"");
        assert_eq!(
            (&shown["priority"], &shown["due"]),
            (&json!("none"), &json!("2026-12-24"))
        );
        assert!(shown.get("handsOff").is_none() && shown.get("labels").is_none());
        let agent = &shown["agent"];
        assert_eq!(
            (&agent["status"], &agent["working"], &agent["needsInput"]),
            (&json!("running"), &json!(true), &json!(false))
        );
        assert_eq!(
            agent["prs"],
            json!([{"number": 7, "url": url, "state": "unknown"}])
        );

        let known = PrDetails::open(7, url, "Export trails");
        let data = read(&board, &cards, &[known]);
        assert_eq!(
            data["columns"][0]["cards"][0]["agent"]["prs"][0],
            json!({"number": 7, "url": url, "state": "open", "title": "Export trails", "checks": "none",
                   "review": "none", "draft": false})
        );
    }

    #[test]
    fn a_hands_off_cards_agent_is_not_shown() {
        let board = board();
        let mut own = card(1, "Mine", &board);
        own.hands_off = true;
        own.agent = Some(CardAgent::new("t-1", AgentStatus::Running, NOW));
        let data = read(&board, &[own], &[]);
        let shown = &data["columns"][0]["cards"][0];
        assert_eq!(shown["handsOff"], true);
        assert!(shown.get("agent").is_none());
    }
}
