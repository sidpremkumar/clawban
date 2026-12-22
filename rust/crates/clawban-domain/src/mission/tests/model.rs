//! From `MissionTests`: the model, finding a mission, and data saved by older versions.

use super::super::model::{self, MissionDraft, Proposal};
use super::super::phase::MissionAutonomy;
use super::super::plan::{MissionStage, StageSize};
use super::super::proof::ProofSource;
use super::super::step::MissionEvent;
use super::super::strings::planning;
use super::super::{Mission, MissionPhase, decisions};
use super::world::{World, decision, has, mission, mission_in, question, strings};
use crate::board::column::ColumnRole;
use crate::board::fixtures;
use crate::ids::{CanvasId, StageId};

fn answer(m: &mut Mission, i: usize, text: &str) -> Option<decisions::MissionDecision> {
    let id = m.questions[i].id;
    m.answer(id, text, fixtures::T0)
}

fn saved(m: &Mission) -> Mission {
    serde_json::from_str(&serde_json::to_string(m).unwrap()).unwrap()
}

const OLD: &str =
    r#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline","goal":"Works offline"}"#;

#[test]
fn answers_are_numbered_in_the_users_words() {
    let mut m = mission_in(MissionPhase::Planning, "Offline");
    m.questions = vec![question("Which edit wins?"), question("How many trails?")];
    let first = m.questions[0].id;
    let d1 = answer(&mut m, 0, "  Ask on conflict  ").unwrap();
    assert_eq!(d1.tag(), "D1");
    assert_eq!(d1.answer, "Ask on conflict");
    assert_eq!(answer(&mut m, 0, "50").unwrap().tag(), "D2");
    assert!(m.questions.is_empty());
    let again = m.answer(first, "again", fixtures::T0);
    assert_eq!(again, None, "a question is answered once");
}

#[test]
fn a_blank_answer_changes_nothing() {
    let mut m = mission("t", "g");
    m.questions = vec![question("?")];
    assert_eq!(answer(&mut m, 0, "   "), None);
    assert_eq!(m.questions.len(), 1);
}

#[test]
fn find_by_id_title_or_the_only_open_mission() {
    let a = mission("Offline mode", "Saved trails work offline");
    let b = mission("Search overhaul", "Faster search");
    let find =
        |name: Option<&str>, all: &[Mission], live| model::find(name, all, live).map(|m| m.id);
    let mut both = vec![a.clone(), b.clone()];
    assert_eq!(find(None, std::slice::from_ref(&a), None), Some(a.id));
    assert_eq!(find(None, &both, None), None, "two open: be specific");
    assert_eq!(find(None, &both, Some(b.id)), Some(b.id), "the live one");
    assert_eq!(find(Some("offline"), &both, None), Some(a.id));
    assert_eq!(find(Some(&b.id.to_string()), &both, None), Some(b.id));
    both[1].phase = MissionPhase::Cancelled;
    let only = find(None, &both, None);
    assert_eq!(only, Some(a.id), "a cancelled mission isn't open");
}

#[test]
fn progress_counts_cards_in_done_columns() {
    let board = fixtures::personal_board("B");
    let m = mission("t", "g");
    let mut cards = vec![
        fixtures::card_in(&board, ColumnRole::Done, "a"),
        fixtures::card_in(&board, ColumnRole::Todo, "b"),
        fixtures::card_in(&board, ColumnRole::Done, "other mission"),
    ];
    cards[0].mission_id = Some(m.id);
    cards[1].mission_id = Some(m.id);
    let p = model::progress(m.id, &cards, &board);
    assert_eq!((p.done, p.total), (1, 2));
}

#[test]
fn messages_carry_what_the_mate_needs() {
    let mut m = mission_in(MissionPhase::Planning, "Offline");
    m.notes = Some("TRL-12 first".to_owned());
    m.decisions = vec![decision(1, "Which wins?", "Ask on conflict")];
    has(&planning::started(&m), &["don't create cards"]);
    let focus = planning::focus(&m, Some(&mission("Search", "x")));
    has(
        &focus,
        &[
            "save where \"Search\" stands",
            "D1 Ask on conflict",
            "TRL-12 first",
        ],
    );
    has(&planning::answered(&m, &m.decisions[0]), &["Decision D1"]);
}

