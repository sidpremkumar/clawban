//! One chat: what was read of it, what is being written, and what was sent that the thread doesn't show yet.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use clawban_domain::card::agent::RequestKind;
use clawban_domain::chat::transcript::ItemKind;
use clawban_domain::ids::{CanvasId, TranscriptItemId};
use clawban_domain::secrets::Redacted;
use clawban_integrations::t3::command::{Answer, RunId};
use clawban_integrations::t3::models::ModelSelection;
use clawban_integrations::t3::requests::{Form, PendingRequest, Response};
use clawban_integrations::t3::transcript::RunState;
use clawban_integrations::t3::transcript::{file_marker, image_marker};
use clawban_kit::chat::{self as kit, FormReply, Request, RequestForm};
use clawban_kit::composer::{Attachment, Draft};
use clawban_kit::markdown::LinkIndex;
use clawban_kit::ui::DryRunNotice;

use super::recovery::Notice;
use super::source::{Batch, Facts, Lines, Read};
use super::thread::{Rows, Thread};
use super::window::{Following, Sample, Window, pin};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Loading,
    Ready,
    /// Its runtime can't find it any more.
    Missing,
    Failed(String),
}

/// A file added to a message, copied to Clawban's own folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub is_image: bool,
}

/// What became of a message that was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fate {
    Sending,
    Sent,
    /// This is a dry run.
    NotSent(DryRunNotice),
}

/// A message the thread doesn't show yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post {
    pub id: u64,
    pub text: String,
    pub files: Vec<File>,
    pub fate: Fate,
    /// It is in the thread once the user has this many messages there.
    settles_at: usize,
}

/// What the message list over the box has highlighted, and which one the user closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picker {
    pub highlight: usize,
    /// The query the highlight belongs to, by where it starts and how long it is.
    of: Option<(usize, usize)>,
    /// Escape closed the list for the query that starts here.
    closed_at: Option<usize>,
}

impl Picker {
    /// Follows what is typed. Another query starts at the first row again.
    pub fn follow(&mut self, token: Option<(usize, usize)>) {
        if self.of != token {
            self.highlight = 0;
            self.of = token;
        }
        if self.closed_at != token.map(|(start, _)| start) {
            self.closed_at = None;
        }
    }

    pub fn close(&mut self) {
        self.closed_at = self.of.map(|(start, _)| start);
    }

    pub const fn is_closed(&self) -> bool {
        self.closed_at.is_some()
    }

    pub fn step(&mut self, down: bool, rows: usize) {
        self.highlight = if down {
            (self.highlight + 1).min(rows.saturating_sub(1))
        } else {
            self.highlight.saturating_sub(1)
        };
    }
}

/// What a scroll did to a chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scrolled {
    Same,
    /// It follows its end now, or stopped.
    Turned,
    /// Earlier items are built. The row that was first stays where it is on screen.
    ShowsMore(String),
}

#[derive(Default)]
pub struct Chat {
    pub status: Status,
    pub thread: Thread,
    rows: Rows,
    pub window: Window,
    pub facts: Facts,
    pub index: LinkIndex,
    /// The canvases its board still has.
    on_board: Vec<CanvasId>,

    /// A scene shows it while it loads, so the demo doesn't fill it.
    pub is_staged: bool,

    /// Whether it follows its end.
    pub unpinned: bool,
    sample: Sample,

    pub draft: Draft,
    pub files: Vec<File>,
    /// The same, as the box shows them.
    pub attachments: Vec<Attachment>,
    pub picker: Picker,
    /// Files are held over the chat.
    pub dropping: bool,
    pub posts: Vec<Post>,
    last_post: u64,

