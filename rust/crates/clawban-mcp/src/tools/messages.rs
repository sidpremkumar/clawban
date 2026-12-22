//! Talking with the agent on a card: messages to it, what it says, and the user's answers to its questions.

use std::collections::{BTreeMap, BTreeSet};

use clawban_domain::agent_runtime::{AgentSnapshot, RuntimeKind, SendRequest};
use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent, RequestKind};
use clawban_domain::ids::ThreadId;
use clawban_engine::for_mcp::{self, Form, PendingRequest, Push, Questions, Response, ServerError};
use clawban_engine::outbound::{self, Asker, OutboundError, ThreadAct, ThreadError};
use clawban_engine::query::Seen;
use clawban_engine::services::Desk;
use serde::{Deserialize, Serialize};

use super::agents::up;
use super::refusal::Refusal;
use super::show::{CardInfo, PullInfo, idle_reason, pull_info};
use super::{Answer, Ask, Tool, ToolError, dry_run, reason};
use crate::authz::Who;

/// Most characters of one message an agent wrote.
pub(super) const LONGEST: usize = 2000;

pub(super) fn cut(text: &str) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

pub(super) struct SendToAgent;

/// When a message reaches an agent at work.
#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Deliver {
    #[default]
    Queue,
    Now,
    Interrupt,
}

#[derive(Deserialize)]
pub(super) struct SendArgs {
    card: Option<String>,
    board: Option<String>,
    message: Option<String>,
    deliver: Option<Deliver>,
    reset_loop: Option<bool>,
}

type Sent = outbound::Answer<()>;

/// Sends it to a thread in T3, and says when the agent gets it.
fn send_in_t3(
    ask: &Ask<'_>,
    desk: &Desk,
    agent: &CardAgent,
    message: &str,
    deliver: Deliver,
) -> Result<(Sent, String), Refusal> {
    let unsent = |why: String| Refusal::NotSent {
        thread: agent.thread_id.clone(),
        why,
        hint: up(RuntimeKind::T3),
    };
    let push = |how| {
        let message = message.to_owned();
        let act = ThreadAct::SendNow { message, how };
        desk.tools
            .out
            .change_thread(&agent.thread_id, &act, Asker::Tool)
    };
    let queue = || {
        let sent = desk.tools.out.send(agent, &automated(message));
        sent.map_err(|why| unsent(ask.why(&why)))
    };
    match deliver {
        Deliver::Queue => Ok((queue()?, String::new())),
        Deliver::Now => match push(Push::Steer) {
            Ok(sent) => Ok((
                sent,
                " It steers the agent's current turn right away.".to_owned(),
            )),
            Err(OutboundError::Held(why)) => Err(unsent(reason(&why))),
            Err(why) => {
                let how = format!(
                    " Couldn't send it right away ({}), so it is queued behind the agent's current turn.",
                    ask.why(&why)
                );
                Ok((queue()?, how))
            }
        },
        Deliver::Interrupt => match push(Push::Interrupt) {
            Ok(sent) => {
                let how = " It stopped the agent's current turn and runs as its next one.";
                Ok((sent, how.to_owned()))
            }
            Err(OutboundError::Failed(ThreadError::T3(why)))
                if !matches!(why, ServerError::NotSent(_)) =>
            {
                let how = format!(
                    " Sent, but couldn't stop the agent's current turn ({}), so it is queued behind it.",
                    ask.why(&why)
                );
                Ok((outbound::Answer::Done(()), how))
            }
            Err(why) => Err(unsent(ask.why(&why))),
        },
    }
}

/// A message no person typed.
pub(super) fn automated(message: &str) -> SendRequest {
    SendRequest {
        message: message.to_owned(),
        automated: true,
    }
}

