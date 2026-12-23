//! A request, and what the user has put in its form so far.

use std::collections::BTreeSet;
use std::fmt;

use rune::TextEdit;

use crate::chat::RequestKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionOption {
    pub label: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    pub options: Vec<QuestionOption>,
    pub multi_select: bool,
}

/// A way to answer an approval, as the agent's app lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalOption {
    pub label: String,
    pub warning: Option<String>,
    /// It says no.
    pub declines: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    /// "Run this command?"
    pub question: String,
    /// The command, or what the tool wants to do.
    pub prompt: String,
    /// Why it wasn't approved by itself.
    pub reason: Option<String>,
    pub options: Vec<ApprovalOption>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretPrompt {
    pub label: String,
    pub reason: String,
    pub placeholder: Option<String>,
    /// The page where the user gets it.
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Questions(Vec<Question>),
    Approval(Approval),
    Secret(SecretPrompt),
    /// One that only T3 Code can answer.
    OnlyInT3 {
        kind: RequestKind,
        title: String,
    },
}

/// What to send the agent.
#[derive(Clone, PartialEq, Eq)]
pub enum FormReply {
    /// For each question, what was picked and typed.
    Answers(Vec<Vec<String>>),
    /// The approval option at this place, with a note when it declines.
    Decision { option: usize, note: String },
    /// `None` declines.
    Secret(Option<String>),
}

impl fmt::Debug for FormReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Answers(answers) => f.debug_tuple("Answers").field(answers).finish(),
            Self::Decision { option, note } => f
                .debug_struct("Decision")
                .field("option", option)
                .field("note", note)
                .finish(),
            Self::Secret(None) => f.write_str("Secret(None)"),
            Self::Secret(Some(_)) => f.write_str("Secret(…)"),
        }
    }
}

/// Which button sent a form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sent {
    Answers,
    Option(usize),
    Secret { save: bool },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Ready,
    Sending(Sent),
    Failed(String),
}

pub struct RequestForm {
    pub request: Request,
    /// Who asks: "captain", "minion" or "agent".
    pub who: String,
    /// Whether an answer can be sent as things are. If not, sending it connects to T3 Code first.
    pub connected: bool,
    /// What is typed: for each question, or the note or the secret.
    pub(in crate::chat) fields: Vec<TextEdit>,
    /// The options picked for each question.
    picked: Vec<BTreeSet<usize>>,
    status: Status,
}

impl RequestForm {
    pub fn new(request: Request, who: impl Into<String>) -> Self {
        let questions = match &request {
            Request::Questions(questions) => questions.len(),
            _ => 0,
        };
        Self {
            request,
            who: who.into(),
            connected: true,
            fields: (0..questions.max(1)).map(|_| TextEdit::default()).collect(),
            picked: vec![BTreeSet::new(); questions],
            status: Status::Ready,
        }
    }

    pub fn disconnected(mut self) -> Self {
        self.connected = false;
        self
    }

    /// Whether something is typed or picked in it.
    pub fn has_draft(&self) -> bool {
        self.fields.iter().any(|edit| !edit.text.trim().is_empty())
            || self.picked.iter().any(|picked| !picked.is_empty())
    }

    fn typed(&self, field: usize) -> &str {
        self.fields.get(field).map_or("", |edit| edit.text.trim())
    }

    fn question(&self, index: usize) -> Option<&Question> {
        match &self.request {
            Request::Questions(questions) => questions.get(index),
            _ => None,
        }
    }

    /// Picks an option, or takes it back where several may be picked. A question with one answer loses what was typed.
    pub fn pick(&mut self, question: usize, option: usize) {
        let Some(several) = self.question(question).map(|each| each.multi_select) else {
            return;
        };
        let picked = &mut self.picked[question];
        if !several {
            *picked = BTreeSet::from([option]);
            self.fields[question] = TextEdit::default();
        } else if !picked.remove(&option) {
            picked.insert(option);
        }
    }

    /// Whether an option counts: in a question with one answer, what is typed takes its place.
    pub fn is_picked(&self, question: usize, option: usize) -> bool {
        let several = self
            .question(question)
            .is_some_and(|each| each.multi_select);
        (several || self.typed(question).is_empty())
            && self
                .picked
                .get(question)
                .is_some_and(|each| each.contains(&option))
    }

    fn answer(&self, index: usize) -> Vec<String> {
        let options = self.question(index).map_or(&[][..], |each| &each.options);
        let picked = options
            .iter()
            .enumerate()
            .filter(|(at, _)| self.is_picked(index, *at));
        let mut answer: Vec<String> = picked.map(|(_, option)| option.label.clone()).collect();
        let typed = self.typed(index);
        if !typed.is_empty() {
            answer.push(typed.to_owned());
        }
        answer
    }

    pub fn answered(&self) -> usize {
        (0..self.picked.len())
            .filter(|index| !self.answer(*index).is_empty())
            .count()
    }

    pub(super) fn can_send(&self, what: Sent) -> bool {
        !self.is_sending()
            && match what {
                Sent::Answers => self.answered() == self.picked.len(),
                Sent::Option(_) | Sent::Secret { save: false } => true,
                Sent::Secret { save: true } => !self.typed(0).is_empty(),
            }
    }

    /// Marks the form as being sent, and says what to send. `None` if it isn't filled in or is on its way.
    pub(super) fn send(&mut self, what: Sent) -> Option<FormReply> {
        if !self.can_send(what) {
            return None;
        }
        self.status = Status::Sending(what);
        Some(match what {
            Sent::Answers => {
                let answers = (0..self.picked.len()).map(|index| self.answer(index));
                FormReply::Answers(answers.collect())
            }
            Sent::Option(option) => {
                let declines = matches!(&self.request, Request::Approval(approval)
                    if approval.options.get(option).is_some_and(|each| each.declines));
                let note = if declines { self.typed(0) } else { "" };
                FormReply::Decision {
                    option,
                    note: note.to_owned(),
                }
            }
            Sent::Secret { save } => {
                // As it was typed: a secret may start or end with a space.
                FormReply::Secret(save.then(|| self.fields[0].text.clone()))
            }
        })
    }

    /// The app tells how sending went. A secret is gone from the form once it is sent.
    pub fn finish(&mut self, result: Result<(), String>) {
        self.status = match result {
            Ok(()) => {
                self.fields.fill_with(TextEdit::default);
                Status::Ready
            }
            Err(error) => Status::Failed(error),
        };
    }

    pub const fn is_sending(&self) -> bool {
        matches!(self.status, Status::Sending(_))
    }

    pub(super) fn is_sending_with(&self, what: Sent) -> bool {
        self.status == Status::Sending(what)
    }

    pub(super) fn error(&self) -> Option<&str> {
        match &self.status {
            Status::Failed(error) => Some(error),
            _ => None,
        }
    }
}
