//! The yard's left column: the one thing to do next, the board's chat, its missions and its agents.

use clawban_domain::board::link::DeepLink;
use clawban_domain::board::mission_facts::MissionStanding;
use clawban_domain::board::{Board, BoardContext};
use clawban_domain::bridge::focus;
use clawban_domain::ids::BoardId;
use clawban_domain::mission::MissionPhase;
use clawban_domain::mission::model::{Mission, progress};
use clawban_domain::yard::{self, AgentGroup, Section, Step, next_steps, ordered_missions};
use clawban_engine::query::AgentCards;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{BOLD, REGULAR, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::glyph;
use clawban_kit::ui::{Button, icons, rule, status_dot, workspace_header};
use clawban_store::settings::ui_state::CaptainPanel;
use rune::{El, Icon, Mods, ScrollSpec, Tx, col, el, row};

use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// How many missions "Recently done" lists.
const DONE_SHOWN: usize = 5;

pub fn view(app: &AppState, theme: &Theme, board: &Board, panel: &CaptainPanel) -> El {
    let Some(view) = app.view() else {
        return el();
    };
    let (seen, now) = (app.seen(), app.now());
    let facts = view.facts(board, seen);
    let on = board.with(&facts);
    let cards = view.workspace().cards.on(board.id);
    let steps = next_steps(on, cards, now);
    let open = ordered_missions(on, cards, now);

    let agent = view.agent_chat_card(board.id, panel).map(|card| card.id);
    let selection = Selection {
        mission: panel.mission.filter(|_| !panel.crew_open),
        agent,
        is_crew: panel.crew_open && agent.is_none(),
    };
    let mut rows = col().w_full().gap(2.0).px(6.0).pb(12.0);
    rows = rows.child(heading(theme, "Board", 0));
    rows = rows.child(board_row(theme, board, &selection));
    rows = rows.child(crew_row(theme, board, &selection));
    rows = rows.child(heading(theme, "Missions", open.len()).pt(10.0));
    if open.is_empty() {
        let hint = "No open missions. Ask the captain for one when a job is big.";
        rows = rows.child(
            theme
                .text(hint, TypeRole::Meta, theme.p.text_faint)
                .wrap()
                .px(10.0)
                .py(4.0),
        );
    }
    let missions = view.missions_on(board.id);
    for facts in &open {
        let Some(mission) = missions.iter().find(|m| m.id == facts.id) else {
            continue;
        };
        let waiting = focus::waiting_count(facts, cards, on, now);
        let is_ready = facts.standing == MissionStanding::AwaitingApproval;
        let done = progress(mission.id, cards, board);
        rows = rows.child(mission_row(
            theme,
            board.id,
            (mission, done.done, done.total),
            (is_ready, waiting),
            &selection,
        ));
    }
    for group in view.agent_groups_on(board.id, seen) {
        rows = rows.children(agents(app, theme, on, &group, &selection));
    }
    rows = rows.children(recently_done(app, theme, missions));

    let up_next =
        el().w_full()
            .px(10.0)
            .pt(10.0)
            .pb(8.0)
            .child(up_next(theme, board.id, &steps, open.len()));
    let id = board.id;
    let back = Button::secondary("Show board")
        .leading(&icons::BOARD)
        .key("yard-board")
        .help("Back to the board (Esc)")
        .shortcut("⎋")
        .on_press(move |app: &mut AppState, tx| app.close_yard(id, tx));
    col()
        .w_full()
        .h_full()
        .fill(theme.p.canvas.color())
        .child(title(theme, board))
        .child(up_next)
        .child(
            col()
                .key("yard-list")
                .role("navigation")
                .label(yard::TITLE)
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(rows),
        )
        .child(rule(theme))
        .child(
            row()
                .w_full()
                .center()
                .padding(10.0)
                .child(back.build(theme)),
        )
}

/// The toolbar's button: how much waits on the user in the yard, and the way in and out.
pub fn toolbar_button(app: &AppState, theme: &Theme) -> Option<El> {
    let id = app.yard_board()?;
    let view = app.view()?;
    let board = view.board(id)?;
    let facts = view.facts(board, app.seen());
    let cards = view.workspace().cards.on(id);
    let waiting = next_steps(board.with(&facts), cards, app.now()).len();
    let is_open = app.main_route() == Some(Route::Yard);
    let (label, name) = match waiting {
        0 => (yard::TITLE.to_owned(), yard::TITLE.to_owned()),
        _ => (
            format!("{} · {waiting}", yard::TITLE),
            format!("{}, {waiting} waiting on you", yard::TITLE),
        ),
    };
    let button = Button::secondary(label)
        .leading(&icons::BOX)
        .key("shipping-yard")
        .help(yard::HELP)
        .selected(is_open)
        .on_press(|app: &mut AppState, tx| app.run(Command::ToggleShippingYard, tx));
    // On the filled button amber can't be read.
    let button = if waiting > 0 && !is_open {
        button.tint(theme.p.amber_text)
    } else {
        button
    };
    Some(button.build(theme).label(name))
}

/// What the chat on the right shows.
struct Selection {
    mission: Option<clawban_domain::ids::MissionId>,
    agent: Option<clawban_domain::ids::CardId>,
    is_crew: bool,
}

impl Selection {
    fn is_board(&self) -> bool {
        self.mission.is_none() && self.agent.is_none() && !self.is_crew
    }

    fn is_mission(&self, mission: &Mission) -> bool {
        self.mission == Some(mission.id) && self.agent.is_none()
    }
}

fn title(theme: &Theme, board: &Board) -> El {
    let p = &theme.p;
    let parts = [
        glyph(theme, &icons::BOX, TypeRole::Body, p.text_dim),
        theme
            .strong(yard::TITLE, TypeRole::Body, p.text)
            .shrink_by(0.0),
        theme.text("·", TypeRole::Meta, p.text_faint).a11y_hidden(),
        theme
            .text(&board.name, TypeRole::Meta, p.text_faint)
            .truncate(),
    ];
    workspace_header(theme, parts, [])
}

fn step_icon(step: &Step) -> &'static Icon {
    match step {
        Step::Answer { .. } => &icons::BUBBLE_QUESTION_FILL,
        Step::Approve { .. } => &icons::SEAL_FILL,
        Step::Card { .. } => &icons::PERSON,
        Step::Inbox { .. } => &icons::TRAY,
    }
}

