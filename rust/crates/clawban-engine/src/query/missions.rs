//! Where a mission stands.

use std::collections::BTreeMap;

use clawban_domain::board::Board;
use clawban_domain::board::mission_facts::MissionFacts;
use clawban_domain::card::Card;
use clawban_domain::ids::MissionId;
use clawban_domain::mission::Mission;
use clawban_domain::mission::build::{
    NextWave, StageStatus, continue_ask, pull_request, stage_card, status,
};
use clawban_domain::mission::model::{Progress, progress};
use clawban_domain::mission::plan::MissionStage;
use clawban_domain::mission::proof::{open_head, stale_acceptance};
use clawban_domain::pr::PullRequestRef;

use super::{Seen, View, site};

#[derive(Clone, Debug)]
pub struct MissionState<'v> {
    pub board: &'v Board,
    pub mission: &'v Mission,
    pub facts: MissionFacts,
    /// The board shows this one: its chat is the one that opens.
    pub is_live: bool,
    pub stages: Vec<StageState<'v>>,
    /// Its cards that are done, of all its cards.
    pub progress: Progress,
    /// The wave that waits for the user to press Continue.
    pub waits_on_continue: Option<NextWave>,
    /// "abc1234 → def5678" for each criterion with commits newer than its proof, by id in capitals.
    pub stale_criteria: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct StageState<'v> {
    pub stage: &'v MissionStage,
    /// `None` before approval, and once it was deleted.
    pub card: Option<&'v Card>,
    pub status: StageStatus,
    /// The open pull request, else the newest.
    pub pull: Option<&'v PullRequestRef>,
    /// "abc1234 → def5678" once there are commits newer than its proof.
    pub stale: Option<String>,
}

impl View {
    pub fn mission_state<'v>(&'v self, id: MissionId, seen: Seen<'v>) -> Option<MissionState<'v>> {
        let (board, mission) = self.mission(id)?;
        let site = site(&self.work, board, seen);
        let stages = mission.stages.iter().map(|stage| {
            let card = stage_card(stage, &site);
            StageState {
                stage,
                card,
                status: status(card, &site),
                pull: pull_request(card),
                stale: stage.stale_diff(open_head(stage, card, &site)),
            }
        });
        Some(MissionState {
            board,
            mission,
            facts: mission.facts(&site),
            is_live: board.live_mission_id == Some(id),
            stages: stages.collect(),
            progress: progress(id, self.work.cards.on(board.id), board),
            waits_on_continue: continue_ask(mission, &site),
            stale_criteria: stale_acceptance(mission, &site),
        })
    }
}
