//! What a card's agent is blocked on: its questions, approvals and secrets, read from T3 Code when the user asks to answer,
//! and the answer on its way back through the engine's gate.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::bridge::{Item, WaitingAgent};
use clawban_domain::card::agent::RequestKind;
use clawban_domain::ids::{ThreadId, TranscriptItemId};
use clawban_domain::secrets::Redacted;
use clawban_engine::services::Desk;
use clawban_integrations::process::SystemRunner;
use clawban_integrations::t3::command::Answer;
use clawban_integrations::t3::db::{Database, DbError};
use clawban_integrations::t3::paths::T3Paths;
use clawban_integrations::t3::requests::{Form, PendingRequest, Response};
use clawban_kit::chat::{
    Approval, ApprovalOption, FormActions, FormReply, Question, QuestionOption, Request,
    RequestForm, RequestKind as Kind, SecretPrompt, request_form,
};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::glyph;
use clawban_kit::ui::{Button, ErrorState, LoadingState, icons};
use rune::{El, Tx, col, el, row};

use super::act::Sent;
use super::forms::{main_key, panel};
use super::queue::item_key;
use super::state::Bridge;
use crate::shell::command::Command;
use crate::shell::state::AppState;
use crate::shell::views::ring;
use crate::startup::PortsFor;

const NOT_SENT: &str = "Your answer was not sent.";
const TALLEST: f32 = 480.0;

/// An agent's requests while its form is open.
pub enum Requests {
    Reading,
    /// Oldest first.
    Read(Vec<Open>),
    Failed(String),
}

/// A request and what is filled in.
pub struct Open {
    request: PendingRequest,
    form: RequestForm,
}

impl Requests {
    /// What was read, keeping what is typed into the forms that are still there.
    fn read(before: Option<Self>, now: Vec<PendingRequest>) -> Self {
        let mut open = match before {
            Some(Self::Read(open)) => open,
            _ => Vec::new(),
        };
        let forms = now.into_iter().map(|request| {
            let at = open.iter().position(|open| open.request.id == request.id);
            let form = at.map(|at| open.swap_remove(at).form);
            let form = form.unwrap_or_else(|| RequestForm::new(shown(&request), "agent"));
            Open { request, form }
        });
        Self::Read(forms.collect())
    }
}

pub const fn kind(kind: RequestKind) -> Kind {
    match kind {
        RequestKind::Approval => Kind::Approval,
        RequestKind::Question => Kind::Question,
        RequestKind::Secret => Kind::Secret,
        RequestKind::Link => Kind::Link,
    }
}

/// A request as the kit's form shows it.
pub fn shown(request: &PendingRequest) -> Request {
    match request.form.clone() {
        Form::Approval(approval) => Request::Approval(Approval {
            question: approval.question().to_owned(),
            prompt: approval.prompt,
            reason: approval.reason,
            options: approval
                .options
                .into_iter()
                .map(|option| ApprovalOption {
                    declines: option.declines(),
                    label: option.label,
                    warning: option.warning,
                })
                .collect(),
        }),
        Form::Questions(asked) => Request::Questions(
            asked
                .questions
                .into_iter()
                .map(|question| Question {
                    text: question.text,
                    multi_select: question.multi_select,
                    options: question
                        .options
                        .into_iter()
                        .map(|option| QuestionOption {
                            label: option.label,
                            detail: option.detail,
                        })
                        .collect(),
                })
                .collect(),
        ),
        Form::Secret(secret) => Request::Secret(SecretPrompt {
            label: secret.label,
            reason: secret.reason,
            placeholder: secret.placeholder,
            url: secret.url.map(String::from),
        }),
        Form::InT3 => Request::OnlyInT3 {
            kind: kind(request.kind),
            title: request.title.clone(),
        },
    }
}

/// What was filled in, as T3 takes it. `None` when the form is for something else, which the kit rules out.
pub fn response(request: &PendingRequest, reply: FormReply) -> Option<Response> {
    Some(match (&request.form, reply) {
        (Form::Approval(approval), FormReply::Decision { option, note }) => {
            let note = note.trim();
            Response::Decision {
                option: approval.options.get(option)?.clone(),
                feedback: (!note.is_empty()).then(|| note.to_owned()),
            }
        }
        (Form::Questions(asked), FormReply::Answers(given)) => {
            let answers = asked.questions.iter().zip(given);
            let answers = answers.filter_map(|(question, mut texts)| {
                let answer = match (question.multi_select, texts.is_empty()) {
                    (_, true) => return None,
                    (true, false) => Answer::Many(texts),
                    (false, false) => Answer::One(texts.swap_remove(0)),
                };
                Some((question.id.clone(), answer))
            });
            Response::Answers(answers.collect())
        }
        (Form::Secret(_), FormReply::Secret(secret)) => Response::Secret(secret.map(Redacted::new)),
        _ => return None,
    })
}