/// The one thing to do next, and how many more wait. With nothing waiting it says so.
fn up_next(theme: &Theme, board: BoardId, steps: &[Step], shipping: usize) -> El {
    let p = &theme.p;
    let Some(next) = steps.first() else {
        let words = match shipping {
            0 => "Ask the captain for a mission to start one".to_owned(),
            1 => "1 mission shipping".to_owned(),
            count => format!("{count} missions shipping"),
        };
        return row()
            .key("yard-up-next")
            .w_full()
            .center_y()
            .gap(8.0)
            .padding(10.0)
            .radius(radius::LG)
            .fill(p.green.faded(0.08))
            .border(1.0, p.green.faded(0.25))
            .child(glyph(theme, &icons::CHECK_CIRCLE_FILL, TypeRole::Body, p.green).shrink_by(0.0))
            .child(
                col()
                    .gap(1.0)
                    .min_w(0.0)
                    .shrink()
                    .child(theme.strong("Nothing waits on you", TypeRole::Body, p.text))
                    .child(theme.text(words, TypeRole::Meta, p.text_faint).wrap()),
            );
    };
    let (action, subject) = (next.action(), next.subject().to_owned());
    let more = (steps.len() > 1).then(|| {
        theme.text(
            format!("+{} more", steps.len() - 1),
            TypeRole::Micro,
            p.text_faint,
        )
    });
    let style = theme.t.font_weight(TypeRole::Micro, BOLD);
    let step = next.clone();
    ring(theme, col())
        .key("yard-up-next")
        .role("button")
        .label(format!("Up next: {action}, {subject}"))
        .help(format!("Open it: {}, {subject}", action.to_lowercase()))
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.take_step(board, &step, tx))
        .w_full()
        .gap(6.0)
        .padding(10.0)
        .radius(radius::LG)
        .fill(p.amber.faded(if p.dark { 0.09 } else { 0.08 }))
        .hover_fill(p.amber.faded(0.14))
        .border(1.0, p.amber.faded(0.35))
        .child(
            row()
                .w_full()
                .child(theme.styled("UP NEXT", style, p.amber_text))
                .child(el().grow(1.0))
                .children(more),
        )
        .child(
            row()
                .w_full()
                .items_start()
                .gap(8.0)
                .child(glyph(theme, step_icon(next), TypeRole::Body, p.amber_text).shrink_by(0.0))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(theme.strong(action, TypeRole::Body, p.text).truncate())
                        .child(
                            theme
                                .text(subject, TypeRole::Meta, p.text_dim)
                                .wrap()
                                .max_lines(2),
                        ),
                )
                .child(
                    glyph(theme, &icons::ARROW_RIGHT, TypeRole::Micro, p.amber_text).shrink_by(0.0),
                ),
        )
}

fn heading_words(theme: &Theme, title: &str, count: usize) -> [Option<El>; 2] {
    let p = &theme.p;
    let title = theme
        .text(title.to_uppercase(), TypeRole::Micro, p.text_faint)
        .a11y_hidden();
    let count = (count > 0).then(|| {
        el().px(5.0)
            .py(1.0)
            .radius(radius::SM)
            .fill(p.card_hover.color())
            .a11y_hidden()
            .child(theme.text(count.to_string(), TypeRole::Micro, p.text_faint))
    });
    [Some(title), count]
}

