//! The ways a T3 thread stops and waits on the user (an approval, a question, a secret, a link), and the user's answers.

use std::collections::{BTreeSet, HashSet};

use clawban_domain::ids::{ThreadId, TranscriptItemId};
use clawban_domain::secrets::Redacted;
use url::Url;

use super::command::{Answer, Answers, RequestId};
use super::db::requests::RequestRow;
use super::json::{Document, Object};
use super::server::ServerError;

pub use clawban_domain::card::agent::RequestKind;

/// Longest title a card shows.
const LONGEST_TITLE: usize = 200;

/// One way to answer an approval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalOption {
    /// T3's word: accept, acceptForSession, acceptAlways, decline or cancel.
    pub decision: String,
    pub label: String,
    pub warning: Option<String>,
}

impl ApprovalOption {
    fn new(decision: &str, label: &str) -> Self {
        Self {
            decision: decision.to_owned(),
            label: label.to_owned(),
            warning: None,
        }
    }

    pub fn declines(&self) -> bool {
        matches!(self.decision.as_str(), "decline" | "cancel")
    }
}

/// A command or tool call that waits for the user's OK.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    pub request: RequestId,
    /// T3's word: command, file-read, file-change, mcp-elicitation or permission.
    pub about: String,
    /// The command, or what the tool wants to do.
    pub prompt: String,
    /// Why it couldn't be approved without asking.
    pub reason: Option<String>,
    /// Those that accept first.
    pub options: Vec<ApprovalOption>,
}

impl Approval {
    fn read(payload: Object<'_>) -> Option<Self> {
        let request = payload.text("requestId").filter(|id| !id.is_empty())?;
        let mut options: Vec<_> = payload
            .objects("options")
            .filter_map(|option| {
                let decision = option.text("decision").filter(|d| !d.is_empty())?;
                Some(ApprovalOption {
                    decision: decision.to_owned(),
                    label: option.trimmed("label").unwrap_or(decision).to_owned(),
                    warning: option.trimmed("warning").map(str::to_owned),
                })
            })
            .collect();
        options.sort_by_key(ApprovalOption::declines);
        if options.is_empty() {
            options = vec![
                ApprovalOption::new("accept", "Approve"),
                ApprovalOption::new("decline", "Decline"),
            ];
        }
        Some(Self {
            request: RequestId::new(request),
            about: payload.text("requestKind").unwrap_or("command").to_owned(),
            prompt: payload.trimmed("prompt").unwrap_or_default().to_owned(),
            reason: payload.trimmed("reason").map(str::to_owned),
            options,
        })
    }

    /// "Run this command?" and so on.
    pub fn question(&self) -> &'static str {
        match self.about.as_str() {
            "command" => "Run this command?",
            "file-change" => "Make this change?",
            "file-read" => "Read this file?",
            "mcp-elicitation" => "Answer this tool's request?",
            "permission" => "Grant this permission?",
            _ => "Allow this?",
        }
    }
}

/// One answer the agent suggests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionOption {
    pub label: String,
    /// Says more than the label.
    pub detail: Option<String>,
}

/// One question of a [`Questions`] form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// Its answer goes under this key.
    pub id: String,
    pub text: String,
    pub options: Vec<QuestionOption>,
    /// It takes several answers.
    pub multi_select: bool,
}

/// Questions an agent asked and is blocked on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Questions {
    pub request: RequestId,
    pub questions: Vec<Question>,
}