impl Ask<'_> {
    /// Refuses to steer an agent whose card's loop guard has tripped. Looks at the card as it is now.
    fn refuse_paused(&self, card: &Card) -> Result<(), Refusal> {
        let view = self.engine.view();
        let now = view.card(card.id).unwrap_or(card);
        let state = now.agent.as_ref().and_then(|a| a.loop_state.as_ref());
        match state.filter(|state| state.is_paused()) {
            Some(state) => {
                // What failed is told in the words of the check or the agent.
                let mut state = state.clone();
                state.summary = state.summary.map(|why| self.quote(&why));
                Err(Refusal::LoopPaused(state.refusal(now)))
            }
            None => Ok(()),
        }
    }

    /// Remembers which coordinator asked, so the agent's answer comes back to it.
    fn note_asked(&self, desk: &Desk, card: &Card) {
        let Some(board) = self.view.board(card.board_id) else {
            return;
        };
        let facts = self.view.facts(board, Seen::at(self.engine.now()));
        let asker = self.thread.or_else(|| self.own_thread(board));
        if let Some(asker) = asker.filter(|id| board.with(&facts).is_coordinator(id)) {
            desk.monitor.herald().asked(card.id, asker);
        }
    }
}

impl Tool for SendToAgent {
    type Args = SendArgs;
    type Output = CardInfo;

    fn run(args: SendArgs, ask: &Ask<'_>) -> Result<Answer<CardInfo>, ToolError> {
        let (card, agent) = ask.card_agent(args.card.as_deref(), args.board.as_deref())?;
        let message = super::needed(args.message.as_deref(), "message")?;
        let desk = ask.desk()?;
        let is_coordinator = matches!(
            ask.guard.caller.who,
            Who::Captain { .. } | Who::MissionMate { .. } | Who::Minion { .. }
        );
        let is_guarded = is_coordinator && args.reset_loop != Some(true);
        if args.reset_loop == Some(true) {
            let why = "Reset via clawban_send_to_agent (reset_loop: true)";
            desk.monitor.reset_loop(card.id, why);
        } else if is_guarded {
            ask.refuse_paused(card)?;
        }
        let link = DeepLink::Card(card.id).markdown();
        let (title, thread) = (&card.title, &agent.thread_id);
        let deliver = args.deliver.unwrap_or_default();
        let (sent, said) = if agent.effective_runtime() == RuntimeKind::Rex {
            if deliver == Deliver::Now {
                return Err(ToolError::NotInRex {
                    why: "deliver: \"now\" is not supported on Rex agents. Omit `deliver` or use default.",
                    hint: "omit deliver or use default",
                });
            }
            if agent.awaits_user() {
                return Err(Refusal::WaitsInRex(title.clone(), link).into());
            }
            let sent = desk.tools.out.send(agent, &automated(message));
            let sent = sent.map_err(|why| Refusal::NotSentToPane(thread.clone(), ask.why(&why)));
            (
                sent?,
                format!("Sent to the Rex agent on \"{title}\" ({thread})."),
            )
        } else {
            // What Clawban noted can be a few seconds old. Only an open request counts: T3 also calls a thread waiting
            // whose turn ended while it watches its pull request, and that one takes messages.
            let open = ask.engine.ports().lookups.requests(thread);
            if agent.awaits_user() || open.is_ok_and(|open| !open.is_empty()) {
                return Err(Refusal::WaitsForUser(title.clone(), link).into());
            }
            if is_guarded {
                // It may have tripped while T3 was asked.
                ask.refuse_paused(card)?;
            }
            let (sent, how) = send_in_t3(ask, &desk, agent, message, deliver)?;
            (
                sent,
                format!("Sent to the agent on \"{title}\" (thread {thread}).{how}"),
            )
        };
        if sent == outbound::Answer::DryRun {
            let would = format!("the message would have been sent to the agent on \"{title}\"");
            return Ok(ask.card_now(card, format!("{} {link}", dry_run(&would)))?);
        }
        ask.note_asked(&desk, card);
        desk.monitor.refresh(card.id);
        Ok(ask.card_now(card, format!("{said} {link}"))?)
    }
}

pub(super) struct ReadAgent;

#[derive(Deserialize)]
pub(super) struct ReadArgs {
    card: Option<String>,
    board: Option<String>,
    messages: Option<i64>,
}

#[derive(Serialize)]
pub(super) struct AgentSays {
    card: String,
    card_link: String,
    thread_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    runtime: Option<RuntimeKind>,
    status: &'static str,
    needs_input: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    idle_reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    t3_link: Option<String>,
    pull_requests: Vec<PullInfo>,
    messages: Vec<Message>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pending_questions: Vec<Asked>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    other_requests: Vec<Other>,
}

