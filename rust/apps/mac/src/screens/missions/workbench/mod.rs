//! The mission workbench: a mission in the Shipping Yard, with its blueprint on the left, what it asks on the right, its
//! chat folded under that, and a claw that carries each answer to the mate.

mod bay;
mod blueprint;
pub mod claw;
mod page;
mod rail;

#[cfg(test)]
mod tests;

use std::rc::Rc;

use clawban_domain::ids::{MissionId, QuestionId};
use clawban_domain::mission::Mission;
use clawban_domain::mission::decisions::MissionQuestion;
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::mission::step::MissionEvent;
use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_engine::query::MissionState;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::{Button, icons, workspace_header};
use rune::{Color, Cursor, Cx, Drag, El, HasPopup, Key, KeyEvent, Tx, col, el, row};

use self::claw::{Claw, Crate};
use self::rail::Rail;
use super::parts::small_glyph;
use super::{asks, header};
use crate::screens::captain::pressure;
use crate::screens::captain::subject::{self, Subject};
use crate::shell::route::Route;
use crate::shell::state::AppState;

/// The whole workbench.
const BENCH: &str = "workbench-view";
/// How wide the right side starts, and how narrow it gets.
const RAIL: f32 = 410.0;
const NARROWEST: f32 = 330.0;

/// How the workbench was left, for the mission it shows.
#[derive(Debug, Default)]
pub struct Bench {
    mission: Option<MissionId>,
    /// The queued question the user picked. The first, until then.
    asked: Option<QuestionId>,
    /// The user opened or folded the chat.
    chat_open: Option<bool>,
    /// How wide the user made the right side.
    rail: Option<f32>,
    pub claw: Claw,
}

impl Bench {
    /// Another mission is on show: only the width stays.
    fn show(&mut self, mission: MissionId) {
        if self.mission != Some(mission) {
            self.mission = Some(mission);
            self.asked = None;
            self.chat_open = None;
            self.claw.cancel();
        }
    }
}

/// How wide the right side is in a workbench `room` wide.
fn rail_width(wanted: f32, room: f32) -> f32 {
    wanted.clamp(NARROWEST, (room * 0.48).clamp(NARROWEST, 560.0))
}

/// The mission the workbench shows on `route`: the one that is picked in the Shipping Yard.
pub fn is_on_show(app: &AppState, mission: MissionId) -> bool {
    let Some(board) = app
        .selected
        .filter(|_| app.main_route() == Some(Route::Yard))
    else {
        return false;
    };
    let panel = subject::panel(app, board);
    let has_agent = app
        .view()
        .is_some_and(|view| view.agent_chat_card(board, &panel).is_some());
    panel.mission == Some(mission) && !panel.crew_open && !has_agent
}

pub fn view(
    app: &AppState,
    cx: &mut Cx<AppState>,
    theme: &Rc<Theme>,
    state: &MissionState<'_>,
    chat: &Subject,
    layer: &mut Vec<El>,
) -> El {
    let Some(bench) = app.missions().map(|missions| &missions.bench) else {
        return col();
    };
    let size = cx.layout_with(BENCH, |rect| [rect[2].round(), rect[3].round()]);
    let [width, height] = size.unwrap_or([1000.0, 700.0]);
    bench.claw.is_still.set(cx.is_reduced_motion());
    let wide = rail_width(bench.rail.unwrap_or(RAIL), width);
    let height = height - theme.t.workspace_header() - 1.0;
    let mission = state.mission;
    let id = mission.id;
    let shown = Rail::of(mission);
    let left = blueprint::view(app, cx, theme, (state, shown), chat, layer);
    let right = rail::view(app, theme, (state, shown), chat, [wide, height], layer);
    layer.extend(asks::view(app, theme));
    layer.extend(bench.claw.view(theme));
    col()
        .key(BENCH)
        .role("region")
        .label(format!("Workbench: {}", mission.title))
        .w_full()
        .h_full()
        .drawn_rect_into(&bench.claw.bench)
        .on_key(move |app: &mut AppState, ev: &KeyEvent, tx| app.bench_key(id, ev, tx))
        .child(
            el().key(format!("bench-{id}"))
                .on_mount(move |app: &mut AppState, tx: &mut Tx| app.open_bench(id, tx))
                .on_unmount(|app: &mut AppState, _| app.missions_mut().bench.claw.cancel()),
        )
        .child(head(app, theme, state, chat, layer))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(el().grow(1.0).min_w(0.0).h_full().child(left))
                .child(divider(theme, width))
                .child(el().w(wide).shrink_by(0.0).h_full().child(right)),
        )
}

/// The mission's name and how far it is, and the bay the claw delivers to.
fn head(
    app: &AppState,
    theme: &Theme,
    state: &MissionState<'_>,
    chat: &Subject,
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let mission = state.mission;
    let (board, id) = (state.board.id, mission.id);
    let title = theme
        .text(&mission.title, TypeRole::Title, p.text)
        .role("heading")
        .truncate()
        .help_when_truncated(&mission.title)
        .min_w(0.0)
        .shrink();
    let note = app.route_of(mission).note();
    let note = note.map(|note| {
        theme
            .text(note, TypeRole::Meta, p.text_faint)
            .shrink_by(0.0)
    });
    let menu = Button::icon(&icons::ELLIPSIS, "Mission actions")
        .key("mission-actions")
        .help("More: cancel mission…")
        .on_press(move |app: &mut AppState, tx| app.mission_menu(id, "mission-actions", tx));
    let close = Button::icon(&icons::COLUMN_NARROW, "Back to the board")
        .key("yard-close")
        .help("Back to the board (Esc)")
        .on_press(move |app: &mut AppState, tx| {
            let edit = PanelEdit::ShippingYard(false);
            app.apply(UiCommand::Panel { board, edit }, tx);
        });
    let mut leading = vec![title, steps(theme, mission.shown_phase())];
    leading.extend(note);
    let gauge = pressure::view(app, theme, chat, layer);
    let trailing = [
        bay::view(app, theme, mission, chat),
        header::show_on_board(app, theme, state, true),
        close.build(theme),
        menu.build(theme).has_popup(HasPopup::Menu),
    ];
    let trailing = gauge.into_iter().chain(trailing);
    workspace_header(theme, leading, trailing.map(|each| each.shrink_by(0.0)))
}

