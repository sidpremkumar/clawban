//! Where the claw puts the answers down: how the mission's mate is, in a pill.

use clawban_domain::mission::Mission;
use clawban_domain::mission::phase::MissionPhase;
use clawban_kit::board::agent_claw;
use clawban_kit::effects::{done_spark, pulse_dot};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{icons, status_dot};
use rune::{El, row};

use super::super::parts::small_glyph;
use crate::screens::captain::subject::Subject;
use crate::shell::state::AppState;

/// What the mate is doing, from its chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mate {
    pub is_sending: bool,
    pub is_working: bool,
    pub is_waiting: bool,
}

impl Mate {
    pub fn of(app: &AppState, chat: &Subject) -> Self {
        use clawban_integrations::t3::transcript::RunState;
        let chat = app.chats().and_then(|chats| chats.get(chat.thread()));
        chat.map_or_else(Self::default, |chat| Self {
            is_sending: chat.is_sending(),
            is_working: chat.facts.run == RunState::Running,
            is_waiting: chat.is_waiting(),
        })
    }

    pub const fn is_active(self) -> bool {
        self.is_sending || self.is_working
    }
}

/// "Mate · D5".
fn words(mission: &Mission, mate: Mate) -> String {
    let word = if mate.is_sending {
        "sending".to_owned()
    } else if mate.is_working {
        "updating".to_owned()
    } else if !mission.questions.is_empty() {
        format!("D{}", mission.next_decision_number())
    } else if mission.phase == MissionPhase::Approve {
        "approve".to_owned()
    } else {
        "ready".to_owned()
    };
    format!("Mate · {word}")
}

pub fn view(app: &AppState, theme: &Theme, mission: &Mission, chat: &Subject) -> El {
    let p = &theme.p;
    let Some(claw) = app.missions().map(|missions| &missions.bench.claw) else {
        return row();
    };
    let mate = Mate::of(app, chat);
    let asks = !mission.questions.is_empty() || mate.is_waiting;
    let (is_delivering, note) = (claw.is_delivering(), claw.note());
    let has_arrived = !is_delivering && note.is_some();
    let size = theme.t.scaled(12.0);
    let (tint, ink, mark) = if is_delivering {
        (p.accent, p.text, agent_claw(p.accent, size, true))
    } else if has_arrived {
        let check = small_glyph(theme, &icons::CHECK_CIRCLE_FILL, p.green);
        (p.green, p.green, check)
    } else if mate.is_active() {
        (p.blue, p.text, agent_claw(p.blue, size, true))
    } else if asks {
        (p.amber, p.amber_text, pulse_dot(p.amber, 6.0))
    } else {
        (p.text_faint, p.text_dim, status_dot(p.text_faint, 6.0))
    };
    let is_quiet = !is_delivering && !has_arrived && !mate.is_active() && !asks;
    let (fill, border) = if is_quiet {
        (p.card.color(), p.hairline_strong.color())
    } else {
        let fill = if p.dark { 0.13 } else { 0.10 };
        (tint.faded(fill), tint.faded(0.35))
    };
    let words = note.unwrap_or_else(|| words(mission, mate));
    let pill = row()
        .center_y()
        .gap(5.0)
        .px(7.0)
        .py(3.0)
        .radius(radius::SM)
        .fill(fill)
        .border(0.75, border)
        .child(mark.a11y_hidden())
        .child(theme.text(words.clone(), TypeRole::Micro, ink));
    row()
        .key("mate-bay")
        .role("status")
        .label(words)
        .help("Answers you lock are delivered here to the mission's mate")
        .drawn_rect_into(&claw.bay)
        .child(done_spark(theme, pill, claw.arrivals))
}

#[cfg(test)]
mod tests {
    use clawban_domain::ids::{MissionId, QuestionId};
    use clawban_domain::mission::decisions::MissionQuestion;
    use clawban_domain::time::Timestamp;

    use super::*;

    #[test]
    fn the_bay_says_what_the_mate_does_before_what_it_waits_for() {
        let now = Timestamp::from_unix(0);
        let mut mission = Mission::new(MissionId::from_bytes([1; 16]), "Lake", "g", now);
        let idle = Mate::default();
        mission.phase = MissionPhase::Planning;
        assert_eq!(words(&mission, idle), "Mate · ready");
        mission.phase = MissionPhase::Approve;
        assert_eq!(words(&mission, idle), "Mate · approve");
        let id = QuestionId::from_bytes([2; 16]);
        mission.questions = vec![MissionQuestion::new(id, "Cap?", now)];
        assert_eq!(words(&mission, idle), "Mate · D1");
        let working = Mate {
            is_working: true,
            ..idle
        };
        assert_eq!(words(&mission, working), "Mate · updating");
        let sending = Mate {
            is_sending: true,
            ..working
        };
        assert_eq!(words(&mission, sending), "Mate · sending");
    }
}
