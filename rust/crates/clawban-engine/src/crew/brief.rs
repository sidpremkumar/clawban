//! A mission as its new mate is told about it.

use clawban_domain::board::link::DeepLink;
use clawban_domain::mission::build::{pull_request, stage_card, status};
use clawban_domain::mission::checks::MissionCheck;
use clawban_domain::mission::dag;
use clawban_domain::mission::model::Mission;
use clawban_domain::mission::plan::{MissionStage, stage_tag};
use clawban_domain::mission::review::MissionReview;
use clawban_domain::mission::site::Site;

/// `title` and a line for each item; nothing when there are none.
fn list(title: &str, items: Vec<String>) -> Option<String> {
    let lines: Vec<_> = items.iter().map(|item| format!("- {item}")).collect();
    (!lines.is_empty()).then(|| format!("{title}:\n{}", lines.join("\n")))
}

fn filled(text: Option<&String>) -> Option<&String> {
    text.filter(|text| !text.is_empty())
}

/// Title, goal, phase, decisions, assumptions, open questions, notes, plan, canvas, stages and checks.
pub fn of(mission: &Mission, site: &Site<'_>) -> String {
    let replanning = match mission.is_replanning() {
        true => " (re-planning: a new decision is open)",
        false => "",
    };
    let decisions = mission.decisions.iter();
    let decisions = decisions.map(|d| format!("{} {} -> {}", d.tag(), d.question, d.answer));
    let questions = mission.questions.iter().map(|q| q.question.clone());
    let canvas = match &mission.canvas_id {
        Some(id) => format!("Canvas id: `{id}` (reuse it to update the canvas in place)."),
        None => "No canvas yet: publish one with `clawban_canvas_publish` {mission, ...} once you are planning."
            .to_owned(),
    };
    let parts = [
        Some(format!(
            "**{}** (id {}, link {})\nGoal: {}\nPhase: {}{replanning}. Autonomy: {}.",
            mission.title,
            mission.id,
            DeepLink::Mission(mission.id),
            mission.goal,
            mission.phase.label(),
            mission.autonomy.label()
        )),
        filled(mission.milestone.as_ref()).map(|name| format!("Milestone: {name}")),
        list("Decisions (the user's words)", decisions.collect()),
        list(
            "Assumed by the mate, not decided by the user",
            mission.agent_defaults.clone(),
        ),
        list("Open questions waiting on the user", questions.collect()),
        filled(mission.notes.as_ref()).map(|notes| format!("Working notes:\n{notes}")),
        filled(mission.plan.as_ref()).map(|plan| format!("Plan: {plan}")),
        mission.review.as_ref().map(review),
        Some(canvas),
        list("Stages", stages(mission, site)),
        list("Checks", mission.checks.iter().map(check).collect()),
    ];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    parts.join("\n")
}

fn review(review: &MissionReview) -> String {
    let revision = review.plan_revision.map(|n| format!(" (rev {n})"));
    let mut line = format!(
        "Plan review{}: {} by the {}: {}",
        revision.unwrap_or_default(),
        review.effective_verdict().label(),
        review.by.shown(),
        review.summary
    );
    if !review.lenses.is_empty() {
        let lenses = review.lenses.iter();
        let lenses: Vec<_> = lenses
            .map(|l| format!("{} {}", l.lens.short_label(), l.verdict.label()))
            .collect();
        line += &format!(" [Lenses: {}]", lenses.join(", "));
    }
    if !review.disagreements.is_empty() {
        line += &format!(" [Disagreements: {}]", review.disagreements.len());
    }
    line
}

fn check(check: &MissionCheck) -> String {
    let summary = match check.summary.as_str() {
        "" => String::new(),
        summary => format!(" ({summary})"),
    };
    format!("{}: {}{summary}", check.kind.label(), check.state.as_str())
}

fn stages(mission: &Mission, site: &Site<'_>) -> Vec<String> {
    let has_waves = dag::has_metadata(&mission.stages);
    let waves = dag::wave_numbers(&mission.stages);
    let row = |(index, stage): (usize, &MissionStage)| {
        let card = stage_card(stage, site);
        let wave = waves.get(index).filter(|_| has_waves);
        let wave = wave.map(|number| format!("[W{number}] "));
        let deps = dag::dependency_tags(&mission.stages, index).join(", ");
        let details = [
            (!deps.is_empty()).then(|| format!("deps: {deps}")),
            stage.size.map(|size| format!("size: {}", size.as_str())),
            (!stage.scopes().is_empty()).then(|| format!("scopes: {}", stage.scopes().join(", "))),
            Some(match card {
                Some(card) => format!("card \"{}\" ({})", card.title, card.id),
                None => "no card yet".to_owned(),
            }),
            pull_request(card).map(|pr| {
                let state = pr.state.map_or("unknown", |state| state.as_str());
                format!("PR #{} {state}", pr.number)
            }),
            stage.proof.is_some().then(|| "proof recorded".to_owned()),
        ];
        let details: Vec<_> = details.into_iter().flatten().collect();
        format!(
            "{}{} {}: {}, {}",
            wave.unwrap_or_default(),
            stage_tag(index),
            stage.title,
            status(card, site).label(),
            details.join(", ")
        )
    };
    mission.stages.iter().enumerate().map(row).collect()
}