impl Questions {
    /// `None` when an answer would need something `payload` lacks; then only T3 can take it.
    fn read(payload: Object<'_>) -> Option<Self> {
        let request = payload.text("requestId").filter(|id| !id.is_empty())?;
        let question = |question: Object<'_>| {
            let options = question.objects("options").filter_map(|option| {
                let label = option.text("label")?;
                // T3 fills in a missing description with the label.
                let detail = option.trimmed("description").filter(|d| *d != label);
                Some(QuestionOption {
                    label: label.to_owned(),
                    detail: detail.map(str::to_owned),
                })
            });
            Some(Question {
                id: question.owned("id")?,
                text: question.owned("question")?,
                options: options.collect(),
                multi_select: question.flag("multiSelect") == Some(true),
            })
        };
        let questions: Option<Vec<_>> = payload.objects("questions").map(question).collect();
        Some(Self {
            request: RequestId::new(request),
            questions: questions.filter(|all| !all.is_empty())?,
        })
    }

    /// The answers as a message: each question with what was picked or typed, in the order asked.
    fn as_message(&self, answers: &Answers) -> String {
        let answered = self.questions.iter().filter_map(|question| {
            let answer = match answers.get(&question.id)? {
                Answer::One(text) => text.clone(),
                Answer::Many(texts) => texts.join(", "),
            };
            Some((&question.text, answer))
        });
        let answered: Vec<_> = answered.collect();
        if let ([_], [(question, answer)]) = (&self.questions[..], &answered[..]) {
            return format!("My answer to your question \"{question}\": {answer}");
        }
        let lines: Vec<_> = answered
            .iter()
            .map(|(question, answer)| format!("Q: {question}\nA: {answer}"))
            .collect();
        format!("My answers to your questions:\n\n{}", lines.join("\n\n"))
    }
}

/// A secret the agent asked for. T3 writes the answer to a file for the agent; Clawban never keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretPrompt {
    pub label: String,
    pub reason: String,
    pub placeholder: Option<String>,
    /// The web page where the user gets it.
    pub url: Option<Url>,
}

/// `raw` as a web address; anything else isn't safe to open.
pub fn web_page(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    let has_host = url.host_str().is_some_and(|host| !host.is_empty());
    (matches!(url.scheme(), "http" | "https") && has_host).then_some(url)
}

/// What the user fills in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    Approval(Approval),
    Questions(Questions),
    Secret(SecretPrompt),
    /// Only T3 can take the answer: a link request, or one that lacks what an answer needs.
    InT3,
}

/// A request a thread is blocked on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingRequest {
    /// The turn item that holds it.
    pub id: TranscriptItemId,
    pub kind: RequestKind,
    /// One line for the card, such as `Approve: rm -rf build`.
    pub title: String,
    pub form: Form,
}

/// The kind of request a turn item of type `kind` holds.
pub(super) fn request_kind(kind: &str) -> Option<RequestKind> {
    Some(match kind {
        "approval_request" => RequestKind::Approval,
        "user_input_request" => RequestKind::Question,
        "secret_request" => RequestKind::Secret,
        "link_request" => RequestKind::Link,
        _ => return None,
    })
}

impl PendingRequest {
    /// The request in `row`, if it still waits on the user.
    pub(super) fn open(row: &RequestRow) -> Option<Self> {
        let payload = Document::parse(&row.payload)?;
        let payload = payload.root();
        let is_pending = |key| payload.text(key).is_none_or(|status| status == "pending");
        let is_open = matches!(row.status.as_str(), "waiting" | "pending")
            && is_pending("secretStatus")
            && is_pending("linkStatus");
        if !is_open {
            return None;
        }
        Some(Self::read(
            request_kind(&row.kind)?,
            row.id.clone(),
            payload,
        ))
    }

    pub(super) fn read(kind: RequestKind, id: TranscriptItemId, payload: Object<'_>) -> Self {
        let named = payload.trimmed("title");
        let (title, form) = match kind {
            RequestKind::Approval => {
                let what = first_line(payload.trimmed("prompt").unwrap_or_default(), 120);
                let title = if what.is_empty() {
                    "Approval needed".to_owned()
                } else {
                    format!("Approve: {what}")
                };
                let form = Approval::read(payload).map_or(Form::InT3, Form::Approval);
                (named.map_or(title, str::to_owned), form)
            }
            RequestKind::Question => {
                let first = payload.objects("questions").next();
                let asked = first.and_then(|question| {
                    let keys = ["header", "question", "id"];
                    keys.iter().find_map(|key| question.trimmed(key))
                });
                let title = match (named, asked) {
                    (Some(named), _) => named.to_owned(),
                    (None, Some(asked)) => first_line(asked, 160),
                    (None, None) => "Question for you".to_owned(),
                };
                let form = Questions::read(payload).map_or(Form::InT3, Form::Questions);
                (title, form)
            }
            RequestKind::Secret => {
                let label = payload.trimmed("label").or(named).unwrap_or("Secret");
                let form = Form::Secret(SecretPrompt {
                    label: label.to_owned(),
                    reason: payload.text("reason").unwrap_or_default().to_owned(),
                    placeholder: payload.trimmed("placeholder").map(str::to_owned),
                    url: payload.text("url").and_then(web_page),
                });
                (first_line(named.unwrap_or(label), 160), form)
            }
            RequestKind::Link => {
                let what = payload.trimmed("label").or_else(|| payload.trimmed("url"));
                let title = match (named, what, payload.trimmed("reason")) {
                    (Some(named), ..) => named.to_owned(),
                    (_, Some(what), _) => format!("Link: {what}"),
                    (.., Some(reason)) => first_line(reason, 160),
                    _ => "Link needed".to_owned(),
                };
                (title, Form::InT3)
            }
        };
        Self {
            id,
            kind,
            title,
            form,
        }
    }