fn heading(theme: &Theme, title: &str, count: usize) -> El {
    let label = if count > 0 {
        format!("{title}, {count}")
    } else {
        title.to_owned()
    };
    row()
        .w_full()
        .center_y()
        .gap(5.0)
        .px(10.0)
        .pb(3.0)
        .role("heading")
        .label(label)
        .children(heading_words(theme, title, count).into_iter().flatten())
}

/// A heading that folds its rows.
fn fold(theme: &Theme, section: Section, count: usize, is_open: bool) -> El {
    let title = section.title();
    let arrow = if is_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let help = if is_open {
        format!("Fold {title}")
    } else {
        format!("Show {title}")
    };
    el().w_full().pt(10.0).child(
        ring(theme, row())
            .key(format!("yard-fold-{title}"))
            .role("button")
            .label(format!("{title}, {count}"))
            .help(help)
            .expanded(is_open)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, _: &mut Tx| app.toggle_section(section))
            .w_full()
            .center_y()
            .gap(5.0)
            .px(10.0)
            .pb(3.0)
            .radius(radius::SM)
            .child(glyph(theme, arrow, TypeRole::Micro, theme.p.text_faint))
            .children(heading_words(theme, title, count).into_iter().flatten()),
    )
}

/// A row that shows a chat.
struct Row {
    key: String,
    title: String,
    color: ThemeColor,
    detail: Option<String>,
    badge: Option<(String, Tone)>,
    is_selected: bool,
    /// What a press with ⌘ held names in the chat.
    mention: Option<DeepLink>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Waits,
    Broken,
}

impl Row {
    fn new(key: String, title: impl Into<String>, color: ThemeColor) -> Self {
        Self {
            key,
            title: title.into(),
            color,
            detail: None,
            badge: None,
            is_selected: false,
            mention: None,
        }
    }

    fn build(self, theme: &Theme, press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let p = &theme.p;
        let spoken = [Some(&self.title), self.detail.as_ref()];
        let mut spoken: Vec<&str> = spoken.into_iter().flatten().map(String::as_str).collect();
        spoken.extend(self.badge.as_ref().map(|(badge, _)| badge.as_str()));
        let spoken = spoken.join(", ");
        let (weight, ink) = if self.is_selected {
            (SEMIBOLD, p.text)
        } else {
            (REGULAR, p.text_dim)
        };
        let badge = self.badge.map(|(words, tone)| {
            let (base, ink) = match tone {
                Tone::Waits => (p.amber, p.amber_text),
                Tone::Broken => (p.red, p.red_text),
            };
            el().px(5.0)
                .py(1.5)
                .shrink_by(0.0)
                .radius(radius::SM)
                .fill(base.faded(if p.dark { 0.14 } else { 0.11 }))
                .border(0.75, base.faded(0.32))
                .child(theme.text(words, TypeRole::Micro, ink))
        });
        let title = theme
            .styled(self.title, theme.t.font_weight(TypeRole::Body, weight), ink)
            .truncate();
        let detail = self
            .detail
            .map(|detail| theme.text(detail, TypeRole::Meta, p.text_faint).truncate());
        let face = ring(theme, row())
            .key(self.key)
            .role("button")
            .label(spoken)
            .a11y_selected(self.is_selected)
            .focusable(true)
            .press_on_return()
            .on_press(press)
            .w_full()
            .center_y()
            .gap(7.0)
            .px(9.0)
            .py(6.0)
            .radius(radius::MD)
            .child(status_dot(self.color, 7.0).shrink_by(0.0))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .child(title)
                    .children(detail),
            )
            .children(badge);
        let face = match self.mention {
            Some(link) => {
                let name = move |app: &mut AppState, tx: &mut Tx| {
                    if let Some(reference) = app.reference_to(&link.to_string()) {
                        app.mention_in_chat(&reference, tx);
                    }
                };
                face.on_press_with(Mods::CMD, name)
            }
            None => face,
        };
        if self.is_selected {
            face.fill(p.selection_fill.color())
                .border(1.0, p.selection_border.color())
        } else {
            face.border(1.0, rune::Color::TRANSPARENT)
                .hover_fill(p.card_hover.faded(0.65))
        }
    }
}

fn board_row(theme: &Theme, board: &Board, selection: &Selection) -> El {
    let id = board.id;
    let mut row = Row::new("yard-chat".to_owned(), "Board chat", theme.p.text_faint);
    row.is_selected = selection.is_board();
    row.build(theme, move |app, tx| app.switch_mission(id, None, tx))
}

