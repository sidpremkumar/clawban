//! The forms themselves.

use std::rc::Rc;

use rune::{El, Icon, ScrollSpec, Tx, col, el, icon, row};

use super::state::{Approval, FormReply, Question, Request, RequestForm, SecretPrompt, Sent};
use crate::chat::RequestKind;
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use crate::ui::{Button, Field, icons};

type Find<S> = Rc<dyn for<'s> Fn(&'s mut S) -> Option<&'s mut RequestForm>>;
type Reply<S> = Rc<dyn Fn(&mut S, FormReply, &mut Tx)>;
type OpenUrl<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;
type Act<S> = Rc<dyn Fn(&mut S, &mut Tx)>;

/// What a form's buttons do.
pub struct FormActions<S> {
    form: Find<S>,
    reply: Reply<S>,
    open_url: OpenUrl<S>,
    in_t3: Option<Act<S>>,
    message: Option<Act<S>>,
}

impl<S> Clone for FormActions<S> {
    fn clone(&self) -> Self {
        Self {
            form: Rc::clone(&self.form),
            reply: Rc::clone(&self.reply),
            open_url: Rc::clone(&self.open_url),
            in_t3: self.in_t3.clone(),
            message: self.message.clone(),
        }
    }
}

impl<S: 'static> FormActions<S> {
    /// `form` finds the form in the app's state, while there is one. `reply` sends the answer; the app calls
    /// [`RequestForm::finish`] when it knows how that went.
    pub fn new(
        form: impl for<'s> Fn(&'s mut S) -> Option<&'s mut RequestForm> + 'static,
        reply: impl Fn(&mut S, FormReply, &mut Tx) + 'static,
    ) -> Self {
        Self {
            form: Rc::new(form),
            reply: Rc::new(reply),
            open_url: Rc::new(|_, _, _| {}),
            in_t3: None,
            message: None,
        }
    }

    /// Opens the page a secret comes from.
    pub fn on_open_url(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.open_url = Rc::new(f);
        self
    }

    /// Opens the thread in T3 Code, to answer there.
    pub fn on_open_in_t3(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.in_t3 = Some(Rc::new(f));
        self
    }

    /// Sets the form aside for the composer.
    pub fn on_write_message(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.message = Some(Rc::new(f));
        self
    }

    fn sends(&self, what: Sent) -> impl Fn(&mut S, &mut Tx) + 'static {
        let (form, reply) = (Rc::clone(&self.form), Rc::clone(&self.reply));
        move |s, tx| {
            if let Some(answer) = form(s).and_then(|form| form.send(what)) {
                reply(s, answer, tx);
            }
        }
    }
}

/// The form for one request, no taller than `max_height` where it can be long.
pub fn request_form<S: 'static>(
    theme: &Theme,
    form: &RequestForm,
    actions: &FormActions<S>,
    max_height: f32,
) -> El {
    let p = &theme.p;
    let view = View {
        theme,
        form,
        actions,
    };
    let body = match &form.request {
        Request::Questions(questions) => view.questions(questions, max_height),
        Request::Approval(approval) => view.approval(approval, max_height),
        Request::Secret(prompt) => view.secret(prompt),
        Request::OnlyInT3 { kind, title } => view.only_in_t3(*kind, title),
    };
    let line = el().w_full().h(1.0).fill(p.amber.faded(0.55)).a11y_hidden();
    col()
        .role("form")
        .label(format!("The {} waits for you", form.who))
        .w_full()
        .fill(p.amber.faded(if p.dark { 0.08 } else { 0.06 }))
        .child(line)
        .child(body.w_full().gap(8.0).padding(10.0))
}

struct View<'a, S> {
    theme: &'a Theme,
    form: &'a RequestForm,
    actions: &'a FormActions<S>,
}

impl<S: 'static> View<'_, S> {
    fn heading(&self, kind: RequestKind, words: String) -> El {
        let ink = self.theme.p.amber_text;
        self.line(
            kind.icon(),
            self.theme.strong(words, TypeRole::Meta, ink).wrap(),
            ink,
        )
    }

    fn line(&self, which: &'static Icon, words: El, ink: ThemeColor) -> El {
        let glyph = icon(which, self.theme.t.icon_size(TypeRole::Meta)).color(ink.color());
        row()
            .items_start()
            .gap(6.0)
            .child(glyph.shrink_by(0.0).a11y_hidden())
            .child(words.min_w(0.0))
    }

