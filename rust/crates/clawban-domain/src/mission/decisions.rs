//! Decisions: what a mission asks the user, one at a time, and what they answered.

use serde::{Deserialize, Serialize};

use super::model::{Mission, long_ago, search_key};
use super::phase::MissionPhase;
use super::strings::refusals::{AnswerError, AskError};
use super::text;
use crate::ids::QuestionId;
use crate::time::Timestamp;

/// Most decisions waiting on the user at once in one mission; more would bury the thread.
pub const PENDING_LIMIT: usize = 3;
/// Most answers offered with one question.
pub const MAX_OPTIONS: usize = 4;

/// What the user decided, in their words. Numbered per mission; only the user's words get a number.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionDecision {
    pub number: u32,
    pub question: String,
    pub answer: String,
    #[serde(default = "long_ago")]
    pub answered_at: Timestamp,
}

impl MissionDecision {
    /// "D1".
    pub fn tag(&self) -> String {
        format!("D{}", self.number)
    }
}

/// A decision the mission waits on, shown to the user as a card they answer in place.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionQuestion {
    pub id: QuestionId,
    pub question: String,
    /// Why it matters, with a concrete example.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default)]
    pub options: Vec<String>,
    /// The card this blocks, as the asker named it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<String>,
    #[serde(default = "long_ago")]
    pub asked_at: Timestamp,
}

impl MissionQuestion {
    /// A question with nothing added.
    pub fn new(id: QuestionId, question: impl Into<String>, asked_at: Timestamp) -> Self {
        Self {
            id,
            question: question.into(),
            context: None,
            options: Vec::new(),
            blocks: None,
            asked_at,
        }
    }
}

/// A question as its asker sent it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestionDraft {
    pub question: String,
    pub context: Option<String>,
    pub options: Vec<String>,
    pub blocks: Option<String>,
}

/// "Q1", "Q2", … by position among the waiting questions.
pub fn question_tag(index: usize) -> String {
    format!("Q{}", index + 1)
}

/// The waiting question `name` stands for: its tag, its id, or its text (case and spacing ignored).
pub fn find<'m>(name: &str, mission: &'m Mission) -> Option<&'m MissionQuestion> {
    let name = name.trim();
    let tag = name
        .strip_prefix(['Q', 'q'])
        .and_then(|n| n.parse::<usize>().ok())
        .and_then(|n| mission.questions.get(n.checked_sub(1)?));
    if tag.is_some() {
        return tag;
    }
    if let Ok(id) = name.parse::<QuestionId>() {
        return mission.questions.iter().find(|q| q.id == id);
    }
    let key = search_key(name);
    mission
        .questions
        .iter()
        .find(|q| search_key(&q.question) == key)
}

/// The answers a coordinator records for the user, as question name and answer: each must name a waiting question
/// and say something. A question answered twice keeps its first answer.
pub fn resolve(
    answers: &[(String, String)],
    mission: &Mission,
) -> Result<Vec<(QuestionId, String)>, AnswerError> {
    let mut out: Vec<(QuestionId, String)> = Vec::new();
    for (name, answer) in answers {
        let Some(question) = find(name, mission) else {
            return Err(AnswerError::unknown(name, mission));
        };
        let answer = answer.trim();
        if answer.is_empty() {
            return Err(AnswerError::Blank);
        }
        if !out.iter().any(|(id, _)| *id == question.id) {
            out.push((question.id, answer.to_owned()));
        }
    }
    Ok(out)
}

impl Mission {
    /// The number the user's next decision gets.
    pub fn next_decision_number(&self) -> u32 {
        self.decisions.iter().map(|d| d.number).max().unwrap_or(0) + 1
    }

    /// Records the user's answer to a waiting question as the next decision. `None`, changing nothing, when the
    /// answer is blank or the question no longer waits.
    pub(super) fn answer(
        &mut self,
        question: QuestionId,
        answer: &str,
        now: Timestamp,
    ) -> Option<MissionDecision> {
        let answer = answer.trim();
        let index = self.questions.iter().position(|q| q.id == question)?;
        if answer.is_empty() {
            return None;
        }
        let decision = MissionDecision {
            number: self.next_decision_number(),
            question: self.questions.remove(index).question,
            answer: answer.to_owned(),
            answered_at: now,
        };
        self.decisions.push(decision.clone());
        Some(decision)
    }

    /// Adds a question for the user. `Ok(None)` when it already waits.
    pub(super) fn ask(
        &mut self,
        id: QuestionId,
        draft: &QuestionDraft,
        now: Timestamp,
    ) -> Result<Option<MissionQuestion>, AskError> {
        if !matches!(self.phase, MissionPhase::Planning | MissionPhase::Build) {
            return Err(AskError::wrong_phase(self));
        }
        let question = draft.question.trim();
        if question.is_empty() {
            return Err(AskError::NoQuestion);
        }
        if self.questions.len() >= PENDING_LIMIT {
            return Err(AskError::TooMany(self.questions.len()));
        }
        let key = search_key(question);
        if self
            .questions
            .iter()
            .any(|q| search_key(&q.question) == key)
        {
            return Ok(None);
        }
        let asked = MissionQuestion {
            id,
            question: question.to_owned(),
            context: text::filled(draft.context.as_deref()),
            options: text::entries(&draft.options, MAX_OPTIONS, usize::MAX),
            blocks: text::filled(draft.blocks.as_deref()),
            asked_at: now,
        };
        self.questions.push(asked.clone());
        Ok(Some(asked))
    }
}

/// A mission's first waiting decision, as the board asks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitingAsk<'m> {
    pub mission: &'m Mission,
    pub question: &'m MissionQuestion,
    /// How many of the mission's decisions wait, this one included.
    pub waiting: usize,
}

/// The first waiting decision of each started mission, in board order: one each, since a mission asks one at a time.
pub fn waiting_asks(missions: &[Mission]) -> Vec<WaitingAsk<'_>> {
    missions
        .iter()
        .filter(|m| m.phase.is_started())
        .filter_map(|mission| {
            Some(WaitingAsk {
                mission,
                question: mission.questions.first()?,
                waiting: mission.questions.len(),
            })
        })
        .collect()
}