    /// The form for the request that waits.
    pub form: Option<(TranscriptItemId, RequestForm)>,
    /// The request the user would rather write a message about.
    pub aside: Option<TranscriptItemId>,
    /// Answered here, though T3 may list it a little longer.
    answered: Option<TranscriptItemId>,
    pub notice: Option<Notice>,
    /// The model picked here, until T3 says that the thread uses it.
    pub picked_model: Option<ModelSelection>,
    pub is_changing_model: bool,
    /// Stop was pressed, and the turn is still ending.
    pub is_stopping: bool,
    /// The queued messages something is being done to.
    pub pushing: HashSet<RunId>,
}

impl Chat {
    /// What its agent runs with.
    pub fn model(&self) -> Option<&ModelSelection> {
        let facts = self.facts.model.as_ref().map(|model| &model.selection);
        self.picked_model.as_ref().or(facts)
    }

    /// Whether the demo's messages belong in it now.
    pub fn wants_demo(&self) -> bool {
        self.status == Status::Loading && !self.is_staged
    }

    pub fn rows(&self) -> &Rows {
        &self.rows
    }

    /// What a message says, as it was written.
    pub fn words_of(&self, id: &str) -> Option<&str> {
        let item = self
            .thread
            .items()
            .iter()
            .find(|item| item.id.as_str() == id)?;
        match &item.kind {
            ItemKind::Message { text, .. } => Some(text),
            _ => None,
        }
    }

    /// How many items aren't built because they are far up.
    pub fn hidden(&self) -> usize {
        self.window.start(self.thread.items())
    }

    /// Another index, or other canvases on the board: what was read from the items is out of date.
    pub fn relink(&mut self, index: LinkIndex, on_board: Vec<CanvasId>) {
        if self.index == index && self.on_board == on_board {
            return;
        }
        if self.index != index {
            self.rows.forget();
            self.index = index;
        }
        self.on_board = on_board;
        self.show();
    }

    fn show(&mut self) {
        let canvases: HashMap<_, _> = self
            .facts
            .canvases
            .iter()
            .filter(|(_, canvas)| self.on_board.contains(canvas))
            .map(|(item, canvas)| (item.clone(), canvas.clone()))
            .collect();
        let start = self.hidden();
        self.rows.show(&self.thread, start, &canvases, &self.index);
    }

    /// Takes what was read. `who` asks, in its request's form.
    pub fn heard(&mut self, read: Read, who: &str) {
        let batch = match read {
            Read::Changed(batch) => batch,
            Read::Missing => {
                self.status = Status::Missing;
                return;
            }
            Read::Failed(why) => {
                // One that was read before stays on show.
                if self.status != Status::Ready {
                    self.status = Status::Failed(why);
                }
                return;
            }
        };
        let Batch { lines, facts } = *batch;
        self.status = Status::Ready;
        let changed = match lines {
            Lines::Merge(lines) => self.thread.merge(lines),
            Lines::All(lines) => {
                self.thread.clear();
                self.thread.merge(lines);
                true
            }
        };
        let redraws = changed || self.facts.canvases != facts.canvases;
        if self.facts.model != facts.model {
            self.picked_model = None;
        }
        self.facts = facts;
        let listed = self.facts.request.as_ref().map(|request| &request.id);
        if self.answered.is_some() && self.answered.as_ref() == listed {
            self.facts.request = None;
        } else {
            self.answered = None;
        }
        if redraws {
            self.show();
        }
        self.drop_shown_posts();
        self.take_request(who);
    }

    /// A sent message goes once the thread or T3's queue has it.
    fn drop_shown_posts(&mut self) {
        let sent = self.thread.sent();
        let queue = &self.facts.queue.queued;
        self.posts.retain(|post| {
            if post.fate != Fate::Sent {
                return true;
            }
            let body = body(&post.text, &post.files);
            let is_queued = queue.iter().any(|run| {
                let text = run.text.as_deref().unwrap_or_default().trim();
                // With what rides along after it.
                !text.is_empty() && text.starts_with(body.trim())
            });
            !is_queued && sent < post.settles_at
        });
    }