#[test]
fn missions_survive_a_save_and_reload() {
    let mut m = mission_in(MissionPhase::Planning, "Offline");
    m.agent_defaults = strings(&["50 trails"]);
    assert_eq!(saved(&m), m);
    // And one with everything a build adds.
    let mut w = World::checking(true);
    w.m.questions = vec![question("Keep the legacy route?")];
    assert_eq!(saved(&w.m), w.m);
}

#[test]
fn starting_a_mission_proposes_it_and_waits_for_the_user() {
    let draft = MissionDraft {
        goal: "Saved trails work offline".to_owned(),
        autonomy: Some(MissionAutonomy::RunToEnd),
        ..MissionDraft::default()
    };
    let propose = |goal: &str, all: &[Mission]| {
        let draft = MissionDraft {
            goal: goal.to_owned(),
            ..draft.clone()
        };
        match draft.propose(all, "Trailhead", fixtures::mission_id(), fixtures::T0) {
            Ok(Proposal::New(m)) => Ok(Some(*m)),
            Ok(Proposal::AlreadyThere(_)) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    };
    let m = propose(&draft.goal, &[]).unwrap().unwrap();
    assert_eq!(
        m.phase,
        MissionPhase::Proposed,
        "nothing starts until the user says so"
    );
    assert_eq!(m.autonomy, MissionAutonomy::RunToEnd);
    assert_eq!(m.title, "Saved trails work offline");
    let again = propose("saved trails work offline!", std::slice::from_ref(&m));
    assert_eq!(again, Ok(None), "the same goal isn't proposed twice");

    has(&propose(" ", &[]).unwrap_err(), &["Missing `goal`"]);
    let full: Vec<Mission> = (0..model::OPEN_LIMIT)
        .map(|i| mission("t", &format!("goal {i}")))
        .collect();
    has(
        &propose("one more", &full).unwrap_err(),
        &["\"Trailhead\" already has 8 open missions"],
    );
}

#[test]
fn a_missions_canvas_survives_a_save_and_old_data_loads() {
    let mut m = mission("T", "G");
    m.canvas_id = Some(CanvasId::from("c-1"));
    assert_eq!(saved(&m).canvas_id, m.canvas_id);
    let old: Mission = serde_json::from_str(OLD).unwrap();
    assert_eq!(old.canvas_id, None);
}

#[test]
fn a_mission_saved_before_the_base_branch_still_decodes_and_the_field_round_trips() {
    let mut m: Mission = serde_json::from_str(OLD).unwrap();
    assert_eq!(m.base_branch, None);
    m.base_branch = Some("feat/x".to_owned());
    assert_eq!(saved(&m).base_branch.as_deref(), Some("feat/x"));
}

#[test]
fn old_saved_missions_still_load() {
    let json = r#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline","goal":"g","phase":"planning"}"#;
    let m: Mission = serde_json::from_str(json).unwrap();
    assert_eq!(m.phase, MissionPhase::Planning);
    assert!(m.stages.is_empty());
    assert_eq!(m.autonomy, MissionAutonomy::PauseEachStage);
}

#[test]
fn old_saved_stages_without_build_fields_still_decode() {
    let json = r#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline","goal":"g","phase":"build","stages":[
        {"id":"7F9619FF-8B86-D011-B42D-00C04FC964FF","title":"S","brief":"b","cardID":"8F9619FF-8B86-D011-B42D-00C04FC964FF"}]}"#;
    let m: Mission = serde_json::from_str(json).unwrap();
    let [stage] = m.stages.as_slice() else {
        panic!("one stage")
    };
    assert!(stage.card_id.is_some());
    assert_eq!(stage.proof, None);
    assert_eq!(stage.checkpoint_at, None);
    assert_eq!(stage.continued_at, None);
    assert_eq!(stage.merged_note_at, None);
    assert!(!stage.proof_from_pr());
}