impl AppState {
    /// Opens an agent's form, or closes it.
    fn toggle_requests(&mut self, thread: &ThreadId, tx: &mut Tx) {
        let Some(bridge) = self.bridge_mut() else {
            return;
        };
        if bridge.requests.remove(thread).is_none() {
            bridge.requests.insert(thread.clone(), Requests::Reading);
            self.read_requests(thread.clone(), tx);
        }
    }

    /// Reads the forms that are open again: one may have been answered elsewhere.
    pub(super) fn read_open_requests(&mut self, tx: &mut Tx) {
        let open = self.bridge().map(|bridge| bridge.requests.keys().cloned());
        let open: Vec<_> = open.into_iter().flatten().collect();
        for thread in open {
            self.read_requests(thread, tx);
        }
    }

    fn read_requests(&mut self, thread: ThreadId, tx: &mut Tx) {
        let clock = self.place.clock.clone();
        let is_demo = matches!(self.place.ports, PortsFor::Demo(_));
        let asked = thread.clone();
        let read = move || {
            if is_demo {
                return Ok(Vec::new());
            }
            let paths = T3Paths::of_user(SystemRunner::new().home());
            Database::new(paths.database(), clock).waiting_requests(&asked)
        };
        let done = move |app: &mut Self, read: Result<Vec<PendingRequest>, DbError>, _: &mut Tx| {
            app.got_requests(&thread, read.map_err(|why| why.to_string()));
        };
        self.in_background(read, done, tx);
    }

    pub(super) fn got_requests(
        &mut self,
        thread: &ThreadId,
        read: Result<Vec<PendingRequest>, String>,
    ) {
        let Some(bridge) = self.bridge_mut() else {
            return;
        };
        // Closed while it was read.
        let Some(before) = bridge.requests.remove(thread) else {
            return;
        };
        let now = match read {
            Ok(requests) => Requests::read(Some(before), requests),
            Err(why) => Requests::Failed(why),
        };
        bridge.requests.insert(thread.clone(), now);
    }

    fn answer_agent(
        &mut self,
        thread: &ThreadId,
        id: &TranscriptItemId,
        reply: FormReply,
        tx: &mut Tx,
    ) {
        let Some(open) = self.open_request(thread, id) else {
            return;
        };
        let request = open.request.clone();
        let Some(response) = response(&request, reply) else {
            open.form.finish(Err(NOT_SENT.to_owned()));
            return;
        };
        let to = thread.clone();
        let answer = move |desk: &Desk| desk.tools.out.answer(&to, &request, &response);
        let (thread, id) = (thread.clone(), id.clone());
        let answered = move |app: &mut Self, sent: Sent<()>, _: &mut Tx| {
            if let Some(open) = app.open_request(&thread, &id) {
                open.form.finish(match sent {
                    Sent::Done(()) => Ok(()),
                    Sent::DryRun => Err(NOT_SENT.to_owned()),
                    Sent::Failed(why) => Err(why),
                });
            }
        };
        self.act_outside("send your answer to the agent", answer, answered, tx);
    }

    fn open_request(&mut self, thread: &ThreadId, id: &TranscriptItemId) -> Option<&mut Open> {
        let bridge = self.screens.get_mut::<Bridge>()?;
        let Requests::Read(open) = bridge.requests.get_mut(thread)? else {
            return None;
        };
        open.iter_mut().find(|open| open.request.id == *id)
    }
}

pub fn view(app: &AppState, theme: &Theme, item: &Item, waiting: &WaitingAgent) -> El {
    let p = &theme.p;
    let id = item.id();
    let icon = waiting
        .kind
        .map_or(&icons::HAND_RAISED, |each| kind(each).icon());
    let what = waiting.kind.map_or("Waiting for you", |k| k.headline());
    let card = waiting.card_id;
    let title = ring(theme, row())
        .key(format!("card-{}", item_key(&id)))
        .role("button")
        .label(waiting.card_label.clone())
        .help("Show the card")
        .focusable(true)
        .press_on_return()
        .self_start()
        .max_w_full()
        .radius(radius::SM)
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.run(Command::OpenCard(card), tx))
        .child(
            theme
                .styled(
                    &waiting.card_label,
                    theme.t.font_weight(TypeRole::Body, SEMIBOLD),
                    p.text,
                )
                .truncate(),
        );
    let asks = theme
        .text(
            format!("{what} · {}", waiting.title),
            TypeRole::Meta,
            p.text_dim,
        )
        .wrap()
        .max_lines(2);
    let requests = app
        .bridge()
        .and_then(|bridge| bridge.requests.get(&waiting.thread_id));
    let button = match waiting.runtime {
        RuntimeKind::Rex => Button::primary("Open in Rex")
            .tint(p.amber)
            .disabled(waiting.rex.is_none())
            .help("Open waiting agent in Rex")
            .on_press(move |app: &mut AppState, tx| app.run(Command::OpenAgentApp(card), tx)),
        RuntimeKind::T3 => {
            let thread = waiting.thread_id.clone();
            let button = if requests.is_some() {
                Button::secondary("Hide")
            } else {
                Button::primary("Answer").tint(p.amber)
            };
            button.on_press(move |app: &mut AppState, tx| app.toggle_requests(&thread, tx))
        }
    };
    let head = row()
        .w_full()
        .items_start()
        .gap(6.0)
        .child(
            glyph(theme, icon, TypeRole::Meta, p.amber_text)
                .shrink_by(0.0)
                .pt(2.0),
        )
        .child(col().grow(1.0).min_w(0.0).gap(2.0).child(title).child(asks))
        .child(button.key(main_key(&id)).build(theme));
    let is_t3 = waiting.runtime == RuntimeKind::T3;
    let forms = requests.filter(|_| is_t3);
    panel(
        p.amber.faded(if p.dark { 0.05 } else { 0.04 }),
        p.amber.faded(0.35),
    )
    .gap(8.0)
    .padding(10.0)
    .child(head)
    .children(forms.map(|requests| shown_requests(theme, waiting, requests)))
}

