//! T3 threads that aren't on a card yet: which may be imported or switched to, and the card or agent they become.

use std::collections::BTreeMap;

use url::Url;

use super::Card;
use super::agent::{AgentStatus, CardAgent};
use super::title;
use crate::agent_runtime::RuntimeKind;
use crate::board::Board;
use crate::board::column::{Column, ColumnRole};
use crate::board::workspace::T3Project;
use crate::ids::{BoardId, CardId, ColumnId, ProjectId, ThreadId};
use crate::pr::PullRequestRef;
use crate::time::Timestamp;

/// Most past threads a card keeps.
pub const HISTORY_LIMIT: usize = 20;

/// A thread as T3 lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadSummary {
    pub id: ThreadId,
    pub title: String,
    pub status: AgentStatus,
    pub link: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    pub project_id: Option<ProjectId>,
    pub pull_requests: Vec<PullRequestRef>,
    pub settled: bool,
    /// The thread T3 made this one from. Such threads are never offered.
    pub parent: Option<ThreadId>,
}

/// A thread's id without the `prefix:` some have (`mcp:<uuid>`), in lowercase: how threads are compared.
pub fn key(id: &ThreadId) -> String {
    let id = id.as_str().trim();
    let last = id.rsplit(':').find(|p| !p.is_empty());
    last.unwrap_or(id).to_lowercase()
}

/// The thread a user means: an id, or a T3 link (`…/threads/<id>`).
pub fn reference(text: &str) -> Option<ThreadId> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let Some(url) = Url::parse(text)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
    else {
        return Some(text.into());
    };
    let parts: Vec<_> = url.path().split('/').filter(|p| !p.is_empty()).collect();
    let named = parts.iter().position(|p| *p == "threads");
    let id = named
        .and_then(|i| parts.get(i + 1))
        .or_else(|| parts.last())?;
    Some((*id).into())
}

/// Where a thread already is in Clawban.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    /// It is the captain or minion of this board.
    Coordinator { board: String },
    /// It works on this card.
    Card { card: CardId, board: String },
}

/// Every T3 thread Clawban holds, by [`key`]. A card that is being deleted holds none.
pub fn claims<'a>(
    boards: impl IntoIterator<Item = &'a Board> + Clone,
    cards: impl IntoIterator<Item = &'a Card>,
) -> BTreeMap<String, Claim> {
    let names: BTreeMap<BoardId, &str> = boards
        .clone()
        .into_iter()
        .map(|b| (b.id, b.name.as_str()))
        .collect();
    let mut out = BTreeMap::new();
    for card in cards.into_iter().filter(|c| !c.pending_archive) {
        let agent = card
            .agent
            .as_ref()
            .filter(|a| a.effective_runtime() == RuntimeKind::T3);
        if let (Some(agent), Some(board)) = (agent, names.get(&card.board_id)) {
            let claim = Claim::Card {
                card: card.id,
                board: (*board).to_owned(),
            };
            out.insert(key(&agent.thread_id), claim);
        }
    }
    for board in boards {
        let captain = board.captain.as_ref().map(|c| &c.thread);
        let minion = board.minion.as_ref().map(|m| &m.thread);
        for thread in captain.into_iter().chain(minion) {
            if thread.effective_runtime() == RuntimeKind::T3 {
                let claim = Claim::Coordinator {
                    board: board.name.clone(),
                };
                out.insert(key(&thread.thread_id), claim);
            }
        }
    }
    out
}

/// A thread offered for import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub thread: ThreadSummary,
    pub project_title: Option<String>,
    /// The card it is on already, and that card's board: picking the row goes there instead.
    pub on_card: Option<(CardId, String)>,
}

