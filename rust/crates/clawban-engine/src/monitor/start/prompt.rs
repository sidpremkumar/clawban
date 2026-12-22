//! What a new agent is told to do.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::chat::fence::Fence;
use clawban_domain::mission::strings::briefs::PROOF_IN_PR;
use clawban_integrations::linear::model::{Comment, IssueDetail};

/// How many of an issue's comments a prompt has, the latest ones.
const COMMENTS: usize = 8;

/// A prompt made of parts with an empty line between them.
struct Draft<'a> {
    text: String,
    /// Marks what others wrote, for agents that get their prompt that way.
    fence: Option<&'a Fence>,
}

impl<'a> Draft<'a> {
    fn new(fence: Option<&'a Fence>) -> Self {
        let mut draft = Self {
            text: String::new(),
            fence,
        };
        if let Some(fence) = fence {
            draft.add(&fence.instruction());
        }
        draft
    }

    fn add(&mut self, part: &str) {
        self.text.push_str(part);
        self.text.push_str("\n\n");
    }

    fn add_unless_blank(&mut self, part: &str) {
        if !part.trim().is_empty() {
            self.add(part);
        }
    }

    fn mark_outside(&self, text: &str) -> String {
        let fenced = self.fence.map(|fence| fence.block(text));
        fenced.unwrap_or_else(|| text.to_owned())
    }

    /// Ends it with the board's canvases and what every agent is told.
    fn end(mut self, board: &Board, issue: Option<&str>) -> String {
        self.text.push_str(&board.canvas_section());
        self.text.push_str(&footer(issue));
        self.text
    }
}

/// The fence for what others wrote, when the card or its board runs in Rex.
fn fence_for<'a>(card: &Card, board: &Board, fence: &'a Fence) -> Option<&'a Fence> {
    let rex = Some(RuntimeKind::Rex);
    let is_rex = card.effective_runtime() == rex || Some(board.effective_runtime()) == rex;
    is_rex.then_some(fence)
}

/// The prompt for a card. One that is a slash command goes as the user typed it.
pub fn for_card(card: &Card, board: &Board, extra: &str, fence: &Fence) -> String {
    let notes = card.notes.trim();
    if card.allow_slash_passthrough && notes.starts_with('/') {
        return match extra.trim() {
            "" => notes.to_owned(),
            more => format!("{notes}\n\n{more}"),
        };
    }
    let mut draft = Draft::new(fence_for(card, board, fence));
    let issue = card.linear_issue();
    draft.add(&format!("# {}", draft.mark_outside(&card.title)));
    if let Some(issue) = issue {
        draft.add(&format!(
            "Linear issue: {} ({})",
            issue.identifier, issue.url
        ));
    }
    if !card.notes.is_empty() {
        draft.add(&draft.mark_outside(&card.notes));
    }
    draft.add_unless_blank(extra);
    // A stage's proof is read from its pull request, so its agent has to put it there.
    if card.mission_id.is_some() {
        draft.add(PROOF_IN_PR);
    }
    draft.end(board, issue.map(|issue| issue.identifier.as_str()))
}

/// The prompt for the card's issue as it stands in Linear now, with its latest comments.
pub fn for_issue(
    issue: &IssueDetail,
    card: &Card,
    board: &Board,
    extra: &str,
    fence: &Fence,
) -> String {
    let mut draft = Draft::new(fence_for(card, board, fence));
    let title = draft.mark_outside(&issue.title);
    draft.add(&format!("# {} {title}", issue.identifier));
    draft.add(&issue.url);
    let description = issue.description.trim();
    if !description.is_empty() {
        draft.add(&draft.mark_outside(description));
    }
    let said = issue.comments.iter().filter(|c| !c.body.trim().is_empty());
    let mut comments: Vec<_> = said.collect();
    comments.sort_by_key(|comment| comment.created_at);
    let latest = &comments[comments.len().saturating_sub(COMMENTS)..];
    if !latest.is_empty() {
        draft.add("## Comments");
    }
    for comment in latest {
        let body = draft.mark_outside(comment.body.trim());
        draft.add(&format!("{}{body}", byline(comment)));
    }
    draft.add_unless_blank(extra);
    draft.end(board, Some(&issue.identifier))
}

/// Who wrote a comment and on which day, as far as that is known.
fn byline(comment: &Comment) -> String {
    let day = comment.created_at.map(|at| {
        let at = at.to_string();
        at.split_once('T')
            .map_or(at.clone(), |(day, _)| day.to_owned())
    });
    let parts: Vec<_> = comment.author.clone().into_iter().chain(day).collect();
    if parts.is_empty() {
        return String::new();
    }
    format!("**{}**:\n", parts.join(", "))
}

fn footer(issue: Option<&str>) -> String {
    let mentions = issue.map(|id| format!(" whose title or description mentions {id}"));
    format!(
        "---\nYou are working in your own git worktree on a fresh branch. Make the change, run the relevant checks, \
         commit, push the branch and open a pull request{}. If something is ambiguous, ask before guessing.",
        mentions.unwrap_or_default()
    )
}
