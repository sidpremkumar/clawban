//! Messages about the closing checks.

use super::super::checks::{CheckKind, CheckState, MissionCheck, RunBy};
use super::super::model::Mission;
use super::super::site::Site;
use super::building::stage_lines;
use super::planning::decisions;

/// "(you) " when the reader runs the checks itself.
pub(super) const fn you(runner: RunBy) -> &'static str {
    match runner {
        RunBy::Coordinator => "(you) ",
        RunBy::Minion => "",
    }
}

/// What a check means, to the thread that runs it.
pub const fn meaning(kind: CheckKind) -> &'static str {
    match kind {
        CheckKind::Performance => {
            "Performance sweep (`performance`): look at the mission's merged PRs for regressions (main-thread work, extra \
             redraws, repeated network or disk work, unbounded lists, memory), and measure in the running app where you \
             can; report numbers when you have them."
        }
        CheckKind::Bugs => {
            "Bug sweep (`bugs`): read every merged PR's diff together for bugs, edge cases and error paths, and for how \
             the stages fit together; run the tests."
        }
    }
}

/// Asks `runner` to run both checks, reading the build cold.
pub fn request(m: &Mission, runner: RunBy, site: &Site<'_>) -> String {
    let has_proof = m.stages.iter().any(|s| s.shown_proof().is_some());
    let fence = has_proof.then(|| site.fence());
    let mut s = format!(
        "[Clawban] Run the closing checks for mission \"{}\" (id {}). Every stage is merged. ",
        m.title, m.id
    );
    s += match runner {
        RunBy::Minion => {
            "You didn't build it, so read it with fresh eyes, as a reviewer looking for what the build got wrong. "
        }
        RunBy::Coordinator => {
            "This board has no minion, so run them yourself, rereading the build cold as a reviewer would. "
        }
    };
    s += &format!("Goal: {}.", m.goal);
    if !m.decisions.is_empty() {
        s += &format!(" The user's decisions (binding): {}.", decisions(m));
    }
    s += &format!(
        " Stages: {}.",
        stage_lines(m, site, fence.as_ref()).join(" | ")
    );
    s += &fence.map_or_else(|| " ".to_owned(), |f| format!("\n{}\n", f.instruction()));
    s += &format!(
        "The checks: {} {} Call `clawban_check_result` with only `mission` to read every stage, PR, proof and decision \
         again. Then call it once per check with `check` (performance or bugs), `result` (pass or fail), a one-line \
         `summary`, and `findings` (each one sentence, naming the stage and the file or number). Fail only for something \
         that should be fixed before the mission is called done. These are checks, not PRs: don't change code, and never \
         open, merge or push anything. The user sees each result on the mission's Checks card.",
        meaning(CheckKind::Performance),
        meaning(CheckKind::Bugs)
    );
    s
}

const fn word(state: CheckState) -> &'static str {
    match state {
        CheckState::Passed => "PASS",
        CheckState::Failed => "FAIL",
        CheckState::Pending | CheckState::Running => "not reported yet",
    }
}

/// "Bug sweep FAIL: crash on an empty cache".
fn result_line(c: &MissionCheck) -> String {
    let line = format!("{} {}", c.kind.label(), word(c.state));
    if c.summary.is_empty() {
        line
    } else {
        format!("{line}: {}", c.summary)
    }
}

fn result_lines(m: &Mission) -> String {
    let all: Vec<String> = m.checks.iter().map(|c| result_line(c) + ".").collect();
    all.join(" ")
}

/// What a check the minion ran found.
pub fn reported(m: &Mission, c: &MissionCheck) -> String {
    let mut s = format!(
        "[Clawban] The {} ran the {} for mission \"{}\": {}. {}",
        c.by.unwrap_or(RunBy::Minion).shown(),
        c.kind.label().to_lowercase(),
        m.title,
        if c.state == CheckState::Passed {
            "PASS"
        } else {
            "FAIL"
        },
        c.summary
    );
    if !c.findings.is_empty() {
        s += &format!(" Findings: {}", c.findings.join(" | "));
    }
    if c.state == CheckState::Failed {
        return s
            + " Tell the user what it found and propose fixes. Fixes are new cards: make them with `clawban_add_cards` \
               and attach them with `clawban_update_mission` add_cards; start their agents only once the user agrees. \
               Never merge. When the fix PRs have merged the user presses Run checks again; the mission is done only \
               when both checks pass or the user finishes it.";
    }
    let other = m
        .checks
        .iter()
        .find(|o| o.kind != c.kind && o.state != CheckState::Passed);
    if let Some(other) = other {
        s += &format!(" {}.", result_line(other));
    }
    s
}

/// Both checks passed.
pub fn done(m: &Mission) -> String {
    format!(
        "[Clawban] Mission \"{}\" is done: both closing checks passed. {} Its tab closes. Tell the user in the chat now \
         that the mission is done, in a sentence or two, with what each check found. Don't start anything more for it.",
        m.title,
        result_lines(m)
    )
}

/// The user pressed Finish anyway.
pub fn finished_anyway(m: &Mission) -> String {
    let mut s = format!(
        "[Clawban] The user pressed Finish anyway on mission \"{}\": it is done, though not every check passed. {}",
        m.title,
        result_lines(m)
    );
    let open: Vec<&str> = m
        .checks
        .iter()
        .filter(|c| c.state != CheckState::Passed)
        .flat_map(|c| c.findings.iter().map(String::as_str))
        .collect();
    if !open.is_empty() {
        s += &format!(" Left open: {}.", open.join(" | "));
    }
    s + " Its tab closes. Confirm to the user in the chat that it is closed and what was left open. Don't add cards or run \
         the checks again unless they ask."
}

/// The user pressed Run checks again.
pub fn rerun(m: &Mission, runner: RunBy) -> String {
    format!(
        "[Clawban] The user pressed Run checks again on mission \"{}\" (after fixes). Clawban has asked the {} {}to run \
         both checks again from the start; earlier results are cleared. Tell the user they are running.",
        m.title,
        runner.shown(),
        you(runner)
    )
}