fn crew_row(theme: &Theme, board: &Board, selection: &Selection) -> El {
    let id = board.id;
    let mut row = Row::new("yard-crew".to_owned(), "Crew", theme.p.text_faint);
    row.detail = Some(match board.crew_messages.len() {
        0 => "Message board".to_owned(),
        count => format!("Message board · {count}"),
    });
    row.is_selected = selection.is_crew;
    row.build(theme, move |app, tx| app.show_message_board(id, tx))
}

fn mission_row(
    theme: &Theme,
    board: BoardId,
    (mission, done, total): (&Mission, usize, usize),
    (is_ready, waiting): (bool, usize),
    selection: &Selection,
) -> El {
    let p = &theme.p;
    let badge = if !mission.questions.is_empty() {
        Some("asks".to_owned())
    } else if is_ready {
        Some("approve".to_owned())
    } else {
        (waiting > 0).then(|| format!("{waiting} waiting"))
    };
    let color = if badge.is_some() { p.amber } else { p.green };
    let id = mission.id;
    let mut row = Row::new(format!("yard-mission-{id}"), &mission.title, color);
    let phase = mission.shown_phase().label();
    row.detail = Some(if total > 0 {
        format!("{phase} · {done}/{total}")
    } else {
        phase.to_owned()
    });
    row.badge = badge.map(|badge| (badge, Tone::Waits));
    row.is_selected = selection.is_mission(mission);
    row.mention = Some(DeepLink::Mission(id));
    row.build(theme, move |app, tx| {
        app.switch_mission(board, Some(id), tx)
    })
}

const fn color(theme: &Theme, group: AgentGroup) -> ThemeColor {
    let p = &theme.p;
    match group {
        AgentGroup::Failed => p.red,
        AgentGroup::NeedsInput | AgentGroup::YourTurn => p.amber,
        AgentGroup::Running => p.accent,
        AgentGroup::Background | AgentGroup::WithCaptain => p.text_faint,
        AgentGroup::ToReview | AgentGroup::RecentlyFinished => p.green,
    }
}

fn agents(
    app: &AppState,
    theme: &Theme,
    on: BoardContext<'_>,
    group: &AgentCards<'_>,
    selection: &Selection,
) -> Vec<El> {
    let section = Section::Agents(group.group);
    let chats = group.cards.iter().copied();
    let chats = chats.filter(|card| card.agent.as_ref().is_some_and(|a| a.can_chat()));
    let is_turn = group.group == AgentGroup::YourTurn;
    let chats: Vec<_> = if is_turn {
        focus::order(chats, on)
    } else {
        chats.collect()
    };
    if chats.is_empty() {
        return Vec::new();
    }
    let holds_selection = chats.iter().any(|card| selection.agent == Some(card.id));
    let is_open = section.is_open(app.is_toggled(section), holds_selection);
    let mut rows = vec![fold(theme, section, chats.len(), is_open)];
    for card in chats.iter().filter(|_| is_open) {
        let id = card.id;
        let paused = card.agent.as_ref().and_then(|a| a.loop_state.as_ref());
        let paused = paused.filter(|l| l.shows_badge());
        let mut row = Row::new(
            format!("yard-agent-{id}"),
            &card.title,
            color(theme, group.group),
        );
        row.detail = if is_turn {
            Some(focus::detail(card, on, app.now()))
        } else {
            card.linear_issue().map(|issue| issue.identifier.clone())
        };
        row.badge = paused.map(|state| {
            let tone = if state.is_paused() {
                Tone::Broken
            } else {
                Tone::Waits
            };
            (state.badge_label(), tone)
        });
        row.is_selected = selection.agent == Some(id);
        row.mention = Some(DeepLink::Card(id));
        rows.push(row.build(theme, move |app, tx| app.show_agent(id, tx)));
    }
    rows
}

fn recently_done(app: &AppState, theme: &Theme, missions: &[Mission]) -> Vec<El> {
    let p = &theme.p;
    let mut done: Vec<_> = missions
        .iter()
        .filter(|m| m.phase == MissionPhase::Done)
        .collect();
    done.sort_by_key(|mission| std::cmp::Reverse(mission.updated_at));
    done.truncate(DONE_SHOWN);
    if done.is_empty() {
        return Vec::new();
    }
    let section = Section::RecentlyDone;
    let is_open = section.is_open(app.is_toggled(section), false);
    let mut rows = vec![fold(theme, section, done.len(), is_open)];
    rows.extend(done.iter().filter(|_| is_open).map(|mission| {
        row()
            .w_full()
            .center_y()
            .gap(7.0)
            .px(10.0)
            .py(5.0)
            .help(&mission.goal)
            .child(glyph(
                theme,
                &icons::CHECK_CIRCLE,
                TypeRole::Micro,
                p.text_faint,
            ))
            .child(
                theme
                    .text(&mission.title, TypeRole::Meta, p.text_faint)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(theme.text("done", TypeRole::Micro, p.text_faint))
    }));
    rows
}
