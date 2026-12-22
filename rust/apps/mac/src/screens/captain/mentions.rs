//! The list over the message box: what an "@" can name, and the skills a "/" can run.

use std::ops::Range;

use clawban_domain::board::BoardContext;
use clawban_domain::ids::{BoardId, ThreadId};
use clawban_domain::pr::PrDetails;
use clawban_domain::search::mentions::{self, BoardMatch, CoordinatorMatch};
use clawban_engine::query::{Seen, View};
use clawban_integrations::t3::skills::{self, Skill, SkillKind, SkillSource};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{Chip, icons};
use rune::{El, ScrollSpec, Tx, col, el, icon, row};

use super::chat::Chat;
use super::chats::{FIELD, region};
use crate::shell::state::AppState;

/// Cards an "@" lists, and how many of anything else.
const CARDS: usize = 8;
const OTHERS: usize = 3;
const SKILLS: usize = 60;
/// How tall the list of skills gets, and one of its rows.
const SKILLS_HEIGHT: f32 = 232.0;

/// One thing the user can pick.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// Goes in the message in place of what was typed.
    pub text: String,
    /// "card", "mission", "PLA-12", "/review".
    pub kind: String,
    pub title: String,
    /// The card's column and its colour, or the mission's step.
    pub chip: Option<(String, Option<ThemeColor>)>,
    /// Where it is, or what matched.
    pub detail: Option<String>,
    /// A skill's, and whether it is a command.
    skill: Option<bool>,
    /// The thing's own colour rather than a quiet one.
    is_accented: bool,
}

/// What is typed, and what it could mean.
#[derive(Clone, Debug, PartialEq)]
pub struct Matches {
    /// Where it is in the draft's markdown.
    pub range: Range<usize>,
    pub choices: Vec<Choice>,
}

/// The query at the caret, as [`super::chat::Picker::follow`] takes it.
pub fn token(chat: &Chat) -> Option<(usize, usize)> {
    let text = chat.draft.markdown();
    let caret = chat.draft.caret();
    let token = skills::slash_token(&text, caret).or_else(|| mentions::token(&text, caret))?;
    Some((token.range.start, token.query.len()))
}

/// What to list for what is typed in `chat`. `None` when nothing is, or the user closed the list.
pub fn matches(
    view: &View,
    board: BoardId,
    chat: &Chat,
    offered: &[Skill],
    pulls: &[PrDetails],
    seen: Seen<'_>,
) -> Option<Matches> {
    if chat.picker.is_closed() || !chat.draft.is_focused() {
        return None;
    }
    let text = chat.draft.markdown();
    let caret = chat.draft.caret();
    let (range, choices) = if let Some(token) = skills::slash_token(&text, caret) {
        let found = skills::filter(offered, token.query)
            .into_iter()
            .take(SKILLS);
        (token.range, found.map(of_skill).collect())
    } else {
        let token = mentions::token(&text, caret)?;
        (token.range, named(view, board, token.query, pulls, seen))
    };
    let found = Matches { range, choices };
    (!found.choices.is_empty()).then_some(found)
}

fn of_skill(skill: &Skill) -> Choice {
    Choice {
        text: format!("/{}", skill.name),
        kind: format!("/{}", skill.name),
        title: skill.description.clone(),
        chip: None,
        detail: match skill.source {
            SkillSource::User => None,
            SkillSource::Project => Some("project".to_owned()),
            SkillSource::Plugin => Some("plugin".to_owned()),
        },
        skill: Some(skill.kind == SkillKind::Command),
        is_accented: false,
    }
}

/// Missions of the board, cards, and once something is typed other boards and their canvases. A chat about a pull
/// request can also ask another board's captain.
fn named(
    view: &View,
    home: BoardId,
    query: &str,
    pulls: &[PrDetails],
    seen: Seen<'_>,
) -> Vec<Choice> {
    let Some(board) = view.board(home) else {
        return Vec::new();
    };
    let of = |kind: &str, title: &str, text: String| Choice {
        text,
        kind: kind.to_owned(),
        title: title.to_owned(),
        chip: None,
        detail: None,
        skill: None,
        is_accented: true,
    };
    let facts = view.facts(board, seen);
    let missions = mentions::missions(&facts, query, OTHERS);
    let missions = missions.into_iter().map(|mission| Choice {
        chip: view
            .mission(mission.id)
            .map(|(_, mission)| (mission.phase.label().to_owned(), None)),
        ..of(
            "mission",
            &mission.title,
            mentions::mission_reference(mission),
        )
    });
    let work = view.workspace();
    let all: Vec<_> = work.cards.iter().cloned().collect();
    let all_boards: Vec<_> = work.boards.iter().cloned().collect();
    let title = |url: &str| pulls.iter().find(|pull| pull.url == url);
    let cards = mentions::cards(&all, &all_boards, query, Some(home), title, CARDS);
    let cards = cards.into_iter().map(|found| {
        let card = found.card;
        let away = (card.board_id != home).then(|| view.board(card.board_id));
        let away = away.flatten().map(|board| board.name.clone());
        let kind = card.linear_issue().map_or("card", |i| &i.identifier);
        Choice {
            chip: found.column.map(|(_, column)| {
                let color = column.accent(true, None).map(|color| {
                    let [r, g, b] = color.rgb.map(|part| f64::from(part) / 255.0);
                    ThemeColor::rgb(r, g, b)
                });
                (column.name.clone(), color)
            }),
            detail: found.detail.or(away),
            is_accented: false,
            ..of(kind, &card.title, mentions::card_reference(card))
        }
    });
    let mut choices: Vec<Choice> = missions.chain(cards).collect();
    if board.review.is_some() {
        let facts: Vec<_> = work.boards.iter().map(|b| view.facts(b, seen)).collect();
        let on = work.boards.iter().zip(&facts);
        let on: Vec<BoardContext<'_>> = on.map(|(board, facts)| board.with(facts)).collect();
        let found = mentions::coordinators(&on, query, Some(home), OTHERS);
        choices.extend(found.iter().map(|found| {
            let (kind, name) = match found {
                CoordinatorMatch::Captain(board) => ("captain", &board.name),
                CoordinatorMatch::MissionMate(mission) => ("mate", &mission.title),
            };
            Choice {
                detail: Some(name.clone()),
                ..of(kind, &format!("@{}", found.handle()), found.reference())
            }
        }));
    }
    let boards = mentions::boards(&all_boards, query, Some(home), OTHERS);
    choices.extend(boards.iter().map(|found| match found {
        BoardMatch::Board(board) => of("board", &board.name, found.reference()),
        BoardMatch::Canvas(canvas, board) => Choice {
            detail: Some(board.name.clone()),
            ..of("canvas", &canvas.title, found.reference())
        },
    }));
    choices
}

