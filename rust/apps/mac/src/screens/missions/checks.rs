//! The two sweeps that close a mission. They are checks, not pull requests.

use clawban_domain::board::Board;
use clawban_domain::mission::Mission;
use clawban_domain::mission::checks::{CheckKind, CheckState, MissionCheck, RunBy};
use clawban_domain::mission::step::MissionEvent;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, TypeRole};
use clawban_kit::ui::Button;
use rune::{El, col, el, row};

use super::parts::{Tone, bullet, card, small, strong_tag};
use super::state::Ask;
use crate::shell::state::AppState;

pub fn view(theme: &Theme, board: &Board, mission: &Mission) -> El {
    let p = &theme.p;
    let by = mission.checks.first().and_then(|check| check.by);
    let runner = by.unwrap_or(if board.minion.is_some() {
        RunBy::Minion
    } else {
        RunBy::Coordinator
    });
    let heading = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            theme
                .text("Closing checks", TypeRole::Title, p.text)
                .role("heading"),
        )
        .child(el().grow(1.0))
        .child(theme.text(
            format!("Run by the {}", runner.shown()),
            TypeRole::Meta,
            p.text_faint,
        ));
    let rows = CheckKind::ALL
        .iter()
        .map(|kind| check(theme, *kind, mission.check(*kind)));
    let has_failed = mission.any_check_failed();
    let (at, id) = ((board.id, mission.id), mission.id);
    let again = "Run checks again";
    let again = if has_failed {
        Button::primary(again)
    } else {
        Button::secondary(again)
    };
    // Until the mate has the last request, which is repeated until it does, there is nothing to run again.
    let again = again
        .key("rerun-checks")
        .disabled(mission.check_requested_at.is_none())
        .on_press(move |app: &mut AppState, tx| {
            app.step_a_mission(at, MissionEvent::ChecksRerun, tx);
        });
    let finish = mission.can_finish_anyway().then(|| {
        Button::secondary("Finish anyway")
            .key("finish-anyway")
            .on_press(move |app: &mut AppState, _| {
                app.missions_mut().ask = Some(Ask::FinishAnyway(id));
            })
            .build(theme)
    });
    let footnote = if has_failed {
        "A check failed: the mate proposes fixes as new cards. When their PRs have merged, run the checks again."
    } else {
        "Done when both pass. Checks never open or merge anything."
    };
    card(theme)
        .key("closing-checks")
        .role("group")
        .label(format!("Closing checks of {}", mission.title))
        .child(heading)
        .child(col().w_full().gap(10.0).children(rows))
        .child(row().gap(8.0).child(again.build(theme)).children(finish))
        .child(small(theme, footnote, p.text_faint))
}

fn check(theme: &Theme, kind: CheckKind, check: Option<&MissionCheck>) -> El {
    let p = &theme.p;
    let state = check.map_or(CheckState::Pending, |check| check.state);
    let (word, tone) = match state {
        CheckState::Pending => ("Starting…", Tone::faint(theme)),
        CheckState::Running => ("Running…", Tone::amber(theme)),
        CheckState::Passed => ("PASS", Tone::green(theme)),
        CheckState::Failed => ("FAIL", Tone::red(theme)),
    };
    let by = check
        .filter(|check| check.has_reported())
        .and_then(|c| c.by);
    let by = by.map(|by| {
        theme.text(
            format!("by the {}", by.shown()),
            TypeRole::Meta,
            p.text_faint,
        )
    });
    let style = theme.t.font_weight(TypeRole::Body, MEDIUM);
    let heading = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(theme.styled(kind.label(), style, p.text))
        .child(el().grow(1.0))
        .children(by)
        .child(strong_tag(theme, word, tone));
    let summary = check.filter(|check| !check.summary.is_empty()).map(|c| {
        let style = theme.t.font_weight(TypeRole::Meta, MEDIUM);
        theme
            .styled(&c.summary, style, p.text)
            .wrap()
            .selectable(true)
    });
    let findings = check.map_or(&[][..], |check| &check.findings);
    col()
        .key(format!("check-{}", kind.as_str()))
        .role("group")
        .label(format!("{}: {word}", kind.label()))
        .w_full()
        .gap(3.0)
        .child(heading)
        .children(summary)
        .children(findings.iter().map(|each| bullet(theme, each, p.text_dim)))
}
