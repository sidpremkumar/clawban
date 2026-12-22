//! Notes Clawban adds to what the user sends a coordinator, and to its own notifications. The chat hides them from the
//! user's own words, by their first line.

use super::super::build::NextWave;
use super::super::decisions::question_tag;
use super::super::model::Mission;
use super::super::notes::WaitingContinue;
use super::super::plan::stage_tag;
use crate::chat::text::one_line;

/// The first line of [`questions`].
pub const QUESTIONS_MARKER: &str = "[Clawban] Question cards still waiting";
/// The first line of [`continues`].
pub const CONTINUES_MARKER: &str = "[Clawban] Missions waiting on Continue";
/// The first line of [`board_questions`].
pub const BOARD_QUESTIONS_MARKER: &str = "[Clawban] Mission decisions waiting";

/// The questions a mission waits on, added to what the user sends its mate: an answer typed in the chat clears its
/// card too. Empty when none wait.
pub fn questions(m: &Mission) -> String {
    if m.questions.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = m
        .questions
        .iter()
        .enumerate()
        .map(|(i, q)| format!("- {} {}", question_tag(i), one_line(&q.question, 200)))
        .collect();
    format!(
        "\n\n{QUESTIONS_MARKER} on the user (don't re-ask them. If the message above answers one, record it with \
         clawban_update_mission {{decided: [{{question: \"Q1\", answer: their words}}]}}: it becomes the next decision \
         and the card goes away):\n{}",
        lines.join("\n")
    )
}

/// Every started mission's waiting questions, added to what the user sends the captain. Empty when none wait.
pub fn board_questions(missions: &[Mission]) -> String {
    let lines: Vec<String> = missions
        .iter()
        .filter(|m| m.phase.is_started())
        .flat_map(|m| m.questions.iter().enumerate().map(move |q| (m, q)))
        .map(|(m, (i, q))| {
            format!(
                "- mission \"{}\" (id {}) {} {}",
                m.title,
                m.id,
                question_tag(i),
                one_line(&q.question, 200)
            )
        })
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    format!(
        "\n\n{BOARD_QUESTIONS_MARKER} on the user, shown as cards in this chat (don't re-ask them. If the message above \
         answers one, record it with clawban_update_mission {{mission: \"<id>\", decided: [{{question: \"Q1\", answer: \
         their words}}]}}: Clawban passes it to that mission's mate and the card goes away. If they ask about one, help \
         them decide; the mission's mate has the detail, reach it with clawban_tell_mission_mate):\n{}",
        lines.join("\n")
    )
}

/// The missions waiting for a Continue, added to what the user sends a coordinator: they may say "go on" instead of
/// pressing the card. Empty when none wait.
pub fn continues(asks: &[WaitingContinue<'_>]) -> String {
    if asks.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = asks
        .iter()
        .map(|a| {
            let (m, stages) = (a.mission, &a.wave.stages);
            let named = |i: usize, limit| {
                format!(
                    "{} \"{}\"",
                    stage_tag(i),
                    one_line(&m.stages[i].title, limit)
                )
            };
            let target = match stages.as_slice() {
                [i] => named(*i, 120),
                many => format!(
                    "Wave {} ({})",
                    a.wave.number,
                    super::list(many.iter().map(|i| named(*i, 80)))
                ),
            };
            format!(
                "- mission \"{}\" (id {}): Continue to {target}",
                m.title, m.id
            )
        })
        .collect();
    format!(
        "\n\n{CONTINUES_MARKER} on the user, shown as a \"Continue to …\" card on the Board tab (don't tell them to go \
         press Continue: point them at the card, or ask them. If the message above tells you to go on, press it for them \
         with clawban_update_mission {{mission: \"<id>\", continue: \"S…\" or \"W…\"}}):\n{}",
        lines.join("\n")
    )
}

/// The notification when a paused build waits: what is ready, and what a Continue starts.
pub fn continue_note(m: &Mission, i: usize, next: &NextWave, merged: bool) -> String {
    format!(
        "{} \"{}\" is {}. Continue to {} when you're ready.",
        stage_tag(i),
        one_line(&m.stages[i].title, 80),
        if merged {
            "merged"
        } else {
            "ready to review and merge"
        },
        next.label()
    )
}

/// The title of that notification.
pub fn continue_title(m: &Mission) -> String {
    format!("Continue \"{}\"?", one_line(&m.title, 60))
}