/// Puts a choice in the message.
pub fn choose(app: &mut AppState, thread: &ThreadId, typed: usize, text: &str, tx: &mut Tx) {
    let chat = app.chats_mut().chat(thread);
    chat.draft.complete(typed, &format!("{text} "));
    chat.picker = super::chat::Picker::default();
    tx.focus_in(region(thread), FIELD, false);
}

pub fn list(theme: &Theme, thread: &ThreadId, found: &Matches, highlight: usize) -> El {
    let p = &theme.p;
    let typed = found.range.len();
    let is_skills = found.choices.iter().any(|choice| choice.skill.is_some());
    let rows = found.choices.iter().enumerate().map(|(at, choice)| {
        let is_on = at == highlight;
        let (text, thread, hovered) = (choice.text.clone(), thread.clone(), thread.clone());
        let line = row()
            .key(format!("choice-{at}"))
            .role("option")
            .label(
                format!("{} {}", choice.kind, choice.title)
                    .trim()
                    .to_owned(),
            )
            .a11y_selected(is_on)
            .w_full()
            .shrink_by(0.0)
            .center_y()
            .gap(8.0)
            .px(8.0)
            .py(5.0)
            .radius(radius::SM)
            .border(1.0, p.selection_border.faded(if is_on { 1.0 } else { 0.0 }))
            .fill(p.selection_fill.faded(if is_on { 1.0 } else { 0.0 }))
            .on_hover(move |app: &mut AppState| {
                app.chats_mut().chat(&hovered).picker.highlight = at;
            })
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                choose(app, &thread, typed, &text, tx)
            });
        line.children(cells(theme, choice, is_on))
    });
    let mut list = col()
        .key("choices")
        .role("listbox")
        .label(if is_skills { "Skills" } else { "Mentions" })
        .w_full()
        .gap(1.0)
        .padding(4.0)
        .children(rows);
    if is_skills {
        list = list
            .max_h(theme.t.scaled(SKILLS_HEIGHT))
            .scroll(ScrollSpec::default());
    }
    el().w_full().px(10.0).pt(6.0).child(
        el().w_full()
            .radius(radius::LG)
            .fill(p.card.color())
            .border(1.0, p.hairline_strong.color())
            .child(list),
    )
}

fn cells(theme: &Theme, choice: &Choice, is_on: bool) -> Vec<El> {
    let p = &theme.p;
    let line = |text: &str, role, color| {
        theme
            .text(text, role, color)
            .max_lines(1)
            .truncate()
            .a11y_hidden()
    };
    let mut cells = Vec::new();
    if let Some(is_command) = choice.skill {
        let mark = if is_command {
            &icons::TERMINAL
        } else {
            &icons::SPARKLES
        };
        let color = if is_on { p.text } else { p.text_faint };
        cells.push(
            icon(mark, theme.t.icon_size(TypeRole::Micro))
                .color(color.color())
                .a11y_hidden(),
        );
        cells.push(line(&choice.kind, TypeRole::Mono, p.text).shrink_by(0.0));
        cells.push(
            line(&choice.title, TypeRole::Meta, p.text_dim)
                .min_w(0.0)
                .shrink(),
        );
        cells.push(el().grow(1.0));
    } else {
        let color = if choice.is_accented {
            p.accent
        } else {
            p.text_dim
        };
        cells.push(
            line(&choice.kind, TypeRole::Mono, color)
                .min_w(52.0)
                .shrink_by(0.0),
        );
        cells.push(
            line(&choice.title, TypeRole::Body, p.text)
                .min_w(0.0)
                .shrink(),
        );
        cells.push(el().grow(1.0));
    }
    if let Some((label, tint)) = &choice.chip {
        let chip = Chip::new(label.clone());
        let chip = match tint {
            Some(tint) => chip.tint(*tint),
            None => chip,
        };
        cells.push(chip.build(theme).shrink_by(0.0).a11y_hidden());
    }
    if let Some(detail) = &choice.detail {
        cells.push(
            line(detail, TypeRole::Meta, p.text_faint)
                .shrink_by(0.0)
                .max_w(140.0),
        );
    }
    cells
}