#[derive(Serialize)]
struct Message {
    role: &'static str,
    text: String,
}

/// A question to the user. Its words are the agent's, and get fenced.
#[derive(Serialize)]
struct Asked {
    id: String,
    question: String,
    multi_select: bool,
    options: Vec<Choice>,
}

#[derive(Serialize)]
struct Choice {
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

/// Something only the user can answer, in Clawban or T3.
#[derive(Serialize)]
struct Other {
    kind: RequestKind,
    title: String,
}

fn questions(requests: &[PendingRequest]) -> impl Iterator<Item = (&PendingRequest, &Questions)> {
    requests.iter().filter_map(|request| match &request.form {
        Form::Questions(asked) => Some((request, asked)),
        _ => None,
    })
}

fn asked(requests: &[PendingRequest]) -> Vec<Asked> {
    let all = questions(requests).flat_map(|(_, asked)| &asked.questions);
    all.map(|question| Asked {
        id: question.id.clone(),
        question: question.text.clone(),
        multi_select: question.multi_select,
        options: question
            .options
            .iter()
            .map(|option| Choice {
                label: option.label.clone(),
                description: option.detail.clone(),
            })
            .collect(),
    })
    .collect()
}

fn others(requests: &[PendingRequest]) -> Vec<Other> {
    let others = requests
        .iter()
        .filter(|r| !matches!(r.form, Form::Questions(_)));
    others
        .map(|request| Other {
            kind: request.kind,
            title: request.title.clone(),
        })
        .collect()
}

impl Ask<'_> {
    fn read_in_t3(
        &self,
        card: &Card,
        agent: &CardAgent,
        count: usize,
    ) -> Result<Answer<AgentSays>, Refusal> {
        let lookups = &self.engine.ports().lookups;
        let read = lookups.t3_conversation(&agent.thread_id, count);
        let (now, messages) = read.map_err(|why| Refusal::Unread {
            thread: agent.thread_id.clone(),
            why: self.why(&why),
        })?;
        let requests = lookups.requests(&agent.thread_id).unwrap_or_default();
        // T3's "waiting" alone is an agent that watches its pull request or a background task, and takes messages.
        let needs_input = now.pending_request_count > 0 || !requests.is_empty();
        let idle = idle_reason(now.status, needs_input, agent.background_work.as_deref());
        let link = DeepLink::Card(card.id);
        let messages: Vec<_> = messages
            .iter()
            .rev()
            .take(count)
            .rev()
            .map(|message| Message {
                role: if message.by_agent {
                    "assistant"
                } else {
                    "user"
                },
                text: cut(&message.text),
            })
            .collect();
        let note = match idle {
            _ if needs_input => ", needs input",
            Some("watching_pr") => ", idle watching its PR (takes messages)",
            Some(_) => ", idle waiting on background work (takes messages)",
            None => "",
        };
        let pending_questions = asked(&requests);
        let asks = if pending_questions.is_empty() {
            ""
        } else {
            " It asked the user a question (pending_questions): ask them it with your question tool, then pass on their \
             answer with clawban_answer_agent."
        };
        let said = format!(
            "Agent on \"{}\": {}{note}, {} message(s).{asks} {}",
            card.title,
            now.status.as_str(),
            messages.len(),
            link.markdown()
        );
        let says = AgentSays {
            card: card.title.clone(),
            card_link: link.to_string(),
            thread_id: agent.thread_id.to_string(),
            runtime: None,
            status: now.status.as_str(),
            needs_input,
            idle_reason: idle,
            branch: now.branch.or_else(|| agent.branch.clone()),
            t3_link: now.link.or_else(|| agent.link.clone()),
            pull_requests: now.pull_requests.iter().map(pull_info).collect(),
            messages,
            pending_questions,
            other_requests: others(&requests),
        };
        Ok(Answer::Fenced(said, says))
    }