    fn wrapped(&self, words: &str, role: TypeRole, ink: ThemeColor) -> El {
        self.theme.text(words, role, ink).wrap().selectable(true)
    }

    fn question_text(&self, words: &str) -> El {
        let style = self.theme.t.font_weight(TypeRole::Body, MEDIUM);
        self.theme
            .styled(words, style, self.theme.p.text)
            .wrap()
            .selectable(true)
    }

    fn error(&self) -> Option<El> {
        let ink = self.theme.p.red_text;
        self.form.error().map(|error| {
            let words = self.wrapped(error, TypeRole::Meta, ink);
            self.line(&icons::WARNING_FILL, words, ink).role("alert")
        })
    }

    /// The way out on the left and the decision on the right, on two lines where one is too short.
    fn footer(&self, in_t3: &str, buttons: impl IntoIterator<Item = Button>) -> El {
        let theme = self.theme;
        let open = self.actions.in_t3.clone().map(|open| {
            Button::secondary(in_t3)
                .leading(&icons::OPEN_OUT)
                .on_press(move |s: &mut S, tx: &mut Tx| open(s, tx))
                .build(theme)
        });
        let has_composer = !matches!(
            self.form.request,
            Request::Secret(_) | Request::OnlyInT3 { .. }
        );
        let message = self
            .actions
            .message
            .clone()
            .filter(|_| has_composer)
            .map(|write| {
                let words = theme.text("Write a message instead", TypeRole::Meta, theme.p.text_dim);
                let button = el()
                    .role("button")
                    .radius(radius::SM)
                    .hover_group()
                    .focusable(true)
                    .press_on_return()
                    .help("Show the message box. Messages wait until this is answered.")
                    .on_press(move |s: &mut S, tx: &mut Tx| write(s, tx))
                    .child(words.group_color(theme.p.text.color()));
                theme.ring(button).shrink_by(0.0)
            });
        let buttons = buttons.into_iter().map(|button| button.build(theme));
        row()
            .w_full()
            .flex_wrap()
            .center_y()
            .gap(8.0)
            .children(open)
            .children(message)
            .child(row().grow(1.0).justify_end().gap(6.0).children(buttons))
    }

    fn questions(&self, questions: &[Question], max_height: f32) -> El {
        let (theme, form) = (self.theme, self.form);
        let heading = self.heading(
            RequestKind::Question,
            format!("The {} needs your answer to continue", form.who),
        );
        let count = (questions.len() > 1).then(|| {
            let words = format!("{} of {} answered", form.answered(), questions.len());
            theme
                .text(words, TypeRole::Mono, theme.p.text_dim)
                .shrink_by(0.0)
        });
        let all = questions
            .iter()
            .enumerate()
            .map(|(at, each)| self.question(at, each));
        let send = Button::primary(match (form.is_sending(), form.connected) {
            (true, _) => "Sending…",
            (_, true) => "Send answer",
            (_, false) => "Connect to T3 and send",
        });
        let complete = form.answered() == questions.len();
        let send = send
            .key("form-send")
            .tint(theme.p.amber)
            .busy(form.is_sending())
            .disabled(!complete)
            .help(if complete {
                format!("Send your answer to the {}", form.who)
            } else {
                "Answer every question first".to_owned()
            })
            .on_press(self.actions.sends(Sent::Answers));
        col()
            .child(row().gap(6.0).child(heading.grow(1.0)).children(count))
            .child(
                col()
                    .key("form-questions")
                    .w_full()
                    .gap(14.0)
                    .max_h(max_height)
                    .scroll(ScrollSpec::default())
                    .children(all),
            )
            .children(self.error())
            .child(self.footer("Answer in T3", [send]))
    }

