//! The tour, as data. The view only draws what is here, and what can drift from the app is read from the app:
//!
//! - the steps of a mission come from [`MissionPhase::STEPS`],
//! - the services come from [`Service`], and [`TourStep::covering`] matches on it without a catch-all, so
//!   a new service doesn't compile until the tour says where it is covered,
//! - whether something is set up comes from the real settings.

use clawban_domain::mission::phase::MissionPhase;
use clawban_integrations::http::status::Service;

use crate::screens::settings::catalog::Section;

/// Every service, as the settings list them.
pub const SERVICES: [Service; 4] = [Service::T3, Service::Rex, Service::Linear, Service::Grafana];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TourStep {
    #[default]
    Welcome,
    Board,
    Captain,
    Minion,
    Mission,
    Linear,
    Agents,
    Notifications,
    Updates,
    Finish,
}

/// What the animation over the text shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Claw,
    Board,
    Captain,
    Minion,
    Mission,
    /// The claw waits while the user sets something up.
    Setup,
}

impl Scene {
    /// How long one loop takes, in seconds. The film plays each scene for this long.
    pub const fn period(self) -> f64 {
        match self {
            Self::Claw => 5.5,
            Self::Board => 5.0,
            Self::Captain => 9.0,
            Self::Minion => 7.0,
            Self::Mission => 10.0,
            Self::Setup => 3.0,
        }
    }

    /// Where in the loop the idea is clearest, from 0 to 1. Reduce Motion shows this moment, and the stills are of it.
    pub const fn still(self) -> f64 {
        match self {
            Self::Claw => 0.5,
            Self::Board => 0.9,
            Self::Captain => 0.85,
            Self::Minion => 0.7,
            Self::Mission => 0.8,
            Self::Setup => 0.0,
        }
    }
}

impl TourStep {
    pub const ALL: [Self; 10] = [
        Self::Welcome,
        Self::Board,
        Self::Captain,
        Self::Minion,
        Self::Mission,
        Self::Linear,
        Self::Agents,
        Self::Notifications,
        Self::Updates,
        Self::Finish,
    ];

    pub const fn scene(self) -> Scene {
        match self {
            Self::Welcome => Scene::Claw,
            Self::Board => Scene::Board,
            Self::Captain => Scene::Captain,
            Self::Minion => Scene::Minion,
            Self::Mission => Scene::Mission,
            Self::Linear | Self::Agents | Self::Notifications | Self::Updates | Self::Finish => {
                Scene::Setup
            }
        }
    }

    /// The part of the settings the user sets up in this step.
    pub const fn sets_up(self) -> Option<Section> {
        match self {
            Self::Linear => Some(Section::Linear),
            Self::Agents => Some(Section::T3),
            Self::Notifications => Some(Section::Notifications),
            Self::Updates => Some(Section::Updates),
            Self::Welcome
            | Self::Board
            | Self::Captain
            | Self::Minion
            | Self::Mission
            | Self::Finish => None,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Welcome => "Meet the claw",
            Self::Board => "A board is a Linear project",
            Self::Captain => "Your captain plans with you",
            Self::Minion => "Your minion runs the board",
            Self::Mission => "A mission is a big goal",
            Self::Linear => "Connect Linear",
            Self::Agents => "Pick who does the work",
            Self::Notifications => "Let it tap your shoulder",
            Self::Updates => "Updates and the beta",
            Self::Finish => "That's it",
        }
    }

    /// Short sentences in plain words; a test keeps them short.
    pub fn lines(self) -> Vec<String> {
        let own = |lines: &[&str]| lines.iter().map(|&line| line.to_owned()).collect();
        match self {
            Self::Welcome => own(&[
                "Clawban is a to-do board for you and a team of AI agents.",
                "The claw picks up a card. Whoever holds a card is working on it: you, when you drag it, or an agent.",
            ]),
            Self::Board => own(&[
                "Each board mirrors one project in Linear.",
                "Every Linear issue is a card. Move a card here and it moves in Linear too.",
            ]),
            Self::Captain => own(&[
                "The captain is an AI that lives on one board. It's the one you talk to.",
                "Say what you want. It makes the cards, and asks when it's stuck.",
            ]),
            Self::Minion => own(&[
                "The minion is the captain's helper. It does the boring part.",
                "It starts an agent on each card, watches them, and only bugs the captain when something needs you.",
            ]),
            Self::Mission => vec![
                "A mission is a goal too big for one card, like \"add dark mode\".".to_owned(),
                format!(
                    "You and the captain go through these steps, one at a time: {}.",
                    mission_steps().join(", ")
                ),
                "Nothing gets built until you say yes.".to_owned(),
            ],
            Self::Linear => own(&[
                "Sign in so your Linear projects show up as boards.",
                "No key to copy: it opens Linear in your browser.",
            ]),
            Self::Agents => vec![
                "Agents are the coding tools that do the work on a card.".to_owned(),
                format!(
                    "Clawban uses {}. Install one and it shows up here.",
                    agent_names().join(" or ")
                ),
            ],
            Self::Notifications => own(&[
                "Agents take a while. Clawban tells you when one needs you or is done.",
                "Allow notifications so you don't have to watch the board.",
            ]),
            Self::Updates => own(&[
                "Clawban can check for new versions and update itself.",
                "It waits until you've been away for a bit before restarting.",
                "Want new stuff sooner? Join the beta and get every build as soon as it's merged, before it's released.",
            ]),
            Self::Finish => own(&[
                "Everything else lives in Settings: look, Linear, agents, notifications.",
                "Make your first board, and say hi to the captain.",
            ]),
        }
    }

    /// The step that covers a service. The ones without (`None`) are found in Settings, which the last step says.
    pub const fn covering(service: Service) -> Option<Self> {
        match service {
            Service::T3 | Service::Rex => Some(Self::Agents),
            Service::Linear => Some(Self::Linear),
            Service::Grafana => None,
        }
    }

    /// Where it is in the tour.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|step| *step == self).unwrap_or(0)
    }
}

/// The steps of a mission by name.
pub fn mission_steps() -> Vec<&'static str> {
    MissionPhase::STEPS.map(MissionPhase::label).to_vec()
}

/// What happens in each step of a mission.
pub const fn what_happens(phase: MissionPhase) -> &'static str {
    match phase {
        MissionPhase::Proposed => "The captain suggests it.",
        MissionPhase::Planning => "You and the captain talk it through, one question at a time.",
        MissionPhase::Approve => "You read the plan and say yes.",
        MissionPhase::Build => "Agents build it, one card each.",
        MissionPhase::Checks => "Final checks run. Then it's done.",
        MissionPhase::Done => "All done.",
        MissionPhase::Cancelled => "Called off.",
    }
}

/// The tools agents run in, by name.
pub fn agent_names() -> Vec<&'static str> {
    SERVICES
        .into_iter()
        .filter(|service| TourStep::covering(*service) == Some(TourStep::Agents))
        .map(Service::name)
        .collect()
}

/// Whether the tour opens by itself: once, the first time the app starts.
pub const fn should_greet(seen: bool, is_demo: bool, is_testing: bool) -> bool {
    !seen && !is_demo && !is_testing
}