    fn read_in_rex(&self, card: &Card, agent: &CardAgent) -> Result<Answer<AgentSays>, Refusal> {
        let seen = self.desk()?.tools.eyes.look(agent);
        let seen = seen.map_err(|why| Refusal::UnreadPane {
            thread: agent.thread_id.clone(),
            why: self.why(&why),
        })?;
        let lookups = &self.engine.ports().lookups;
        let pane = agent.rex.as_ref();
        let text = pane.map(|pane| lookups.rex_text(&pane.session_id, &pane.block_id));
        let text = text.transpose().map_err(|why| self.why(&why));
        Ok(says_in_rex(card, agent, &seen.snapshot, text))
    }
}

/// What an agent in a pane says, which is the end of what stands in it.
pub(super) fn says_in_rex(
    card: &Card,
    agent: &CardAgent,
    now: &AgentSnapshot,
    text: Result<Option<String>, String>,
) -> Answer<AgentSays> {
    let (text, trouble) = match text {
        Ok(text) => (text.unwrap_or_default(), String::new()),
        Err(why) => (String::new(), format!(" Its text can't be read: {why}.")),
    };
    let start = text.char_indices().rev().nth(LONGEST - 1);
    let last = start.map_or(&*text, |(start, _)| &text[start..]);
    let messages: Vec<_> = Some(last)
        .filter(|last| !last.trim().is_empty())
        .map(|last| Message {
            role: "assistant",
            text: last.to_owned(),
        })
        .into_iter()
        .collect();
    let needs_input = now.pending_request_count > 0 || now.status == AgentStatus::Waiting;
    let link = DeepLink::Card(card.id);
    let said = format!(
        "Rex agent on \"{}\": {}{}, {} message(s).{trouble} {}",
        card.title,
        now.status.as_str(),
        if needs_input { ", needs input" } else { "" },
        messages.len(),
        link.markdown()
    );
    let says = AgentSays {
        card: card.title.clone(),
        card_link: link.to_string(),
        thread_id: agent.thread_id.to_string(),
        runtime: Some(RuntimeKind::Rex),
        status: now.status.as_str(),
        needs_input,
        idle_reason: None,
        branch: agent.branch.clone(),
        t3_link: None,
        pull_requests: agent.pull_requests.iter().map(pull_info).collect(),
        messages,
        pending_questions: Vec::new(),
        other_requests: Vec::new(),
    };
    Answer::Fenced(said, says)
}

impl Tool for ReadAgent {
    type Args = ReadArgs;
    type Output = AgentSays;

    fn run(args: ReadArgs, ask: &Ask<'_>) -> Result<Answer<AgentSays>, ToolError> {
        let (card, agent) = ask.card_agent(args.card.as_deref(), args.board.as_deref())?;
        let count = args.messages.unwrap_or(10).clamp(1, 50);
        let count = usize::try_from(count).unwrap_or(1);
        Ok(match agent.effective_runtime() {
            RuntimeKind::T3 => ask.read_in_t3(card, agent, count)?,
            // A pane has one text and no messages.
            RuntimeKind::Rex => ask.read_in_rex(card, agent)?,
        })
    }
}

pub(super) struct AnswerAgent;

#[derive(Deserialize)]
pub(super) struct AnswerArgs {
    card: Option<String>,
    board: Option<String>,
    answers: Option<BTreeMap<String, Given>>,
}

/// One answer, or several to a question that takes them.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "each of `answers` must be a text or a list of texts"
)]
enum Given {
    One(String),
    Many(Vec<String>),
}