fn shown_requests(theme: &Theme, waiting: &WaitingAgent, requests: &Requests) -> El {
    let p = &theme.p;
    let thread = &waiting.thread_id;
    match requests {
        Requests::Reading => {
            LoadingState::Spinner("Reading what the agent asked…".into()).build(theme)
        }
        Requests::Failed(why) => {
            let again = thread.clone();
            ErrorState::new("Can't read what the agent asked")
                .reason(why)
                .retry(
                    Button::secondary("Try Again").on_press(move |app: &mut AppState, tx| {
                        app.read_requests(again.clone(), tx);
                    }),
                )
                .build(theme)
        }
        Requests::Read(forms) if forms.is_empty() => row()
            .center_y()
            .gap(6.0)
            .child(glyph(
                theme,
                &icons::CHECK_CIRCLE,
                TypeRole::Meta,
                p.text_dim,
            ))
            .child(theme.text("Nothing waiting any more", TypeRole::Meta, p.text_dim)),
        Requests::Read(forms) => col().w_full().gap(8.0).children(
            forms
                .iter()
                .map(|open| framed(theme, waiting, &open.request.id, &open.form)),
        ),
    }
}

fn framed(theme: &Theme, waiting: &WaitingAgent, id: &TranscriptItemId, form: &RequestForm) -> El {
    let card = waiting.card_id;
    let (finds, answers) = (
        (waiting.thread_id.clone(), id.clone()),
        (waiting.thread_id.clone(), id.clone()),
    );
    let actions = FormActions::new(
        move |app: &mut AppState| Some(&mut app.open_request(&finds.0, &finds.1)?.form),
        move |app: &mut AppState, reply: FormReply, tx| {
            app.answer_agent(&answers.0, &answers.1, reply, tx);
        },
    )
    .on_open_url(|app: &mut AppState, url, tx| app.open_text_link(url, tx))
    .on_open_in_t3(move |app: &mut AppState, tx| app.run(Command::OpenAgentApp(card), tx));
    el().w_full()
        .key(format!("request-{id}"))
        .clip_rounded(radius::LG)
        .border(1.0, theme.p.hairline.color())
        .child(request_form(theme, form, &actions, TALLEST))
}

#[cfg(test)]
mod tests {
    use clawban_integrations::t3::command::RequestId;
    use clawban_integrations::t3::requests as t3;

    use super::*;

    fn request(form: Form) -> PendingRequest {
        PendingRequest {
            id: TranscriptItemId::new("ask-1"),
            kind: RequestKind::Question,
            title: String::new(),
            form,
        }
    }

    #[test]
    fn answers_go_under_their_questions_and_empty_ones_are_left_out() {
        let question = |id: &str, multi_select| t3::Question {
            id: id.to_owned(),
            text: id.to_owned(),
            options: Vec::new(),
            multi_select,
        };
        let asked = request(Form::Questions(t3::Questions {
            request: RequestId::new("request-1"),
            questions: vec![
                question("style", false),
                question("sizes", true),
                question("notes", false),
            ],
        }));
        let texts = |texts: &[&str]| texts.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
        let reply = FormReply::Answers(vec![texts(&["Outdoors"]), texts(&["S", "L"]), vec![]]);
        let wanted = [
            ("style".to_owned(), Answer::One("Outdoors".to_owned())),
            ("sizes".to_owned(), Answer::Many(texts(&["S", "L"]))),
        ];
        assert_eq!(
            response(&asked, reply),
            Some(Response::Answers(wanted.into_iter().collect()))
        );
        assert_eq!(response(&asked, FormReply::Secret(None)), None);
    }
}