/// "✓ Plan › Approve › Build › Checks".
fn steps(theme: &Theme, now: MissionPhase) -> El {
    let p = &theme.p;
    let all = MissionPhase::STEPS;
    let at = all.iter().position(|step| *step == now);
    let at = at.unwrap_or(if now == MissionPhase::Done {
        all.len()
    } else {
        0
    });
    let steps = all.iter().enumerate().flat_map(|(n, step)| {
        let (is_done, is_now) = (n < at, n == at);
        let weight = if is_now { SEMIBOLD } else { MEDIUM };
        let ink = if is_now {
            p.text
        } else if is_done {
            p.green
        } else {
            p.text_faint
        };
        let (fill, border) = if is_now {
            (p.selection_fill.color(), p.selection_border.color())
        } else if is_done {
            (p.green.faded(0.11), Color::TRANSPARENT)
        } else {
            (Color::TRANSPARENT, Color::TRANSPARENT)
        };
        let style = theme.t.font_weight(TypeRole::Micro, weight);
        let step = row()
            .center_y()
            .gap(3.0)
            .px(6.0)
            .py(2.0)
            .radius(radius::SM)
            .fill(fill)
            .border(1.0, border)
            .children(is_done.then(|| small_glyph(theme, &icons::CHECKMARK, ink)))
            .child(theme.styled(step.label(), style, ink));
        let arrow = small_glyph(theme, &icons::CHEVRON_RIGHT, p.text_faint).opacity(0.55);
        [Some(step), (n + 1 < all.len()).then_some(arrow)]
    });
    row()
        .role("img")
        .label(format!("Phase: {}", now.label()))
        .shrink_by(0.0)
        .center_y()
        .gap(3.0)
        .children(steps.flatten())
}

/// The line between both sides, which can be dragged. Two presses put it back.
fn divider(theme: &Theme, room: f32) -> El {
    let grab = el()
        .key("workbench-divider")
        .absolute(-4.0, 0.0)
        .w(9.0)
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .a11y_hidden()
        .on_drag(move |app: &mut AppState, drag: &mut Drag, _| {
            let bench = &mut app.missions_mut().bench;
            if drag.phase == rune::Phase::Down {
                drag.data = rail_width(bench.rail.unwrap_or(RAIL), room);
            } else if drag.dx != 0.0 {
                bench.rail = Some(rail_width(drag.data - drag.dx, room));
            }
        })
        .on_double_press(|app: &mut AppState, _: &mut Tx| app.missions_mut().bench.rail = None);
    el().w(1.0)
        .shrink_by(0.0)
        .h_full()
        .fill(theme.p.hairline_strong.color())
        .child(grab)
}

impl AppState {
    fn open_bench(&mut self, mission: MissionId, tx: &mut Tx) {
        self.missions_mut().bench.show(mission);
        self.start_at(rail::ASKS, tx);
    }

    /// 1 to 4 answer the question on show. What is typed in a field doesn't come here.
    fn bench_key(&mut self, id: MissionId, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Key::Text(typed) = &ev.key else {
            return false;
        };
        let has_mods = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt;
        let at = match typed.as_str() {
            "1" => 0,
            "2" => 1,
            "3" => 2,
            "4" => 3,
            _ => return false,
        };
        if has_mods || tx.key_repeat() {
            return false;
        }
        let view = self.view();
        let Some((board, mission)) = view.as_ref().and_then(|view| view.mission(id)) else {
            return false;
        };
        let asked = self.asked(mission);
        let answer = asked.and_then(|asked| Some((asked.id, asked.options.get(at)?.clone())));
        let Some((question, answer)) = answer else {
            return false;
        };
        let event = MissionEvent::DecisionAnswered { question, answer };
        self.step_a_mission((board.id, id), event, tx);
        true
    }

    /// The question on show in the workbench.
    fn asked<'m>(&self, mission: &'m Mission) -> Option<&'m MissionQuestion> {
        let picked = self.missions().and_then(|missions| missions.bench.asked);
        let mut all = mission.questions.iter();
        let picked = picked.and_then(|id| all.find(|asked| asked.id == id));
        picked.or_else(|| mission.questions.first())
    }

    /// Has the claw take an answer to the mate, when the workbench shows its mission.
    pub(super) fn send_by_claw(&mut self, mission: MissionId, load: Crate, tx: &mut Tx) {
        if !is_on_show(self, mission) {
            return;
        }
        let pressed = tx.press_point().filter(|_| !tx.by_keys());
        let pressed = pressed.map(|at| [at.window_x, at.window_y]);
        let claw = &mut self.missions_mut().bench.claw;
        claw.send(load, pressed, tx.clock());
        claw.arm(tx);
        // What was pressed is gone. The number keys go on with the next question.
        tx.focus(rail::ASKS, false);
    }
}