impl Given {
    fn values(&self) -> Vec<String> {
        let all = match self {
            Self::One(text) => std::slice::from_ref(text),
            Self::Many(all) => all,
        };
        let all = all.iter().map(|text| text.trim());
        all.filter(|text| !text.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

#[derive(Serialize)]
pub(super) struct Answered {
    card: String,
    request_id: String,
    answers: for_mcp::Answers,
}

/// The answers to `asked` as T3 takes them.
fn answers(
    asked: &Questions,
    given: &BTreeMap<String, Given>,
    ask: &Ask<'_>,
) -> Result<for_mcp::Answers, Refusal> {
    let answer = |question: &for_mcp::Question| {
        let values = given.get(&question.id).map(Given::values);
        let values = values.filter(|values| !values.is_empty());
        let values = values.ok_or_else(|| Refusal::Unanswered {
            id: question.id.clone(),
            question: ask.quote(&question.text),
        })?;
        let answer = if question.multi_select {
            for_mcp::Answer::Many(values)
        } else {
            for_mcp::Answer::One(values.join(", "))
        };
        Ok((question.id.clone(), answer))
    };
    asked.questions.iter().map(answer).collect()
}

/// The one request whose questions `given` answers.
fn wanted<'r>(
    requests: &'r [PendingRequest],
    given: &BTreeMap<String, Given>,
    card: &Card,
    ask: &Ask<'_>,
) -> Result<(&'r PendingRequest, &'r Questions), Refusal> {
    let link = DeepLink::Card(card.id).markdown();
    if questions(requests).next().is_none() {
        let title = card.title.clone();
        return Err(match requests.first() {
            Some(other) => Refusal::NotAQuestion {
                title,
                what: other.kind.headline().to_lowercase(),
                asked: ask.quote(&other.title),
                link,
            },
            None => Refusal::NothingAsked(title, link),
        });
    }
    let has = |asked: &Questions, id: &String| asked.questions.iter().any(|q| q.id == *id);
    let mut all = questions(requests);
    if let Some(found) = all.find(|(_, asked)| given.keys().all(|id| has(asked, id))) {
        return Ok(found);
    }
    let known: Vec<_> = questions(requests)
        .flat_map(|(_, asked)| asked.questions.iter().map(|q| q.id.clone()))
        .collect();
    let unknown: BTreeSet<_> = given
        .keys()
        .filter(|id| !known.contains(id))
        .cloned()
        .collect();
    if unknown.is_empty() {
        return Err(Refusal::TwoRequests);
    }
    let unknown: Vec<_> = unknown.into_iter().collect();
    Err(Refusal::UnknownQuestions(
        unknown.join(", "),
        known.join(", "),
    ))
}

impl Tool for AnswerAgent {
    type Args = AnswerArgs;
    type Output = Answered;

    fn run(args: AnswerArgs, ask: &Ask<'_>) -> Result<Answer<Answered>, ToolError> {
        let (card, agent) = ask.card_agent(args.card.as_deref(), args.board.as_deref())?;
        if matches!(ask.guard.caller.who, Who::Minion { .. }) {
            return Err(Refusal::MinionAnswers.into());
        }
        if agent.effective_runtime() == RuntimeKind::Rex {
            return Err(Refusal::AnswerInRex.into());
        }
        let given = args.answers.filter(|answers| !answers.is_empty());
        let given = given.ok_or(Refusal::NoAnswers)?;
        let thread: &ThreadId = &agent.thread_id;
        let requests = ask.engine.ports().lookups.requests(thread);
        let requests = requests.map_err(|_| Refusal::UnreadQuestions)?;
        let (request, asked) = wanted(&requests, &given, card, ask)?;
        let answers = answers(asked, &given, ask)?;
        let desk = ask.desk()?;
        let response = Response::Answers(answers.clone());
        let sent = desk.tools.out.answer(thread, request, &response);
        let sent = sent.map_err(|why| Refusal::NotAnswered(ask.why(&why)))?;
        let summary: Vec<_> = asked
            .questions
            .iter()
            .map(|question| {
                let answer = match answers.get(&question.id) {
                    Some(for_mcp::Answer::One(text)) => text.clone(),
                    Some(for_mcp::Answer::Many(all)) => all.join(", "),
                    None => String::new(),
                };
                format!("{} → {answer}", question.text)
            })
            .collect();
        let summary = ask.quote(&summary.join("; "));
        let (title, link) = (&card.title, DeepLink::Card(card.id).markdown());
        let said = match sent {
            outbound::Answer::Done(()) => format!(
                "Sent the user's answer to the agent on \"{title}\": {summary}. It carries on from here. {link}"
            ),
            outbound::Answer::DryRun => {
                let would = format!(
                    "the user's answer would have been sent to the agent on \"{title}\" ({summary})"
                );
                format!("{} {link}", dry_run(&would))
            }
        };
        let answered = Answered {
            card: card.id.to_string(),
            request_id: asked.request.to_string(),
            answers,
        };
        Ok(Answer::Fenced(said, answered))
    }
}