/// The threads to offer, newest first. Coordinators' threads and sub-threads are left out.
pub fn rows(
    threads: &[ThreadSummary],
    projects: &[T3Project],
    claims: &BTreeMap<String, Claim>,
) -> Vec<Row> {
    let mut threads: Vec<_> = threads.iter().filter(|t| t.parent.is_none()).collect();
    threads.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    let row = |t: &ThreadSummary| {
        let on_card = match claims.get(&key(&t.id)) {
            Some(Claim::Coordinator { .. }) => return None,
            Some(Claim::Card { card, board }) => Some((*card, board.clone())),
            None => None,
        };
        let project = projects
            .iter()
            .find(|p| Some(&p.id) == t.project_id.as_ref());
        Some(Row {
            thread: t.clone(),
            project_title: project.map(|p| p.title.clone()),
            on_card,
        })
    };
    threads.into_iter().filter_map(row).collect()
}

impl Row {
    /// Every word of `query` is in the title, project, status or id, whatever its case.
    pub fn matches(&self, query: &str) -> bool {
        let fields = [
            self.thread.title.as_str(),
            self.project_title.as_deref().unwrap_or_default(),
            self.thread.status.as_str(),
            self.thread.id.as_str(),
        ]
        .map(str::to_lowercase);
        query
            .to_lowercase()
            .split_whitespace()
            .all(|w| fields.iter().any(|f| f.contains(w)))
    }
}

impl ThreadSummary {
    /// The agent of a card made from this thread. It isn't marked as Clawban's: the user started it, so it is never
    /// renamed.
    pub fn agent(&self, now: Timestamp) -> CardAgent {
        CardAgent {
            link: self.link.clone(),
            pull_requests: self.pull_requests.clone(),
            updated_at: self.updated_at,
            settled: self.settled,
            thread_title: Some(self.title.clone()),
            launched_by_clawban: Some(false),
            ..CardAgent::new(self.id.clone(), self.status, self.created_at.unwrap_or(now))
        }
    }

    /// The kind of column its state suggests.
    pub fn suggested_role(&self, now: Timestamp) -> ColumnRole {
        // A settled thread that still runs is working too.
        let agent = CardAgent {
            settled: false,
            ..self.agent(now)
        };
        if agent.is_live() {
            ColumnRole::InProgress
        } else if agent.open_pr_count() > 0 {
            ColumnRole::Review
        } else if agent.all_prs_done() {
            ColumnRole::Done
        } else {
            ColumnRole::Todo
        }
    }

    /// The column its card goes in: the one asked for, else the one its state suggests (In Progress stands in for In
    /// Review), else To Do, else the first shown.
    pub fn column<'b>(
        &self,
        board: &'b Board,
        asked: Option<ColumnId>,
        now: Timestamp,
    ) -> Option<&'b Column> {
        let role = self.suggested_role(now);
        let stand_in = (role == ColumnRole::Review).then_some(ColumnRole::InProgress);
        let suggested = || {
            [Some(role), stand_in, Some(ColumnRole::Todo)]
                .into_iter()
                .flatten()
                .find_map(|r| board.column_for(r))
        };
        board
            .columns
            .iter()
            .find(|c| Some(c.id) == asked)
            .or_else(suggested)
            .or_else(|| board.columns.iter().find(|c| !c.hidden))
            .or_else(|| board.columns.first())
    }

    /// The card's title: the thread's, without Clawban's mark.
    pub fn card_title(&self) -> String {
        match title::stripped(&self.title) {
            "" => "Untitled T3 session".to_owned(),
            title => title.to_owned(),
        }
    }

    /// The card's notes say where it came from, so its Linear issue isn't empty.
    pub fn notes(&self) -> String {
        match &self.link {
            Some(link) => format!("Imported from T3: {link}"),
            None => format!("Imported from T3: thread {}", self.id),
        }
    }

    /// The card's agent once it is switched to this thread. Whether the title carries Clawban's mark stays as it was.
    pub fn agent_replacing(&self, old: Option<&CardAgent>, now: Timestamp) -> CardAgent {
        CardAgent {
            title_prefixed: old.and_then(|a| a.title_prefixed).map(|_| true),
            launched_by_clawban: Some(old.is_some_and(CardAgent::is_clawban_launched_t3)),
            ..self.agent(now)
        }
    }
}