    fn question(&self, at: usize, question: &Question) -> El {
        let (theme, p) = (self.theme, &self.theme.p);
        let several = question.multi_select;
        let options = (0..question.options.len()).map(|option| self.option(at, option, question));
        let options = (!question.options.is_empty()).then(|| {
            col()
                .role(if several { "group" } else { "radiogroup" })
                .label(question.text.clone())
                .gap(5.0)
                .children(options)
        });
        let form = Rc::clone(&self.actions.form);
        let own = Field::new(
            format!("Your answer: {}", question.text),
            &self.form.fields[at],
        )
        .key(format!("form-answer-{at}"))
        .placeholder(if options.is_none() {
            "Type your answer"
        } else {
            "Or type your own answer"
        })
        .lines(1, 5)
        .fill(p.card)
        .disabled(self.form.is_sending())
        .on_optional_edit(move |s: &mut S| form(s)?.fields.get_mut(at))
        .on_submit(self.actions.sends(Sent::Answers));
        let any = several.then(|| theme.text("Pick any that apply", TypeRole::Meta, p.text_dim));
        col()
            .gap(5.0)
            .shrink_by(0.0)
            .child(self.question_text(&question.text))
            .children(any)
            .children(options)
            .child(own.build(theme))
    }

    fn option(&self, at: usize, index: usize, question: &Question) -> El {
        let (theme, p) = (self.theme, &self.theme.p);
        let option = &question.options[index];
        let picked = self.form.is_picked(at, index);
        let mark = match (question.multi_select, picked) {
            (true, true) => &icons::CHECK_SQUARE_FILL,
            (true, false) => &icons::SQUARE,
            (false, true) => &icons::CIRCLE_DOT,
            (false, false) => &icons::CIRCLE,
        };
        let ink = if picked { p.amber_text } else { p.text_dim };
        let style = theme.t.font_weight(TypeRole::Body, MEDIUM);
        let words = col()
            .gap(1.0)
            .min_w(0.0)
            .child(theme.styled(&*option.label, style, p.text).wrap())
            .children(
                option
                    .detail
                    .as_deref()
                    .map(|detail| theme.text(detail, TypeRole::Meta, p.text_dim).wrap()),
            );
        let (fill, border) = if picked {
            (
                p.amber.faded(if p.dark { 0.14 } else { 0.10 }),
                p.amber.faded(0.75),
            )
        } else {
            (p.card.color(), p.hairline_strong.color())
        };
        let form = Rc::clone(&self.actions.form);
        let mut row = row()
            .key(format!("form-option-{at}-{index}"))
            .role(if question.multi_select {
                "checkbox"
            } else {
                "radio"
            })
            .label(option.label.clone())
            .checked(picked)
            .items_start()
            .gap(7.0)
            .px(8.0)
            .py(6.0)
            .radius(radius::MD)
            .fill(fill)
            .border(1.0, border)
            .child(
                icon(mark, theme.t.icon_size(TypeRole::Body))
                    .color(ink.color())
                    .shrink_by(0.0)
                    .a11y_hidden(),
            )
            .child(words);
        if let Some(detail) = &option.detail {
            row = row.description(detail.clone());
        }
        if self.form.is_sending() {
            return row.disabled(true).opacity(0.6);
        }
        let row = row
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut S, _: &mut Tx| {
                if let Some(form) = form(s) {
                    form.pick(at, index);
                }
            });
        theme.ring(row)
    }

    fn approval(&self, approval: &Approval, max_height: f32) -> El {
        let (theme, p, form) = (self.theme, &self.theme.p, self.form);
        let prompt = (!approval.prompt.is_empty()).then(|| {
            let words = theme
                .text(&*approval.prompt, TypeRole::Mono, p.text)
                .wrap()
                .selectable(true);
            col()
                .key("form-prompt")
                .w_full()
                .max_h((max_height * 0.6).clamp(60.0, 220.0))
                .scroll(ScrollSpec::default())
                .padding(8.0)
                .radius(radius::MD)
                .fill(p.card.color())
                .border(1.0, p.hairline_strong.color())
                .child(words)
        });
        let note = approval
            .options
            .iter()
            .any(|option| option.declines)
            .then(|| {
                let find = Rc::clone(&self.actions.form);
                Field::new("Why not", &form.fields[0])
                    .key("form-note")
                    .placeholder("Why not? (optional, sent with Decline)")
                    .lines(1, 3)
                    .padding(8.0, 5.0)
                    .fill(p.card)
                    .disabled(form.is_sending())
                    .on_optional_edit(move |s: &mut S| find(s)?.fields.first_mut())
                    .build(theme)
            });
        // Those that decline first, and the main approval last, where macOS puts the default button.
        let options = || approval.options.iter().enumerate();
        let approves = options().rev().filter(|(_, option)| !option.declines);
        let main = options()
            .find(|(_, option)| !option.declines)
            .map(|(at, _)| at);
        let shown = options()
            .filter(|(_, option)| option.declines)
            .chain(approves);
        let buttons = shown.map(|(at, option)| {
            let help = option
                .warning
                .clone()
                .unwrap_or_else(|| match option.declines {
                    true => format!("Tell the {} not to do it", form.who),
                    false => format!("Let the {} go ahead", form.who),
                });
            let button = match (Some(at) == main, option.declines) {
                (true, _) => Button::primary(&*option.label).tint(p.amber),
                (_, true) => Button::secondary(&*option.label),
                (_, false) => Button::secondary(&*option.label).tint(p.amber_text),
            };
            button
                .key(format!("form-decision-{at}"))
                .help(help)
                .busy(form.is_sending_with(Sent::Option(at)))
                .disabled(form.is_sending())
                .on_press(self.actions.sends(Sent::Option(at)))
        });
        let heading = format!("The {} needs your approval to continue", form.who);
        col()
            .child(self.heading(RequestKind::Approval, heading))
            .child(self.question_text(&approval.question))
            .children(prompt)
            .children(
                approval
                    .reason
                    .as_deref()
                    .map(|reason| self.wrapped(reason, TypeRole::Meta, p.text_dim)),
            )
            .children(note)
            .children(self.error())
            .child(self.footer("Open in T3", buttons))
    }

    fn secret(&self, prompt: &SecretPrompt) -> El {
        let (theme, p, form) = (self.theme, &self.theme.p, self.form);
        let page = prompt.url.as_ref().map(|url| {
            let host = url::Url::parse(url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned));
            let words = format!("Get it at {}", host.as_deref().unwrap_or(url));
            let (open, address) = (Rc::clone(&self.actions.open_url), url.clone());
            let link = self
                .line(
                    &icons::OPEN_OUT,
                    theme.text(words, TypeRole::Meta, p.accent),
                    p.accent,
                )
                .self_start()
                .role("link")
                .radius(radius::SM)
                .focusable(true)
                .press_on_return()
                .help(url.clone())
                .on_press(move |s: &mut S, tx: &mut Tx| open(s, &address, tx));
            theme.ring(link)
        });
        let find = Rc::clone(&self.actions.form);
        let field = Field::new(&*prompt.label, &form.fields[0])
            .key("form-secret")
            .placeholder(prompt.placeholder.as_deref().unwrap_or("Paste the secret"))
            .secure()
            .fill(p.card)
            .disabled(form.is_sending())
            .on_optional_edit(move |s: &mut S| find(s)?.fields.first_mut())
            .on_submit(self.actions.sends(Sent::Secret { save: true }));
        let kept = format!(
            "Goes straight to T3, which saves it to a private file for the {}. Clawban doesn't keep it.",
            form.who
        );
        let button = |button: Button, save: bool| {
            let what = Sent::Secret { save };
            button
                .key(if save { "form-save" } else { "form-decline" })
                .busy(form.is_sending_with(what))
                .disabled(!form.can_send(what))
                .on_press(self.actions.sends(what))
        };
        let decline =
            Button::secondary("Decline").help(format!("Tell the {} you won't give it", form.who));
        let save = Button::primary(format!("Save for the {}", form.who)).tint(p.amber);
        let heading = format!("The {} needs a secret to continue", form.who);
        col()
            .child(self.heading(RequestKind::Secret, heading))
            .child(self.question_text(&prompt.label))
            .children(
                (!prompt.reason.is_empty())
                    .then(|| self.wrapped(&prompt.reason, TypeRole::Meta, p.text_dim)),
            )
            .children(page)
            .child(field.build(theme))
            .child(self.wrapped(&kept, TypeRole::Micro, p.text_faint))
            .children(self.error())
            .child(self.footer("Open in T3", [button(decline, false), button(save, true)]))
    }

    fn only_in_t3(&self, kind: RequestKind, title: &str) -> El {
        let theme = self.theme;
        let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
        let ink = theme.p.amber_text;
        let words = "This one can only be answered in T3.";
        col()
            .child(self.line(kind.icon(), theme.styled(title, style, ink).wrap(), ink))
            .child(self.wrapped(words, TypeRole::Meta, theme.p.text_dim))
            .child(self.footer("Answer in T3", []))
    }
}
