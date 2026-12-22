//! Cards: one card with everything its panel shows, and the ways to find one.

use std::collections::{BTreeMap, BTreeSet};

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::board::column::Column;
use clawban_domain::card::Card;
use clawban_domain::card::needs_you::NeedsYou;
use clawban_domain::card::session::Workspace;
use clawban_domain::card::threads::{self, Claim};
use clawban_domain::ids::{AgentId, CardId, LinearIssueId, RexBlockId, ThreadId};
use clawban_domain::mission::Mission;
use clawban_domain::subtask::Relations;
use clawban_domain::yard::AgentGroup;
use clawban_integrations::linear::urls;

use super::{Seen, View};

/// A card and what is known about it.
#[derive(Clone, Debug)]
pub struct CardDetail<'v> {
    pub card: &'v Card,
    pub board: &'v Board,
    pub column: Option<&'v Column>,
    pub mission: Option<&'v Mission>,
    /// Its parent and subtasks.
    pub relations: Relations,
    /// Where its agent works or would work.
    pub workspace: Workspace<'v>,
    /// The section of the Agents list it is in.
    pub group: Option<AgentGroup>,
    /// What it wants from the user.
    pub needs: Option<NeedsYou>,
    /// Its changes go to Linear.
    pub syncs: bool,
    /// Where Linear has it, while auto-move is off and it went elsewhere here.
    pub pinned_column: Option<&'v Column>,
}

/// `acme` of `https://linear.app/acme/issue/PLA-1/title`.
fn workspace_of(issue_url: &str) -> Option<&str> {
    urls::identifier(issue_url)?;
    let (_, path) = issue_url.split_once("linear.app/")?;
    path.split('/').next()
}

impl View {
    pub fn card_detail(&self, id: CardId, seen: Seen<'_>) -> Option<CardDetail<'_>> {
        let card = self.card(id)?;
        let board = self.board(card.board_id)?;
        let facts = self.facts(board, seen);
        let on = board.with(&facts);
        let missions = self.missions_on(board.id).iter();
        Some(CardDetail {
            card,
            board,
            column: board.columns.iter().find(|c| c.id == card.column_id),
            mission: missions.into_iter().find(|m| Some(m.id) == card.mission_id),
            relations: self.relations(board).remove(&id).unwrap_or_default(),
            workspace: Workspace::of(card, Some(board)),
            group: AgentGroup::of(card, on, seen.now),
            needs: NeedsYou::of(card, on, seen.now),
            syncs: card.syncs_on(board),
            pinned_column: card.pinned_linear_column(board),
        })
    }

    /// The card whose agent has this T3 thread now.
    pub fn card_with_thread(&self, thread: &ThreadId) -> Option<&Card> {
        let place = self.indexes.by_t3_thread.get(thread)?;
        Some(&self.work.cards[*place])
    }

    /// The card whose agent runs in this Rex pane.
    pub fn card_with_rex_block(&self, block: &RexBlockId) -> Option<&Card> {
        let place = self.indexes.by_rex_block.get(block)?;
        Some(&self.work.cards[*place])
    }

    pub fn card_with_rex_agent(&self, agent: &AgentId) -> Option<&Card> {
        let place = self.indexes.by_rex_agent.get(agent)?;
        Some(&self.work.cards[*place])
    }

    /// The cards whose agent opened this pull request.
    pub fn cards_with_pr(&self, url: &str) -> impl Iterator<Item = &Card> {
        self.at(self.indexes.by_pr.get(url))
    }

    /// The card that syncs with a Linear issue, one being deleted too.
    pub fn card_syncing(&self, issue: &LinearIssueId) -> Option<&Card> {
        let has = |c: &&Card| c.linear.as_ref().is_some_and(|l| l.issue_id == *issue);
        self.work.cards.iter().find(has)
    }

    /// Who has which thread, so an import can say so.
    pub fn claims(&self) -> BTreeMap<String, Claim> {
        threads::claims(&self.work.boards, &self.work.cards)
    }

    /// The Linear workspace of each team key, from the issues the cards link to. When there is one workspace, the
    /// boards' teams and `teams` are in it too.
    pub fn linear_workspaces(&self, teams: &[&str]) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for issue in self.work.cards.iter().filter_map(Card::linear_issue) {
            let team = issue.identifier.split_once('-').map(|(team, _)| team);
            if let (Some(team), Some(workspace)) = (team, workspace_of(&issue.url)) {
                let team = team.to_uppercase();
                out.entry(team).or_insert_with(|| workspace.to_owned());
            }
        }
        let all: BTreeSet<_> = out.values().cloned().collect();
        if let (Some(only), 1) = (all.first(), all.len()) {
            let linked = self.work.boards.iter().filter_map(|b| b.linear.as_ref());
            let linked = linked.map(|l| l.team_key.as_str());
            for team in teams.iter().copied().chain(linked) {
                let team = team.to_uppercase();
                out.entry(team).or_insert_with(|| only.clone());
            }
        }
        out
    }

    /// The cards whose agents run in `runtime`: what its monitor polls.
    pub fn agents_in(&self, runtime: RuntimeKind) -> impl Iterator<Item = &Card> {
        self.cards_with_agents().filter(move |c| {
            c.agent
                .as_ref()
                .is_some_and(|a| a.effective_runtime() == runtime)
        })
    }
}