/// `history` with `thread` as its last entry and without `current`, at most [`HISTORY_LIMIT`] long.
pub fn remember(thread: &ThreadId, history: &[ThreadId], current: &ThreadId) -> Vec<ThreadId> {
    let (thread_key, current) = (key(thread), key(current));
    let mut out: Vec<_> = history
        .iter()
        .filter(|t| key(t) != thread_key)
        .chain([thread])
        .filter(|t| key(t) != current)
        .cloned()
        .collect();
    out.drain(..out.len().saturating_sub(HISTORY_LIMIT));
    out
}

/// The threads `card` can switch to: those it had before and those with the same title, never one that a coordinator or
/// another card has. Those at work first, then the newest.
pub fn candidates<'t>(
    card: &Card,
    threads: &'t [ThreadSummary],
    claims: &BTreeMap<String, Claim>,
    now: Timestamp,
) -> Vec<&'t ThreadSummary> {
    let current = card.agent.as_ref().map(|a| key(&a.thread_id));
    let past: Vec<_> = card.past_thread_ids.iter().map(key).collect();
    let title = card.agent.as_ref().and_then(|a| a.thread_title.as_deref());
    let title = title.map(title::stripped).filter(|t| !t.is_empty());
    let fits = |t: &&ThreadSummary| {
        let key = key(&t.id);
        let is_free = match claims.get(&key) {
            Some(Claim::Coordinator { .. }) => false,
            Some(Claim::Card { card: id, .. }) => *id == card.id,
            None => true,
        };
        is_free
            && t.parent.is_none()
            && current.as_ref() != Some(&key)
            && (past.contains(&key) || title == Some(title::stripped(&t.title)))
    };
    let mut out: Vec<_> = threads.iter().filter(fits).collect();
    out.sort_by_key(|t| std::cmp::Reverse((t.agent(now).is_live(), t.updated_at.or(t.created_at))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::fixtures::{
        T0, after, board_id, captain, card_in, card_with, column as new_column, edit, minion,
        personal_board, pr, project_board,
    };
    use crate::pr::PrState;

    const TITLE: &str = "[🦞 Security Audit] PLA-1791 Argo CD is prod cluster-admin";

    fn thread(id: &str, status: AgentStatus, updated: i64) -> ThreadSummary {
        ThreadSummary {
            id: id.into(),
            title: TITLE.to_owned(),
            status,
            link: Some(format!("https://app.t3.codes/threads/{id}")),
            created_at: None,
            updated_at: Some(after(updated)),
            project_id: Some("proj-1".into()),
            pull_requests: Vec::new(),
            settled: false,
            parent: None,
        }
    }

    fn titled(id: &str, title: &str, updated: i64) -> ThreadSummary {
        ThreadSummary {
            title: title.to_owned(),
            ..thread(id, AgentStatus::Completed, updated)
        }
    }

    #[test]
    fn remember_keeps_order_dedupes_and_drops_current() {
        let ids = |list: &[&str]| list.iter().map(|t| ThreadId::from(*t)).collect::<Vec<_>>();
        let kept = |thread: &str, history: &[&str], current: &str| {
            remember(&thread.into(), &ids(history), &current.into())
        };
        assert_eq!(kept("a", &[], "b"), ids(&["a"]));
        assert_eq!(kept("a", &["mcp:a", "c"], "b"), ids(&["c", "a"]));
        assert_eq!(kept("a", &["b", "c"], "mcp:b"), ids(&["c", "a"]));
        let many: Vec<_> = (0..30).map(|n| ThreadId::new(n.to_string())).collect();
        let kept = remember(&"x".into(), &many, &"y".into());
        assert_eq!(kept.len(), HISTORY_LIMIT);
        assert_eq!(kept.last(), Some(&"x".into()));
    }

    #[test]
    fn candidates_same_title_or_past_running_first_never_others() {
        let board = project_board("Security Audit");
        let mut card = card_with(&board, "mcp:last", AgentStatus::Completed);
        edit(&mut card, |a| a.thread_title = Some(TITLE.to_owned()));
        card.past_thread_ids = vec!["renamed".into()];
        let other = card_with(&board, "theirs", AgentStatus::Running);
        let cards = [card.clone(), other];
        let threads = [
            thread("last", AgentStatus::Completed, 0),
            thread("mcp:failed", AgentStatus::Failed, 30),
            thread("mcp:orphan", AgentStatus::Running, 10),
            titled("renamed", "Something else", 20),
            thread("theirs", AgentStatus::Running, 40),
            titled("unrelated", "Fix login", 50),
        ];
        let found = candidates(&card, &threads, &claims(&[board], &cards), T0);
        let ids: Vec<_> = found.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["mcp:orphan", "mcp:failed", "renamed"]);
    }

    #[test]
    fn key_and_thread_reference() {
        assert_eq!(key(&"mcp:ABC-1".into()), "abc-1");
        assert_eq!(key(&" abc-1 ".into()), "abc-1");
        let named = |text| reference(text).map(|t| t.as_str().to_owned());
        assert_eq!(
            named("https://app.t3.codes/threads/mcp:abc-1").as_deref(),
            Some("mcp:abc-1")
        );
        assert_eq!(
            named("https://app.t3.codes/threads/abc-1/").as_deref(),
            Some("abc-1")
        );
        assert_eq!(named("  abc-1\n").as_deref(), Some("abc-1"));
        assert_eq!(named("mcp:abc-1").as_deref(), Some("mcp:abc-1"));
        assert_eq!(named("   "), None);
    }

    #[test]
    fn rows_hide_captains_and_sub_threads_and_mark_threads_on_cards() {
        let mut board = project_board("Trailhead");
        board.captain = captain("mate-1");
        board.minion = minion("minion-1");
        let taken = card_with(&board, "mcp:taken-1", AgentStatus::Idle);
        let mut going = card_with(&board, "freed-1", AgentStatus::Idle);
        going.pending_archive = true;
        // Rex's ids are its own, even when one is spelled like a thread's.
        let mut rex = card_with(&board, "free-1", AgentStatus::Idle);
        edit(&mut rex, |a| a.runtime = Some(RuntimeKind::Rex));
        let project = T3Project {
            id: "proj-1".into(),
            title: "Trailhead".to_owned(),
            workspace_root: "/tmp/trailhead".to_owned(),
        };
        let threads = [
            titled("taken-1", "Fix login", 10),
            titled("mcp:mate-1", "Fix login", 50),
            titled("minion-1", "Fix login", 60),
            titled("free-1", "Fix login", 30),
            ThreadSummary {
                parent: Some("free-1".into()),
                ..titled("child-1", "Fix login", 40)
            },
            titled("freed-1", "Fix login", 20),
            ThreadSummary {
                project_id: Some("elsewhere".into()),
                ..titled("other", "Fix login", 5)
            },
        ];
        let id = taken.id;
        let claims = claims(&[board], &[taken, going, rex]);
        let rows = rows(&threads, &[project], &claims);
        let ids: Vec<_> = rows.iter().map(|r| r.thread.id.as_str()).collect();
        assert_eq!(ids, ["free-1", "freed-1", "taken-1", "other"]);
        assert_eq!(rows[2].on_card, Some((id, "Trailhead".to_owned())));
        assert_eq!((&rows[0].on_card, &rows[1].on_card), (&None, &None));
        assert_eq!(rows[0].project_title.as_deref(), Some("Trailhead"));
        assert_eq!(rows[3].project_title, None);
        assert!(rows[0].matches("LOGIN trail") && rows[0].matches(""));
        assert!(!rows[0].matches("signup"));
    }

    #[test]
    fn column_follows_thread_state() {
        let board = project_board("B");
        let with_prs = |states: &[PrState]| ThreadSummary {
            pull_requests: (1..).zip(states).map(|(n, s)| pr(n, Some(*s))).collect(),
            ..thread("a", AgentStatus::Completed, 0)
        };
        let role = |t: &ThreadSummary| t.column(&board, None, T0).unwrap().role;
        assert_eq!(
            role(&thread("a", AgentStatus::Running, 0)),
            ColumnRole::InProgress
        );
        assert_eq!(
            role(&thread("a", AgentStatus::Waiting, 0)),
            ColumnRole::InProgress
        );
        assert_eq!(
            role(&with_prs(&[PrState::Open, PrState::Merged])),
            ColumnRole::Review
        );
        assert_eq!(
            role(&with_prs(&[PrState::Merged, PrState::Closed])),
            ColumnRole::Done
        );
        assert_eq!(role(&with_prs(&[PrState::Closed])), ColumnRole::Todo);
        assert_eq!(role(&thread("a", AgentStatus::Idle, 0)), ColumnRole::Todo);
        let settled = ThreadSummary {
            settled: true,
            ..thread("a", AgentStatus::Running, 0)
        };
        assert_eq!(role(&settled), ColumnRole::InProgress, "it still runs");

        let personal = personal_board("P");
        let column = with_prs(&[PrState::Open]).column(&personal, None, T0);
        assert_eq!(
            column.unwrap().role,
            ColumnRole::InProgress,
            "no In Review column"
        );
        let done = personal.column_for(ColumnRole::Done).unwrap();
        let running = thread("a", AgentStatus::Running, 0);
        assert_eq!(running.column(&personal, Some(done.id), T0), Some(done));
        let stuff = vec![new_column("Stuff", ColumnRole::Backlog)];
        let bare = Board::new(board_id(), "X", stuff, T0);
        assert_eq!(running.column(&bare, None, T0).unwrap().name, "Stuff");
    }

    #[test]
    fn the_agent_and_the_notes_of_a_card_come_from_its_thread() {
        let listed = ThreadSummary {
            pull_requests: vec![pr(4, Some(PrState::Open))],
            ..thread("mcp:abc-1", AgentStatus::Completed, 100)
        };
        let from = "Imported from T3: https://app.t3.codes/threads/mcp:abc-1";
        assert_eq!(listed.notes(), from);
        let agent = listed.agent(T0);
        assert_eq!(agent.thread_id, listed.id);
        assert_eq!(agent.title_prefixed, None, "it is never renamed");
        assert_eq!(agent.launched_by_clawban, Some(false));
        assert_eq!(agent.thread_title.as_deref(), Some(TITLE));
        assert_eq!(agent.pull_requests, listed.pull_requests);
        assert_eq!(
            (agent.status, agent.started_at),
            (AgentStatus::Completed, T0)
        );
        assert_eq!(agent.updated_at, listed.updated_at);

        let blank = ThreadSummary {
            title: String::new(),
            link: None,
            ..listed
        };
        assert_eq!(blank.card_title(), "Untitled T3 session");
        assert_eq!(blank.notes(), "Imported from T3: thread mcp:abc-1");
    }

    #[test]
    fn a_card_named_after_a_thread_carries_no_mark() {
        assert_eq!(
            titled("a", "[🦞 Old] Fix login", 0).card_title(),
            "Fix login"
        );
        assert_eq!(
            titled("a", "[🦞 Old]", 0).card_title(),
            "Untitled T3 session"
        );
        let card = card_in(&project_board("B"), ColumnRole::Todo, "C");
        assert!(card.agent.is_none());
        let agent = titled("a", TITLE, 0).agent_replacing(None, T0);
        assert_eq!(
            (agent.title_prefixed, agent.launched_by_clawban),
            (None, Some(false))
        );
    }
}