    /// The agent waits for this now.
    fn take_request(&mut self, who: &str) {
        let Some(request) = &self.facts.request else {
            self.form = None;
            self.aside = None;
            return;
        };
        if self.form.as_ref().is_none_or(|(id, _)| *id != request.id) {
            let form = RequestForm::new(form_of(request), who);
            self.form = Some((request.id.clone(), form));
            self.aside = None;
        }
    }

    /// The user's answer was taken.
    pub fn request_answered(&mut self, id: TranscriptItemId) {
        if self
            .facts
            .request
            .as_ref()
            .is_some_and(|request| request.id == id)
        {
            self.facts.request = None;
            self.form = None;
        }
        self.answered = Some(id);
    }

    /// The form to show in the box's place.
    pub fn open_form(&self) -> Option<&RequestForm> {
        let (id, form) = self.form.as_ref()?;
        (self.aside.as_ref() != Some(id)).then_some(form)
    }

    pub fn is_waiting(&self) -> bool {
        self.facts.request.is_some() || self.facts.run == RunState::WaitingForInput
    }

    pub fn is_sending(&self) -> bool {
        self.posts.iter().any(|post| post.fate == Fate::Sending)
    }

    pub fn can_send(&self) -> bool {
        !self.draft.is_empty() || !self.files.is_empty()
    }

    /// Forgets what is written.
    pub fn drop_draft(&mut self) {
        self.draft.set("");
        self.attachments.clear();
        self.files.clear();
    }

    /// Takes the draft as a message on its way. Its id, and what to send.
    pub fn post(&mut self) -> (u64, String) {
        let text = self.draft.markdown().trim().to_owned();
        self.draft.set("");
        self.attachments.clear();
        let files = std::mem::take(&mut self.files);
        self.last_post += 1;
        let ahead = self
            .posts
            .iter()
            .filter(|post| matches!(post.fate, Fate::Sending | Fate::Sent));
        let settles_at = self.thread.sent() + ahead.count() + 1;
        let message = body(&text, &files);
        self.posts.push(Post {
            id: self.last_post,
            text,
            files,
            fate: Fate::Sending,
            settles_at,
        });
        self.follow_end();
        (self.last_post, message)
    }

    pub fn settle_post(&mut self, id: u64, fate: Fate) {
        if let Some(post) = self.posts.iter_mut().find(|post| post.id == id) {
            post.fate = fate;
        }
        self.drop_shown_posts();
    }

    /// Puts the words of a message that didn't go back in the box, unless something else was typed since.
    pub fn take_back(&mut self, id: u64) {
        let Some(at) = self.posts.iter().position(|post| post.id == id) else {
            return;
        };
        let post = self.posts.remove(at);
        if !self.can_send() {
            self.draft.set(&post.text);
            self.attachments = post.files.iter().map(attachment).collect();
            self.files = post.files;
        }
    }

    /// Comes on screen at its end, with only that built, wherever it was scrolled to the last time.
    pub fn enter(&mut self) {
        self.window = Window::default();
        self.sample = Sample::default();
        self.follow_end();
    }

    /// Follows the end again, with only the last items built.
    pub fn follow_end(&mut self) {
        self.unpinned = false;
        self.window.release();
        self.show();
    }

    /// The transcript was scrolled or resized. What that changes of what is shown.
    pub fn scrolled(&mut self, new: Sample) -> Scrolled {
        let old = std::mem::replace(&mut self.sample, new);
        let turn = pin(!self.unpinned, old, new);
        match turn {
            Following::Start => self.follow_end(),
            Following::Stop => {
                self.unpinned = true;
                self.window.hold(self.thread.items());
            }
            Following::Keep => {}
        }
        if new.near_top
            && !old.near_top
            && self.unpinned
            && let Some(first) = self.show_earlier()
        {
            return Scrolled::ShowsMore(first);
        }
        if turn == Following::Keep {
            Scrolled::Same
        } else {
            Scrolled::Turned
        }
    }