    /// Clawban can take the answer; otherwise the user has to go to T3.
    pub fn can_answer_here(&self) -> bool {
        self.form != Form::InT3
    }
}

/// The first line that isn't empty, cut after `limit` characters. "…" says there is more.
fn first_line(text: &str, limit: usize) -> String {
    let line = text.lines().find(|line| !line.is_empty()).unwrap_or("");
    if line.chars().count() <= limit && !text.contains(['\n', '\r']) {
        return line.to_owned();
    }
    let cut: String = line.chars().take(limit).collect();
    format!("{}…", cut.trim())
}

/// What a card says about a thread's open requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub count: usize,
    /// The newest one's title.
    pub title: String,
    pub kind: RequestKind,
}

impl Waiting {
    /// `requests` oldest first. `None` when there are none.
    pub fn of(requests: &[PendingRequest]) -> Option<Self> {
        let newest = requests.last()?;
        Some(Self {
            count: requests.len(),
            title: newest.title.chars().take(LONGEST_TITLE).collect(),
            kind: newest.kind,
        })
    }
}

/// What the user picked or typed so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// Positions in the question's options.
    pub picked: BTreeSet<usize>,
    pub typed: String,
}

/// The user's answers while they fill in the form, one [`Entry`] per question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnswerDraft {
    questions: Vec<Question>,
    entries: Vec<Entry>,
}

impl AnswerDraft {
    pub fn new(questions: Vec<Question>) -> Self {
        Self {
            entries: vec![Entry::default(); questions.len()],
            questions,
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Picks an option, or takes it back where a question takes several. Elsewhere it replaces the answer so far, also a
    /// typed one.
    pub fn toggle(&mut self, question: usize, option: usize) {
        let (Some(asked), Some(entry)) =
            (self.questions.get(question), self.entries.get_mut(question))
        else {
            return;
        };
        if option >= asked.options.len() {
            return;
        }
        if !asked.multi_select {
            *entry = Entry {
                picked: BTreeSet::from([option]),
                typed: String::new(),
            };
        } else if !entry.picked.remove(&option) {
            entry.picked.insert(option);
        }
    }

    /// Replaces the typed text, which replaces the pick where a question takes one answer.
    pub fn type_text(&mut self, question: usize, text: impl Into<String>) {
        let (Some(asked), Some(entry)) =
            (self.questions.get(question), self.entries.get_mut(question))
        else {
            return;
        };
        entry.typed = text.into();
        if !asked.multi_select && !entry.typed.trim().is_empty() {
            entry.picked.clear();
        }
    }

    /// The answers so far. A question without one is left out.
    pub fn answers(&self) -> Answers {
        let answer = |(question, entry): (&Question, &Entry)| {
            let picked = entry.picked.iter().filter_map(|i| question.options.get(*i));
            let typed = Some(entry.typed.trim()).filter(|text| !text.is_empty());
            let mut texts = picked.map(|option| option.label.as_str()).chain(typed);
            let answer = if question.multi_select {
                let all: Vec<_> = texts.map(str::to_owned).collect();
                (!all.is_empty()).then_some(Answer::Many(all))?
            } else {
                Answer::One(texts.next()?.to_owned())
            };
            Some((question.id.clone(), answer))
        };
        self.questions
            .iter()
            .zip(&self.entries)
            .filter_map(answer)
            .collect()
    }

    pub fn answered_count(&self) -> usize {
        self.answers().len()
    }

    pub fn is_complete(&self) -> bool {
        self.answered_count() == self.questions.len()
    }
}

/// The user's answer to a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    Decision {
        option: ApprovalOption,
        /// For the agent; only sent when the option declines.
        feedback: Option<String>,
    },
    Answers(Answers),
    /// The secret, or `None` to decline.
    Secret(Option<Redacted<String>>),
}

