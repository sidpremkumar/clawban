//! The top of the rail: search as you type, or ask Claude where something is. Both end in a jump to the section.

use clawban_domain::search::settings::SettingsAnswer;
use clawban_integrations::process::SystemRunner;
use clawban_kit::tokens::{MEDIUM, TypeRole, radius};
use clawban_kit::ui::{Button, Field, icons};
use rune::{El, TextEdit, Tx, col, el, icon, row};

use super::ask::{self, AskError};
use super::catalog::{self, Section};
use super::outside::Refused;
use super::{Shown, form, jump, state};
use crate::shell::state::AppState;
use crate::shell::views;

pub(super) const FIELD: &str = "settings-search";

#[derive(Clone, Debug)]
enum Answered {
    Found(SettingsAnswer),
    Problem(AskError),
    Refused(Refused),
}

#[derive(Debug, Default)]
pub(super) struct Finder {
    pub query: TextEdit,
    /// The question Claude is thinking about.
    asking: Option<String>,
    /// The question it answered. It is on show only while that is what is typed.
    answered: Option<(String, Answered)>,
}

impl Finder {
    fn question(&self) -> &str {
        self.query.text.trim()
    }

    fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    fn answer(&self) -> Option<&Answered> {
        let (question, answered) = self.answered.as_ref()?;
        (question == self.question()).then_some(answered)
    }

    /// Puts an answer to what is typed on show.
    pub fn answer_with(&mut self, answer: SettingsAnswer) {
        self.answered = Some((self.question().to_owned(), Answered::Found(answer)));
    }

    pub fn dry_run(&mut self) {
        let refused = Refused::dry_run("ask Claude");
        self.answered = Some((self.question().to_owned(), Answered::Refused(refused)));
    }
}

pub(super) fn view(shown: &Shown<'_>) -> El {
    let (theme, finder) = (shown.theme, &shown.state.finder);
    let p = &theme.p;
    let question = finder.question();
    let field = Field::new("Search the settings", &finder.query)
        .placeholder("Search or ask…")
        .fill(p.canvas)
        .padding(8.0, 5.0)
        .key(FIELD)
        .on_edit(|app: &mut AppState| &mut state(app).finder.query)
        .on_submit(submit);
    let clear = (!finder.query.text.is_empty()).then(|| {
        Button::icon(&icons::XMARK, "Clear")
            .key("clear-search")
            .help("Clear")
            .on_press(|app: &mut AppState, tx| {
                state(app).finder = Finder::default();
                tx.focus(FIELD, false);
            })
            .build(theme)
    });
    let ask = (!question.is_empty()).then(|| {
        let asking = finder.is_asking();
        let label = if asking {
            "Asking Claude…"
        } else {
            "Ask Claude"
        };
        Button::primary(label)
            .key("ask-claude")
            .leading(icons::named("sparkles"))
            .busy(asking)
            .help("Have Claude find the right setting (⏎)")
            .on_press(ask_claude)
            .build(theme)
    });
    let matches = Section::search(question);
    let mut rows = Vec::new();
    match finder.answer() {
        Some(Answered::Found(answer)) => {
            let note = (!answer.note.is_empty())
                .then(|| form::marked(theme, icons::named("sparkles"), &answer.note, p.text));
            rows.push(
                col()
                    .key("claudes-answer")
                    .role("status")
                    .label(answer.note.clone())
                    .w_full()
                    .gap(6.0)
                    .padding(8.0)
                    .radius(radius::MD)
                    .fill(p.column.color())
                    .border(1.0, p.hairline.color())
                    .children(note)
                    .children(results(shown, &answer.sections)),
            );
        }
        Some(Answered::Problem(why)) => {
            rows.push(form::trouble(theme, &why.to_string()));
            rows.extend(results(shown, &matches));
        }
        Some(Answered::Refused(why)) => {
            rows.push(form::refusal(theme, why));
            rows.extend(results(shown, &matches));
        }
        None if question.is_empty() => {}
        None if matches.is_empty() => {
            let words = "No direct match. Press Return or click Ask Claude.";
            rows.push(form::note(theme, words).key("no-match").role("status"));
        }
        None => rows.extend(results(shown, &matches)),
    }
    let field = el().grow(1.0).min_w(0.0).child(field.build(theme));
    col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(2.0)
                .child(field)
                .children(clear),
        )
        .children(ask)
        .children(rows)
}

fn results(shown: &Shown<'_>, sections: &[Section]) -> Option<El> {
    let theme = shown.theme;
    let p = &theme.p;
    let rows = sections.iter().map(|section| {
        let section = *section;
        let mark = icon(
            icons::named(catalog::icon(section)),
            theme.t.icon_size(TypeRole::Meta),
        );
        let title = theme.styled(
            section.title(),
            theme.t.font_weight(TypeRole::Meta, MEDIUM),
            p.text,
        );
        let face = row()
            .key(format!("find-{}", section.id()))
            .w_full()
            .center_y()
            .gap(6.0)
            .px(7.0)
            .py(5.0)
            .radius(radius::SM)
            .fill(p.ink().faded(0.05))
            .border(1.0, p.hairline.color())
            .hover_fill(p.selection_fill.color())
            .role("button")
            .label(section.title())
            .help(section.blurb())
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| jump(app, section, tx))
            .child(mark.color(p.text_dim.color()).a11y_hidden())
            .child(title.max_lines(1).truncate());
        views::ring(theme, face)
    });
    let rows: Vec<_> = rows.collect();
    (!rows.is_empty()).then(|| col().w_full().gap(2.0).children(rows))
}

/// Return goes to the best match, and asks when there is none or Claude has answered already.
fn submit(app: &mut AppState, tx: &mut Tx) {
    let finder = &state(app).finder;
    let first = Section::search(finder.question()).first().copied();
    match first.filter(|_| finder.answer().is_none()) {
        Some(section) => jump(app, section, tx),
        None => ask_claude(app, tx),
    }
}

fn ask_claude(app: &mut AppState, tx: &mut Tx) {
    let live = app.is_live();
    let finder = &mut state(app).finder;
    let question = finder.question().to_owned();
    if question.is_empty() || finder.is_asking() {
        return;
    }
    if !live {
        finder.dry_run();
        return;
    }
    finder.asking = Some(question.clone());
    let asked = state(app).ask();
    let typed = question.clone();
    let done = move |app: &mut AppState, answer: Result<SettingsAnswer, AskError>, tx: &mut Tx| {
        if !state(app).is_current(asked) || state(app).finder.asking.as_ref() != Some(&question) {
            return;
        }
        let finder = &mut state(app).finder;
        finder.asking = None;
        let is_wanted = finder.question() == question;
        let first = answer.as_ref().ok().and_then(|a| a.sections.first());
        let first = first.copied().filter(|_| is_wanted);
        let answered = answer.map_or_else(Answered::Problem, Answered::Found);
        finder.answered = Some((question, answered));
        if let Some(section) = first {
            jump(app, section, tx);
        }
    };
    app.in_background(move || ask::ask(&SystemRunner::new(), &typed), done, tx);
}