    /// Builds a step of earlier items. The id of the row that was first, to keep where it is on screen.
    pub fn show_earlier(&mut self) -> Option<String> {
        let first = self.rows.rows().first()?.block.id().to_owned();
        self.window.show_earlier(self.thread.items())?;
        self.unpinned = true;
        self.show();
        Some(first)
    }
}

pub fn attachment(file: &File) -> Attachment {
    Attachment {
        name: super::attachments::display_name(&file.path),
        picture: None,
        is_image: file.is_image,
    }
}

/// What the agent gets: the words, and each file by its path.
pub fn body(text: &str, files: &[File]) -> String {
    let markers = files.iter().map(|file| {
        if file.is_image {
            image_marker(&file.path)
        } else {
            file_marker(&file.path)
        }
    });
    let markers: Vec<_> = markers.collect();
    if markers.is_empty() {
        return text.to_owned();
    }
    let words = if !text.is_empty() {
        text
    } else {
        let plural = files.len() != 1;
        match (files.iter().all(|file| file.is_image), plural) {
            (true, false) => "Please look at the attached image.",
            (true, true) => "Please look at the attached images.",
            (false, false) => "Please look at the attached file.",
            (false, true) => "Please look at the attached files.",
        }
    };
    format!("{words}\n\n{}", markers.join("\n"))
}

/// What the form's reply says to T3. `None` when it doesn't fit the request.
pub fn response(request: &PendingRequest, reply: &FormReply) -> Option<Response> {
    Some(match (&request.form, reply) {
        (Form::Questions(asked), FormReply::Answers(answers)) => {
            let answers = asked
                .questions
                .iter()
                .zip(answers)
                .filter_map(|(question, said)| {
                    let answer = if question.multi_select {
                        (!said.is_empty()).then(|| Answer::Many(said.clone()))?
                    } else {
                        Answer::One(said.first()?.clone())
                    };
                    Some((question.id.clone(), answer))
                });
            Response::Answers(answers.collect())
        }
        (Form::Approval(approval), FormReply::Decision { option, note }) => Response::Decision {
            option: approval.options.get(*option)?.clone(),
            feedback: Some(note.clone()).filter(|note| !note.trim().is_empty()),
        },
        (Form::Secret(_), FormReply::Secret(secret)) => {
            Response::Secret(secret.clone().map(Redacted::new))
        }
        _ => return None,
    })
}

fn form_of(request: &PendingRequest) -> Request {
    match &request.form {
        Form::Questions(asked) => Request::Questions(
            asked
                .questions
                .iter()
                .map(|question| kit::Question {
                    text: question.text.clone(),
                    options: question
                        .options
                        .iter()
                        .map(|option| kit::QuestionOption {
                            label: option.label.clone(),
                            detail: option.detail.clone(),
                        })
                        .collect(),
                    multi_select: question.multi_select,
                })
                .collect(),
        ),
        Form::Approval(approval) => Request::Approval(kit::Approval {
            question: approval.question().to_owned(),
            prompt: approval.prompt.clone(),
            reason: approval.reason.clone(),
            options: approval
                .options
                .iter()
                .map(|option| kit::ApprovalOption {
                    label: option.label.clone(),
                    warning: option.warning.clone(),
                    declines: option.declines(),
                })
                .collect(),
        }),
        Form::Secret(secret) => Request::Secret(kit::SecretPrompt {
            label: secret.label.clone(),
            reason: secret.reason.clone(),
            placeholder: secret.placeholder.clone(),
            url: secret.url.as_ref().map(ToString::to_string),
        }),
        Form::InT3 => Request::OnlyInT3 {
            kind: super::thread::request_kind(request.kind),
            title: match request.kind {
                RequestKind::Link => "Link another environment".to_owned(),
                _ => request.title.clone(),
            },
        },
    }
}