/// Takes answers to T3.
pub trait Responder {
    fn decide(
        &self,
        thread: &ThreadId,
        request: &RequestId,
        decision: &str,
        feedback: Option<&str>,
    ) -> Result<(), ServerError>;

    fn answer(
        &self,
        thread: &ThreadId,
        request: &RequestId,
        answers: &Answers,
    ) -> Result<(), ServerError>;

    /// `item` is the turn item that asked. `None` declines.
    fn secret(
        &self,
        thread: &ThreadId,
        item: &TranscriptItemId,
        secret: Option<&Redacted<String>>,
    ) -> Result<(), ServerError>;

    /// Sends a plain message.
    fn message(&self, thread: &ThreadId, text: &str) -> Result<(), ServerError>;
}

/// Why an answer wasn't taken.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AnswerError {
    #[error("Enter the secret first.")]
    EmptySecret,
    #[error("This request can only be answered in T3.")]
    OnlyInT3,
    #[error(transparent)]
    Server(#[from] ServerError),
}

/// Checks that `response` fits `request` and sends it. A question whose agent session T3 has closed can't be answered any
/// more, so then the answer goes as a message, which starts a new session.
pub fn respond(
    responder: &dyn Responder,
    thread: &ThreadId,
    request: &PendingRequest,
    response: &Response,
) -> Result<(), AnswerError> {
    match (&request.form, response) {
        (Form::Approval(approval), Response::Decision { option, feedback }) => {
            let feedback = feedback.as_deref().map(str::trim);
            let feedback = feedback.filter(|text| option.declines() && !text.is_empty());
            responder.decide(thread, &approval.request, &option.decision, feedback)?;
        }
        (Form::Questions(questions), Response::Answers(answers)) => {
            match responder.answer(thread, &questions.request, answers) {
                Err(error) if error.is_session_gone() => {
                    responder.message(thread, &questions.as_message(answers))?;
                }
                sent => sent?,
            }
        }
        (Form::Secret(_), Response::Secret(secret)) => {
            // A pasted secret often ends in a line break.
            let secret = secret.as_ref().map(|s| s.expose().trim());
            if secret == Some("") {
                return Err(AnswerError::EmptySecret);
            }
            let secret = secret.map(|s| Redacted::new(s.to_owned()));
            responder.secret(thread, &request.id, secret.as_ref())?;
        }
        _ => return Err(AnswerError::OnlyInT3),
    }
    Ok(())
}

/// A thread's open requests as a view shows them. One answered here is hidden at once, while T3 may still list it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenRequests {
    shown: Vec<PendingRequest>,
    answered: HashSet<TranscriptItemId>,
}

impl OpenRequests {
    /// Oldest first.
    pub fn shown(&self) -> &[PendingRequest] {
        &self.shown
    }

    /// Takes in what T3 lists now. Whether anything changed.
    pub fn update(&mut self, listed: Vec<PendingRequest>) -> bool {
        self.answered
            .retain(|id| listed.iter().any(|r| r.id == *id));
        let mut listed = listed;
        listed.retain(|request| !self.answered.contains(&request.id));
        let changed = listed != self.shown;
        self.shown = listed;
        changed
    }

    /// The user's answer to `id` was taken.
    pub fn answered(&mut self, id: &TranscriptItemId) {
        self.answered.insert(id.clone());
        self.shown.retain(|request| request.id != *id);
    }
}

#[cfg(test)]
mod tests;