#[test]
fn old_saved_proof_without_a_source_counts_as_the_mates() {
    let json = r#"{"id":"7F9619FF-8B86-D011-B42D-00C04FC964FF","title":"S","brief":"b","proof":"Saw it, /tmp/s.png"}"#;
    let stage: MissionStage = serde_json::from_str(json).unwrap();
    let proof = stage.shown_proof().unwrap();
    assert_eq!(
        proof.source,
        ProofSource::Coordinator,
        "so it is never replaced"
    );
    assert_eq!(proof.proved_at, None);
}

#[test]
fn stage_graph_fields_are_backward_compatible_in_saved_data() {
    let json = r#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Legacy","brief":"b"}"#;
    let old: MissionStage = serde_json::from_str(json).unwrap();
    assert_eq!(
        (&old.deps, &old.write_scopes, old.size),
        (&None, &None, None)
    );

    let dep = StageId::random_from([7; 16]);
    let mut stage = MissionStage::new(StageId::random_from([8; 16]), "Parallel", "b");
    stage.deps = Some(vec![dep]);
    stage.write_scopes = Some(strings(&[
        "Sources/Foo/*.swift",
        "new: Sources/Foo/Bar.swift",
    ]));
    stage.size = Some(StageSize::Medium);
    let json = serde_json::to_string(&stage).unwrap();
    has(
        &json,
        &["\"depStageIDs\"", "\"writeScopes\"", "\"size\":\"M\""],
    );
    assert_eq!(serde_json::from_str::<MissionStage>(&json).unwrap(), stage);
}

#[test]
fn filter_keeps_only_that_missions_cards_and_none_keeps_all() {
    let board = fixtures::personal_board("B");
    let (m, other) = (mission("t", "g"), mission("o", "g"));
    let card = |title, mission: Option<&Mission>| {
        let mut card = fixtures::card_in(&board, ColumnRole::Todo, title);
        card.mission_id = mission.map(|m| m.id);
        card
    };
    let cards = [
        card("a", Some(&m)),
        card("b", Some(&other)),
        card("no mission", None),
    ];
    let titles = |mission| {
        let kept = model::filter(&cards, mission);
        kept.iter().map(|c| c.title.clone()).collect::<Vec<_>>()
    };
    assert_eq!(titles(Some(m.id)), ["a"]);
    assert_eq!(titles(None), ["a", "b", "no mission"]);
}

#[test]
fn board_filter_only_names_an_open_mission() {
    let all = [
        mission_in(MissionPhase::Build, "open"),
        mission_in(MissionPhase::Done, "done"),
        mission_in(MissionPhase::Proposed, "proposed"),
    ];
    let named = |id| model::board_filter(id, &all).map(|m| m.id);
    assert_eq!(named(Some(all[0].id)), Some(all[0].id));
    assert_eq!(named(Some(all[1].id)), None);
    assert_eq!(named(Some(all[2].id)), None);
    assert_eq!(named(None), None);
    assert_eq!(named(Some(fixtures::mission_id())), None);
}

#[test]
fn the_facts_the_board_needs_come_from_the_mission() {
    let mut w = World::building(MissionAutonomy::PauseEachStage);
    w.m.base_branch = Some("feat/offline".to_owned());
    w.m.canvas_id = Some(CanvasId::from("c-1"));
    w.pr(0, crate::pr::PrState::Open);
    let facts = w.m.facts(&w.site());
    assert_eq!((facts.id, &facts.title), (w.m.id, &w.m.title));
    assert_eq!(facts.base_branch, w.m.base_branch);
    assert_eq!(facts.canvas_id, w.m.canvas_id);
    let cards: Vec<_> = w.cards.iter().map(|c| Some(c.id)).collect();
    assert_eq!(facts.stage_cards, cards);
    let ask = facts.continue_ask.unwrap();
    assert_eq!((ask.wave, ask.stages), (2, vec![1]));
    assert!(facts.questions.is_empty());

    w.run(MissionEvent::DecisionAsked(decisions::QuestionDraft {
        question: "Which format?".to_owned(),
        ..Default::default()
    }))
    .unwrap();
    let facts = w.m.facts(&w.site());
    assert_eq!(facts.questions[0].question, "Which format?");
    assert_eq!(
        facts.continue_ask, None,
        "no Continue while a decision waits"
    );
}
