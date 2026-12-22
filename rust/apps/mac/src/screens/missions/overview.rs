//! The first lines of a mission: its goal, and what was decided and assumed, folded away.

use clawban_domain::board::Board;
use clawban_domain::mission::Mission;
use clawban_engine::command::MissionCommand;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use rune::{El, col, row};

use super::parts::{bullet, fold, label, pressable, small};
use super::state::flip;
use crate::screens::settings::form;
use crate::shell::state::AppState;

/// "Details · 2 decisions · 1 assumed".
fn details_label(decisions: usize, assumed: usize) -> String {
    let mut words = "Details".to_owned();
    if decisions > 0 {
        let s = if decisions == 1 { "" } else { "s" };
        words = format!("{words} · {decisions} decision{s}");
    }
    if assumed > 0 {
        words = format!("{words} · {assumed} assumed");
    }
    words
}

pub fn view(app: &AppState, theme: &Theme, board: &Board, mission: &Mission) -> El {
    let p = &theme.p;
    let id = mission.id;
    let is_open = app
        .missions()
        .is_some_and(|missions| missions.details.contains(&id));
    let goal = small(theme, &mission.goal, p.text_dim)
        .max_lines(2)
        .help_when_truncated(&mission.goal)
        .selectable(true);
    let title = details_label(mission.decisions.len(), mission.agent_defaults.len());
    let heading = fold(
        theme,
        ("mission-details".to_owned(), title.clone()),
        is_open,
        move |app, _| flip(&mut app.missions_mut().details, id),
    )
    .child(theme.text(title, TypeRole::Meta, p.text_faint));
    col()
        .w_full()
        .gap(6.0)
        .child(goal)
        .child(row().child(heading))
        .children(is_open.then(|| details(theme, board, mission)))
}

/// "Pause after each stage · Beta 2 · merging stays your call".
pub fn how_it_runs(mission: &Mission) -> String {
    let autonomy = mission.autonomy.label();
    match &mission.milestone {
        Some(milestone) => format!("{autonomy} · {milestone} · merging stays your call"),
        None => format!("{autonomy} · merging stays your call"),
    }
}

fn details(theme: &Theme, board: &Board, mission: &Mission) -> El {
    let p = &theme.p;
    let tag = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let decisions = mission.decisions.iter().map(|decision| {
        row()
            .key(format!("decided-{}", decision.tag()))
            .w_full()
            .items_baseline()
            .gap(6.0)
            .help(&decision.question)
            .child(theme.styled(decision.tag(), tag, p.green).shrink_by(0.0))
            .child(
                theme
                    .text(&decision.answer, TypeRole::Body, p.text)
                    .wrap()
                    .selectable(true)
                    .grow(1.0)
                    .min_w(0.0),
            )
    });
    let assumed = mission.agent_defaults.iter();
    let assumed = assumed.map(|each| bullet(theme, each, p.text_dim));
    let heading =
        (!mission.agent_defaults.is_empty()).then(|| label(theme, "ASSUMED, NOT DECIDED").mt(2.0));
    col()
        .w_full()
        .gap(5.0)
        .child(small(theme, how_it_runs(mission), p.text_faint))
        .children(linear(theme, board, mission))
        .children(decisions)
        .children(heading)
        .children(assumed)
}

/// Whether the mission is mirrored to a milestone in Linear. `None` on a board without Linear.
pub fn linear(theme: &Theme, board: &Board, mission: &Mission) -> Option<El> {
    let p = &theme.p;
    let link = board.linear.as_ref()?;
    if link.project_id.is_none() {
        let words = "Pick a Linear project for this board to sync missions";
        return Some(small(theme, words, p.text_faint));
    }
    let (board, id, on) = (board.id, mission.id, mission.sync_to_linear);
    let sync = form::toggle(theme, "sync-to-linear", "Sync to Linear", on, move |app, tx| {
        let command = MissionCommand::SetLinearSync {
            board,
            mission: id,
            on: !on,
        };
        app.apply(command, tx);
    })
    .shrink_by(0.0)
    .help(
        "Mirror this mission's title and goal to a milestone in the board's Linear project, with its cards' issues in \
         it. Phase, stages and checks stay in Clawban.",
    );
    let line = row().w_full().center_y().gap(8.0).child(sync);
    Some(line.child(sync_state(theme, mission).shrink().min_w(0.0)))
}

fn sync_state(theme: &Theme, mission: &Mission) -> El {
    let p = &theme.p;
    if !mission.sync_to_linear {
        return match &mission.linear_note {
            Some(why) => small(theme, why, p.amber_text).max_lines(2),
            None => small(theme, "Sync is off", p.text_faint),
        };
    }
    let Some(linear) = &mission.linear else {
        return small(theme, "Not synced yet", p.text_faint)
            .help("The milestone is made once the mission reaches Build");
    };
    let name = format!("Linear milestone: {}", linear.pushed_name);
    let Some(url) = linear.url.clone().filter(|url| !url.is_empty()) else {
        return small(theme, name, p.text_dim);
    };
    pressable(theme, "linear-milestone".to_owned(), name.clone(), {
        move |app, tx| app.open_in_linear(url.clone(), tx)
    })
    .help("Open the project in Linear")
    .child(small(theme, format!("{name} ↗"), p.accent).min_w(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_details_say_how_much_they_hold() {
        assert_eq!(details_label(0, 0), "Details");
        assert_eq!(details_label(1, 0), "Details · 1 decision");
        assert_eq!(details_label(2, 3), "Details · 2 decisions · 3 assumed");
    }
}
