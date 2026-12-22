use clawban_domain::ids::{BoardId, MissionId};
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::build::NoteKind;
use clawban_domain::mission::checks::{CheckKind, CheckState, RunBy};
use clawban_domain::mission::decisions::{MAX_OPTIONS, PENDING_LIMIT};
use clawban_domain::mission::model::Mission;
use clawban_domain::mission::phase::{MissionAutonomy, MissionPhase};
use clawban_domain::mission::plan::MAX_STAGES;
use clawban_domain::mission::review::MissionVerdict;
use clawban_domain::pr::PrDetails;
use clawban_engine::command::{MissionCommand, Observed};
use clawban_engine::ports::fakes::{FakeLookups, Quiet};

use super::*;
use crate::testing::thread;

pub(super) const BRIEF: &str = "**Goal** Store saved trails on the device so they open offline.\n**Context** Mission Offline mode, \
    D1.\n**Steps** 1. Add TrailCache in Sources/Trails/TrailCache.swift. 2. Write each saved trail to it on save. 3. Read \
    from it when the network is down.\n**Done when**\n- [ ] A saved trail opens in airplane mode\n**Verify** Run the app, \
    save a trail, turn on airplane mode, open it.\n**Out of scope** Sync.\n**Proof** Run the app, save a trail, go offline, \
    open it; save a screenshot of the trail open to /tmp/offline.png.";

const CAPTAIN: From<'_> = From::T3("mate-1");
const MINION: From<'_> = From::T3("minion-1");

/// A board with a captain, and perhaps a minion.
fn crewed(rig: &Rig, has_minion: bool) -> BoardId {
    let board = rig.board("Trailhead");
    rig.captain(board, thread("mate-1"));
    if has_minion {
        rig.minion(board, thread("minion-1"));
    }
    board
}

fn now(rig: &Rig, id: MissionId) -> Mission {
    rig.engine.view().mission(id).unwrap().1.clone()
}

/// Something the user or the app does in a mission.
#[track_caller]
fn happen(rig: &Rig, board: BoardId, mission: MissionId, event: MissionEvent) {
    rig.run(MissionCommand::Step {
        board,
        mission,
        event: Box::new(event),
        seen: Box::new(Observed::default()),
    });
}

/// A mission the user is planning with its captain.
fn planning(rig: &Rig, board: BoardId, goal: &str) -> MissionId {
    let id = rig.mission(board, goal);
    let autonomy = MissionAutonomy::PauseEachStage;
    happen(rig, board, id, MissionEvent::PlanningStarted { autonomy });
    id
}

fn plan(stages: usize) -> Value {
    let stage = |n| json!({"title": format!("Stage {n}"), "brief": BRIEF});
    let stages: Vec<_> = (1..=stages).map(stage).collect();
    json!({"summary": "Cache first (D1), then the offline banner.", "stages": stages, "agent_defaults": ["50 trails"]})
}

/// A mission of three stages the user has approved.
fn building(rig: &Rig, board: BoardId) -> MissionId {
    let id = planning(rig, board, "Saved trails work offline");
    rig.ok(CAPTAIN, "clawban_submit_plan", plan(3));
    let approved = MissionEvent::Approved { skip_review: true };
    happen(rig, board, id, approved);
    id
}

/// Gives stage `i` an agent with a pull request.
fn pull(rig: &Rig, mission: MissionId, i: usize, state: PrState) {
    let card = now(rig, mission).stages[i].card_id.unwrap();
    rig.agent(card, |agent| {
        agent.status = AgentStatus::Completed;
        let number = 40 + i as u64;
        agent.pull_requests = vec![PullRequestRef {
            number,
            url: format!("https://github.com/demo/trailhead/pull/{number}"),
            state: Some(state),
            repository: None,
        }];
    });
}

/// A mission whose stages have all merged, in its closing checks.
fn checking(rig: &Rig, board: BoardId) -> MissionId {
    let id = building(rig, board);
    for i in 0..3 {
        pull(rig, id, i, PrState::Merged);
    }
    let told = MissionEvent::NoteDelivered(NoteKind::AllMerged);
    happen(rig, board, id, told);
    let by = if rig.engine.view().board(board).unwrap().minion.is_some() {
        RunBy::Minion
    } else {
        RunBy::Coordinator
    };
    happen(rig, board, id, MissionEvent::ChecksRequested { by });
    assert_eq!(now(rig, id).phase, MissionPhase::Checks);
    id
}

fn report(rig: &Rig, from: From<'_>, check: &str, result: &str, summary: &str) -> Reply {
    let args = json!({"board": "Trailhead", "check": check, "result": result, "summary": summary});
    rig.call(from, "clawban_check_result", args)
}

#[test]
fn a_captain_proposes_a_mission_once_and_the_user_starts_it() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let goal = json!({"goal": "Saved trails work offline", "autonomy": "run_to_end"});
    let answer = rig.ok(CAPTAIN, "clawban_start_mission", goal);
    assert!(below(&answer).starts_with("Proposed mission \"Saved trails work offline\"."));
    let missions = rig.engine.view().missions_on(board).to_vec();
    let [mission] = missions.as_slice() else {
        panic!("{missions:?}");
    };
    assert_eq!(mission.phase, MissionPhase::Proposed);
    assert_eq!(mission.autonomy, MissionAutonomy::RunToEnd);
    assert_eq!(data(&answer)["id"], mission.id.to_string());

    let again = json!({"goal": "saved trails work offline!"});
    let answer = rig.ok(CAPTAIN, "clawban_start_mission", again);
    assert!(
        below(&answer).starts_with("That mission already exists"),
        "{answer}"
    );
    assert_eq!(rig.engine.view().missions_on(board).len(), 1);
}

#[test]
fn only_the_captain_runs_missions() {
    let rig = Rig::new();
    let board = crewed(&rig, true);
    rig.board("Alone");
    let other = rig.board("Other");
    rig.captain(other, thread("mate-2"));
    let goal = |board: &str| json!({"goal": "x", "board": board});
    for from in [From::T3("some-card-agent"), MINION, From::T3("mate-2")] {
        let said = rig.refused(from, "clawban_start_mission", goal("Trailhead"));
        let why =
            "clawban_start_mission is for \"Trailhead\"'s captain: the thread the user talks to.";
        assert_eq!(said, why);
    }
    let said = rig.refused(From::User, "clawban_start_mission", goal("Alone"));
    assert_eq!(said, "\"Alone\" has no captain; missions run through it.");
    assert!(rig.engine.view().missions_on(board).is_empty());
    // The user's own chat may.
    rig.ok(From::User, "clawban_start_mission", goal("Trailhead"));
}

#[test]
fn the_user_is_asked_only_while_planning_and_three_things_at_most() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = rig.mission(board, "Saved trails work offline");
    let ask = |args: Value| rig.call(CAPTAIN, "clawban_mission_ask", args);
    assert!(ask(json!({"question": "Which edit wins?"})).is_error);

    let autonomy = MissionAutonomy::PauseEachStage;
    happen(&rig, board, id, MissionEvent::PlanningStarted { autonomy });
    let options = ["Last write", "Ask", "Merge", "Other", "Fifth"];
    let asked =
        ask(json!({"question": "Which edit wins?", "options": options, "blocks": "TRL-12"}));
    assert!(
        asked.text.contains("\"Decision D1\" message"),
        "{}",
        asked.text
    );
    let question = marked(&asked.text, "Which edit wins?");
    assert_eq!(data(&asked.text)["question"], question);
    let question = &now(&rig, id).questions[0];
    assert_eq!(question.options.len(), MAX_OPTIONS);
    assert_eq!(question.blocks.as_deref(), Some("TRL-12"));

    let again = ask(json!({"question": "which edit wins"}));
    assert!(!again.is_error);
    assert!(below(&again.text).starts_with("The user already has that question"));
    assert_eq!(now(&rig, id).questions.len(), 1);
    for n in 0..5 {
        ask(json!({"question": format!("Q{n}")}));
    }
    assert_eq!(now(&rig, id).questions.len(), PENDING_LIMIT);
}

#[test]
fn a_missions_base_branch_is_set_checked_and_cleared() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = rig.mission(board, "Saved trails work offline");
    let base = |branch: &str| {
        let args = json!({"base_branch": branch});
        rig.call(CAPTAIN, "clawban_update_mission", args)
    };
    assert!(!base(" feat/offline-trails ").is_error);
    let read = rig.ok(CAPTAIN, "clawban_update_mission", json!({}));
    assert_eq!(data(&read)["base_branch"], "feat/offline-trails");
    for bad in ["--upload-pack=x", "a b", "feat/..x"] {
        assert!(base(bad).is_error, "{bad}");
        let kept = now(&rig, id).base_branch;
        assert_eq!(kept.as_deref(), Some("feat/offline-trails"));
    }
    assert!(!base("").is_error);
    assert_eq!(now(&rig, id).base_branch, None);
}

#[test]
fn an_update_keeps_notes_defaults_and_cards() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = rig.mission(board, "Saved trails work offline");
    let card = rig.card(board, "Offline storage", "");
    let args = json!({"notes": "TRL-12 first", "agent_defaults": ["50 trails", "Wi-Fi only"],
                      "add_cards": ["Offline storage"]});
    rig.ok(CAPTAIN, "clawban_update_mission", args);
    let mission = now(&rig, id);
    assert_eq!(mission.notes.as_deref(), Some("TRL-12 first"));
    assert_eq!(mission.agent_defaults, ["50 trails", "Wi-Fi only"]);
    assert!(mission.decisions.is_empty());
    let of = || rig.engine.view().card(card).unwrap().mission_id;
    assert_eq!(of(), Some(id));

    // One bad part, and nothing of the call holds.
    let bad =
        json!({"notes": "changed", "remove_cards": ["Offline storage"], "base_branch": "a b"});
    rig.refused(CAPTAIN, "clawban_update_mission", bad);
    assert_eq!(of(), Some(id));
    assert_eq!(now(&rig, id).notes.as_deref(), Some("TRL-12 first"));

    let remove = json!({"remove_cards": ["Offline storage"]});
    rig.ok(CAPTAIN, "clawban_update_mission", remove);
    assert_eq!(of(), None);
}

#[test]
fn a_card_is_in_one_mission_at_most() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let offline = planning(&rig, board, "Offline");
    planning(&rig, board, "Search");
    let card = rig.card(board, "Shared", "");
    let add = |mission: &str| json!({"mission": mission, "add_cards": ["Shared"]});
    rig.ok(CAPTAIN, "clawban_update_mission", add("Offline"));
    let said = rig.refused(CAPTAIN, "clawban_update_mission", add("Search"));
    assert!(
        said.contains("already belongs to another mission"),
        "{said}"
    );
    let of = rig.engine.view().card(card).unwrap().mission_id;
    assert_eq!(of, Some(offline));
}

#[test]
fn what_only_the_user_decides_is_refused_over_mcp() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    rig.mission(board, "Offline");
    for (key, why) in [
        (
            "approve_amendment",
            "only be approved or rejected by the user",
        ),
        (
            "resolve_amendment",
            "only be approved or rejected by the user",
        ),
        (
            "amendment_approval",
            "only be approved or rejected by the user",
        ),
        ("amendments", "only be approved or rejected by the user"),
        ("original_plan_digest", "managed exclusively by Clawban"),
        ("effective_plan_digest", "managed exclusively by Clawban"),
        ("frozen_at", "managed exclusively by Clawban"),
    ] {
        for from in [CAPTAIN, From::User] {
            let args = json!({"board": "Trailhead", key: 1, "title": "Changed"});
            let said = rig.refused(from, "clawban_update_mission", args);
            assert!(said.contains(why), "{key}: {said}");
        }
    }
    assert_eq!(rig.engine.view().missions_on(board)[0].title, "Offline");
}

#[test]
fn a_mate_has_its_own_mission_only() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let offline = planning(&rig, board, "Offline");
    let search = planning(&rig, board, "Search overhaul");
    rig.mate(board, offline, thread("offline-mate"));
    let mate = From::T3("offline-mate");

    rig.ok(
        mate,
        "clawban_mission_ask",
        json!({"question": "Which edit wins?"}),
    );
    assert_eq!(now(&rig, offline).questions.len(), 1);
    let other = json!({"question": "Q", "mission": search.to_string()});
    let said = rig.refused(mate, "clawban_mission_ask", other);
    assert!(
        said.starts_with("You are the mate for \"Offline\" only;"),
        "{said}"
    );
    let other = json!({"mission": "Search overhaul", "notes": "mine now"});
    rig.refused(mate, "clawban_update_mission", other);
    assert_eq!(now(&rig, search).notes, None);
    rig.ok(
        mate,
        "clawban_update_mission",
        json!({"notes": "new notes"}),
    );
    assert_eq!(now(&rig, offline).notes.as_deref(), Some("new notes"));
    let said = rig.refused(
        mate,
        "clawban_start_mission",
        json!({"goal": "Something new"}),
    );
    assert!(said.starts_with("clawban_start_mission is for the board's captain."));
}

#[test]
fn an_answer_the_user_typed_is_recorded() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = planning(&rig, board, "Services authenticate to each other");
    for question in ["Which token lifetime?", "Rotate keys how?"] {
        rig.ok(
            CAPTAIN,
            "clawban_mission_ask",
            json!({"question": question}),
        );
    }
    let decide = |question: Value, answer: &str| {
        let args = json!({"decided": [{"question": question, "answer": answer}]});
        rig.call(CAPTAIN, "clawban_update_mission", args)
    };
    let rotate = now(&rig, id).questions[1].id;
    assert!(decide(json!(rotate), " ").is_error);
    assert!(
        decide(json!("Q3"), "x")
            .text
            .contains("No waiting question")
    );
    let said = decide(json!("q2"), "Monthly, by hand");
    assert!(said.text.contains("Recorded D1"), "{}", said.text);
    let mission = now(&rig, id);
    assert_eq!(mission.questions[0].question, "Which token lifetime?");
    assert_eq!(mission.questions.len(), 1);
    assert_eq!(mission.decisions[0].question, "Rotate keys how?");
    assert_eq!(mission.decisions[0].answer, "Monthly, by hand");

    assert!(decide(json!(1), " ").is_error);
    assert!(!decide(json!("which token LIFETIME?"), "1 hour").is_error);
    let tags: Vec<_> = now(&rig, id).decisions.iter().map(|d| d.tag()).collect();
    assert_eq!(tags, ["D1", "D2"]);
    assert!(decide(json!("Q1"), "again").is_error);
    rig.refused(CAPTAIN, "clawban_update_mission", json!({"decided": "Q1"}));
}

#[test]
fn a_missions_mate_hears_what_the_user_told_the_captain() {
    let rig = Rig::live(FakeLookups::default());
    let board = crewed(&rig, false);
    let id = rig.mission(board, "Lake");
    rig.mate(board, id, thread("lake-mate"));
    let autonomy = MissionAutonomy::PauseEachStage;
    happen(&rig, board, id, MissionEvent::PlanningStarted { autonomy });
    let question = json!({"question": "What cap should prod get?"});
    rig.ok(CAPTAIN, "clawban_mission_ask", question);
    let args =
        json!({"mission": id.to_string(), "decided": [{"question": "Q1", "answer": "16GB"}]});
    let answer = rig.ok(CAPTAIN, "clawban_update_mission", args);
    assert!(
        answer.contains("Passed on to the mission's mate"),
        "{answer}"
    );
    let text = "[Clawban] Decision D1 on mission \"Lake\" (the user's words): What cap should prod get? -> 16GB";
    let sent = told(&rig, text);
    assert_eq!(sent, "lake-mate");
}

/// Who is told `text`.
#[track_caller]
fn told(rig: &Rig, text: &str) -> String {
    let sent = rig.all_sent();
    let found = sent.iter().find(|(_, said)| said.contains(text));
    let (to, _) = found.unwrap_or_else(|| panic!("nobody got {text}: {sent:?}"));
    to.clone()
}

#[test]
fn a_plan_waits_for_the_user_and_the_minion_is_asked_to_review_it() {
    let rig = Rig::live(FakeLookups::default());
    let board = crewed(&rig, true);
    let id = planning(&rig, board, "Offline mode");
    let answer = rig.ok(CAPTAIN, "clawban_submit_plan", plan(2));
    assert!(answer.contains("The minion is vetting it"), "{answer}");
    let mission = now(&rig, id);
    assert_eq!(mission.phase, MissionPhase::Approve);
    let titles: Vec<_> = mission.stages.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Stage 1", "Stage 2"]);
    assert_eq!(mission.agent_defaults, ["50 trails"]);
    assert_eq!(rig.engine.view().cards_on(board).count(), 0);
    assert_eq!(told(&rig, "S1 Stage 1"), "minion-1");
}

#[test]
fn a_dry_run_says_that_nobody_was_told() {
    let rig = Rig::dry_run(Quiet::default());
    let board = crewed(&rig, true);
    let id = rig.mission(board, "Lake");
    rig.mate(board, id, thread("lake-mate"));
    let autonomy = MissionAutonomy::PauseEachStage;
    happen(&rig, board, id, MissionEvent::PlanningStarted { autonomy });
    rig.ok(
        CAPTAIN,
        "clawban_mission_ask",
        json!({"question": "Which region?"}),
    );
    let args = json!({"decided": [{"question": "Q1", "answer": "Here"}]});
    let answer = rig.ok(CAPTAIN, "clawban_update_mission", args);
    assert!(
        answer.contains("This is a dry run, so nobody was told."),
        "{answer}"
    );
    assert!(!answer.contains("Passed on"), "{answer}");
    let answer = rig.ok(CAPTAIN, "clawban_submit_plan", plan(1));
    assert!(
        answer.contains("this is a dry run, and nothing is sent"),
        "{answer}"
    );
    let verdict = json!({"verdict": "pass", "summary": "Fine"});
    let answer = rig.ok(MINION, "clawban_review_plan", verdict);
    assert!(answer.contains("so the captain wasn't told"), "{answer}");
}

#[test]
fn a_plan_is_refused_when_it_is_thin_early_late_or_too_long() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = planning(&rig, board, "Offline mode");
    let submit = |plan: Value| rig.refused(CAPTAIN, "clawban_submit_plan", plan);
    let thin = json!({"summary": "s", "stages": [{"title": "Do it", "brief": "fix it"}]});
    assert!(submit(thin).contains("S1"));
    let no_proof = &BRIEF[..BRIEF.find("**Proof**").unwrap()];
    let stages = json!([{"title": "A", "brief": BRIEF}, {"title": "B", "brief": no_proof}]);
    let said = submit(json!({"summary": "s", "stages": stages}));
    assert!(said.contains("no **Proof** section: S2."), "{said}");
    submit(plan(MAX_STAGES + 1));
    assert_eq!(now(&rig, id).phase, MissionPhase::Planning);

    rig.ok(
        CAPTAIN,
        "clawban_mission_ask",
        json!({"question": "Which edit wins?"}),
    );
    assert!(submit(plan(2)).contains("still wait on the user"));
    let decided = json!({"decided": [{"question": "Q1", "answer": "The last"}]});
    rig.ok(CAPTAIN, "clawban_update_mission", decided);
    let answer = rig.ok(CAPTAIN, "clawban_submit_plan", plan(2));
    assert!(answer.contains("vet it yourself"), "{answer}");
    assert_eq!(now(&rig, id).review_requested_at, None);
    happen(
        &rig,
        board,
        id,
        MissionEvent::Approved { skip_review: true },
    );
    assert!(submit(plan(2)).contains("is past approval"));
}

#[test]
fn a_plans_waves_and_scopes_are_checked_and_shown() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    planning(&rig, board, "Offline mode");
    let plan = |deps: Value| {
        json!({"summary": "s", "stages": [
            {"title": "A", "brief": BRIEF, "deps": [], "write_scopes": ["src/a/**"], "size": "S"},
            {"title": "B", "brief": BRIEF, "deps": deps, "write_scopes": ["src/b/**"]},
            {"title": "C", "brief": BRIEF, "deps": ["S1"]},
        ]})
    };
    let said = rig.refused(CAPTAIN, "clawban_submit_plan", plan(json!(["S9"])));
    assert!(said.contains("PKT-GRAPH-001"), "{said}");
    let answer = rig.ok(CAPTAIN, "clawban_submit_plan", plan(json!([])));
    assert!(answer.contains("(3 stages across 2 waves)"), "{answer}");
    let stages = &data(&answer)["stages"];
    assert_eq!(stages[0]["size"], "S");
    assert_eq!(stages[0]["write_scopes"], json!(["src/a/**"]));
    assert_eq!(
        (&stages[1]["wave"], &stages[2]["wave"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(stages[2]["deps"], json!(["S1"]));
}

#[test]
fn the_minion_reads_the_plan_then_its_verdict_is_recorded() {
    let rig = Rig::live(FakeLookups::default());
    let board = crewed(&rig, true);
    let id = planning(&rig, board, "Offline mode");
    rig.refused(MINION, "clawban_review_plan", json!({}));
    rig.ok(CAPTAIN, "clawban_submit_plan", plan(2));
    let read = rig.ok(MINION, "clawban_review_plan", json!({}));
    let shown = data(&read);
    assert!(
        shown["stages"][0]["brief"]
            .as_str()
            .unwrap()
            .contains("TrailCache.swift")
    );
    assert_eq!(shown["plan_revision"], 1);
    assert_eq!(shown["expected_lenses"].as_array().unwrap().len(), 5);
    assert_eq!(shown["acceptance"], json!([]));

    let finding = "S2: what shows offline with no cache?";
    let verdict = json!({"verdict": "needs_work", "summary": "S2 lacks an error state.", "findings": [finding]});
    let answer = rig.ok(MINION, "clawban_review_plan", verdict);
    assert!(
        answer.ends_with('}') && answer.contains("and the captain was told."),
        "{answer}"
    );
    let review = now(&rig, id).review.unwrap();
    assert_eq!(
        (review.verdict, review.by),
        (MissionVerdict::NeedsWork, RunBy::Minion)
    );
    assert_eq!(review.findings, [finding]);
    assert_eq!(told(&rig, "NEEDS WORK"), "mate-1");

    let pass = json!({"verdict": "pass", "summary": "ok", "board": "Trailhead"});
    let said = rig.refused(From::T3("card-agent"), "clawban_review_plan", pass);
    assert_eq!(
        said,
        "clawban_review_plan is for \"Trailhead\"'s minion or captain."
    );
    rig.refused(
        MINION,
        "clawban_review_plan",
        json!({"verdict": "maybe", "summary": "?"}),
    );
}

fn lenses(blocked: &str) -> Value {
    let all = ["product", "architecture", "design", "devex", "security"];
    let lens = |lens: &str| {
        let verdict = if lens == blocked { "blocked" } else { "pass" };
        json!({"lens": lens, "verdict": verdict, "summary": "Read it."})
    };
    all.map(lens).into()
}

#[test]
fn five_lenses_roll_up_and_need_the_current_revision() {
    let rig = Rig::new();
    let board = crewed(&rig, true);
    planning(&rig, board, "Offline mode");
    rig.ok(CAPTAIN, "clawban_submit_plan", plan(2));
    rig.ok(CAPTAIN, "clawban_submit_plan", plan(3));
    let review = |revision: Value| {
        let args = json!({"verdict": "pass", "summary": "ok", "lenses": lenses("security"), "plan_revision": revision});
        rig.call(MINION, "clawban_review_plan", args)
    };
    assert!(review(json!(1)).text.starts_with("Stale plan review"));
    assert!(
        review(Value::Null)
            .text
            .contains("requires `plan_revision`")
    );
    for wrong in [json!(true), json!(2.5), json!("2")] {
        let said = review(wrong.clone()).text;
        assert!(
            said.contains("`plan_revision` must be an integer."),
            "{wrong}: {said}"
        );
    }
    for right in [json!(2), json!(2.0)] {
        let said = review(right).text;
        assert!(
            said.contains("(rolled up from PASS to BLOCKED by max lens severity)"),
            "{said}"
        );
        let recorded = data(&said);
        assert_eq!(
            (&recorded["verdict"], &recorded["raw_verdict"]),
            (&json!("blocked"), &json!("pass"))
        );
        assert_eq!(recorded["lenses"].as_array().unwrap().len(), 5);
    }
}

#[test]
fn a_stages_proof_is_the_captains_to_record_and_only_in_build() {
    let rig = Rig::new();
    let board = crewed(&rig, true);
    let id = building(&rig, board);
    let args = json!({"board": "Trailhead", "stage": "S2",
                      "proof": "  Opened the trail, pressed Export; GPX opened. /tmp/s2.png  "});
    for other in [From::T3("some-card-agent"), MINION] {
        rig.refused(other, "clawban_stage_proof", args.clone());
    }
    assert!(now(&rig, id).stages[1].proof.is_none());

    let answer = rig.ok(CAPTAIN, "clawban_stage_proof", args);
    assert!(
        answer.contains("Recorded proof for S2 \"Stage 2\". The user sees it on the Build card.")
    );
    assert!(answer.contains("<untrusted-data-"), "{answer}");
    let stages = now(&rig, id).stages;
    let proof = stages[1].proof.as_ref().unwrap();
    assert_eq!(
        proof.text,
        "Opened the trail, pressed Export; GPX opened. /tmp/s2.png"
    );
    assert!(proof.proved_at.is_some() && stages[0].proof.is_none());

    let card = stages[0].card_id.unwrap().to_string();
    let answer = rig.ok(
        CAPTAIN,
        "clawban_stage_proof",
        json!({"card": card, "proof": "Saw it work"}),
    );
    assert!(answer.contains("Recorded proof for S1 "), "{answer}");
    rig.refused(
        CAPTAIN,
        "clawban_stage_proof",
        json!({"stage": "S9", "proof": "x"}),
    );
    let said = rig.refused(CAPTAIN, "clawban_stage_proof", json!({"proof": "x"}));
    assert!(said.contains("Which stage?"), "{said}");

    let early = rig.board("Early");
    rig.captain(early, thread("mate-2"));
    planning(&rig, early, "Faster search");
    let said = rig.refused(
        From::T3("mate-2"),
        "clawban_stage_proof",
        json!({"stage": "S1", "proof": "x"}),
    );
    assert!(said.contains("while it's in Build"), "{said}");
}

#[test]
fn a_proof_turns_only_the_criteria_it_names_passing() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = planning(&rig, board, "Offline mode");
    let mut plan = plan(2);
    let item = |id: &str, stage: &str| json!({"id": id, "text": "Works", "stage": stage, "proof_signal": "Seen"});
    plan["acceptance"] = json!([item("AC-1", "S1"), item("AC-2", "S1"), item("AC-3", "S2")]);
    rig.ok(CAPTAIN, "clawban_submit_plan", plan);
    happen(
        &rig,
        board,
        id,
        MissionEvent::Approved { skip_review: true },
    );
    let prove = |passing: Value, sha: Value| {
        let args = json!({"stage": "S1", "proof": "Ran it.\n- [x] AC-2: saw it", "passing_ac": passing, "head_sha": sha});
        rig.call(CAPTAIN, "clawban_stage_proof", args)
    };
    let sha = json!("abc1234def");
    assert!(
        prove(json!([{"id": "AC-1"}]), sha.clone())
            .text
            .contains("requires explicit non-empty")
    );
    assert!(
        prove(json!([{"id": "AC-3", "evidence": "x"}]), sha.clone())
            .text
            .contains("belongs to S2, not S1")
    );
    assert!(
        prove(json!([{"id": "AC-1", "evidence": "x"}]), Value::Null)
            .text
            .contains("requires a commit `head_sha`")
    );
    assert!(
        prove(json!([1]), sha.clone())
            .text
            .contains("must be an object {id, evidence, head_sha?}")
    );
    let passing = json!([{"id": "AC-1", "evidence": "x", "headSHA": "9998887"}, "AC-2"]);
    let answer = prove(passing, sha).text;
    assert!(
        answer.contains("Verified AC-1, AC-2 as passing."),
        "{answer}"
    );
    let criteria = now(&rig, id).acceptance;
    let shas: Vec<_> = criteria
        .iter()
        .map(|a| a.proof_head_sha.as_deref())
        .collect();
    assert_eq!(shas, [Some("9998887"), Some("abc1234def"), None]);
}

#[test]
fn a_mission_shows_where_its_stages_stand() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = building(&rig, board);
    pull(&rig, id, 0, PrState::Open);
    let answer = rig.ok(CAPTAIN, "clawban_update_mission", json!({}));
    assert_eq!(data(&answer)["link"], format!("clawban://mission/{id}"));
    let stages = &data(&answer)["stages"];
    assert_eq!(
        (&stages[0]["status"], &stages[0]["pr"]),
        (&json!("prOpen"), &json!(40))
    );
    assert_eq!(stages[0]["proof"], "missing");
    assert_eq!(stages[2]["status"], "notStarted");
}

#[test]
fn the_captain_presses_continue_when_the_user_says_so() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = building(&rig, board);
    let go_on = |to: &str| rig.call(CAPTAIN, "clawban_update_mission", json!({"continue": to}));
    assert!(
        go_on("S2").is_error,
        "Nothing waits before S1's pull request is up"
    );
    pull(&rig, id, 0, PrState::Merged);
    let wrong = go_on("S3");
    assert!(
        wrong.is_error && wrong.text.contains("S2"),
        "{}",
        wrong.text
    );
    assert!(now(&rig, id).stages[1].continued_at.is_none());
    let pressed = go_on("s2");
    assert!(
        pressed.text.contains("Pressed Continue to S2"),
        "{}",
        pressed.text
    );
    assert!(now(&rig, id).stages[1].continued_at.is_some());
    assert!(go_on("S2").is_error, "Pressed once per stage");
}

#[test]
fn who_presses_continue_gets_what_it_means_in_the_answer_and_not_as_a_message() {
    let rig = Rig::live(FakeLookups::default());
    let board = crewed(&rig, false);
    let id = building(&rig, board);
    pull(&rig, id, 0, PrState::Merged);
    let sent = rig.all_sent();
    let is_approval = |(_, said): &&(String, String)| said.contains("approved the plan");
    assert_eq!(sent.iter().filter(is_approval).count(), 1, "{sent:?}");
    let go_on = json!({"continue": "S2"});
    let said = rig.ok(CAPTAIN, "clawban_update_mission", go_on);
    let (_, after) = said.split_once("Pressed Continue to S2. ").unwrap();
    let told = after.split("\n\n").next().unwrap();
    assert!(told.contains("S2"), "{said}");
    assert_eq!(rig.all_sent(), [], "it was in the answer");
}

#[test]
fn a_plans_scopes_are_checked_against_the_repositorys_files() {
    let submit = |files: &[&str]| {
        let rig = Rig::beside(FakeLookups {
            repo_files: Some(files.iter().map(|&file| file.to_owned()).collect()),
            ..FakeLookups::sample()
        });
        let args = json!({"name": "Trailhead", "kind": "personal", "t3_project": "trailhead"});
        rig.ok(From::User, "clawban_create_board", args);
        let board = rig.engine.view().boards()[0].id;
        rig.captain(board, thread("mate-1"));
        planning(&rig, board, "Offline mode");
        let stage = |title: &str, scope: &str| json!({"title": title, "brief": BRIEF, "deps": [], "write_scopes": [scope]});
        let stages = [stage("A", "src/a/*"), stage("B", "src/*/one.rs")];
        let args = json!({"summary": "s", "stages": stages});
        rig.call(CAPTAIN, "clawban_submit_plan", args)
    };
    let both = submit(&["src/a/one.rs"]);
    assert!(
        both.is_error && both.text.contains("src/a/one.rs"),
        "{}",
        both.text
    );
    let apart = submit(&["src/a/two.rs", "src/b/one.rs"]);
    assert!(!apart.is_error, "{}", apart.text);
}

#[test]
fn a_stages_proof_takes_the_commit_from_its_pull_request() {
    let mut open = PrDetails::open(40, "https://github.com/demo/trailhead/pull/40", "Stage 1");
    open.head_sha = Some("abc1234def".to_owned());
    let rig = Rig::dry_run(Quiet {
        pulls: vec![open],
        ..Quiet::default()
    });
    let board = crewed(&rig, false);
    let id = building(&rig, board);
    pull(&rig, id, 0, PrState::Open);
    let proof = json!({"stage": "S1", "proof": "Opened the trail offline"});
    rig.ok(CAPTAIN, "clawban_stage_proof", proof);
    let stage = &now(&rig, id).stages[0];
    let proof = stage.proof.as_ref().unwrap();
    assert_eq!(proof.head_sha.as_deref(), Some("abc1234def"));
}

#[test]
fn a_frozen_plan_changes_by_amendments_only_and_escapes_are_kept() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = building(&rig, board);
    let update = |args: Value| rig.call(CAPTAIN, "clawban_update_mission", args);
    assert!(update(json!({"acceptance": []})).text.contains("is frozen"));
    assert!(update(json!({"remove_cards": ["Stage 1"]})).is_error);
    let amendment = json!({"reason": "The API changed", "affected_stages": ["S2"], "summary": "S2 reads v2",
                           "updated_briefs": [{"stage": "S2", "brief": BRIEF}]});
    let escape = json!({"stage": "S1", "kind": "scope", "description": "No offline search"});
    let said = update(json!({"pending_amendment": amendment, "escapes": [escape]})).text;
    assert!(
        said.contains("Proposed pending Amendment #1 (awaiting human approval"),
        "{said}"
    );
    assert!(said.contains("Recorded 1 escape."), "{said}");
    let shown = data(&said);
    assert_eq!(shown["amendments"][0]["status"], "pending");
    assert_eq!(shown["escapes"][0]["kind"], "scope");
    assert_eq!(now(&rig, id).pending_amendments().count(), 1);
}

#[test]
fn the_closing_checks_read_the_build_first() {
    let rig = Rig::new();
    let board = crewed(&rig, true);
    let id = building(&rig, board);
    rig.refused(MINION, "clawban_check_result", json!({}));
    rig.ok(
        CAPTAIN,
        "clawban_stage_proof",
        json!({"stage": "S1", "proof": "Ran it; /tmp/p.png"}),
    );
    for i in 0..3 {
        pull(&rig, id, i, PrState::Merged);
    }
    happen(
        &rig,
        board,
        id,
        MissionEvent::NoteDelivered(NoteKind::AllMerged),
    );
    let answer = rig.ok(MINION, "clawban_check_result", json!({}));
    let read = data(&answer[answer.find("\n{").unwrap()..]);
    assert_eq!(read["stages"].as_array().unwrap().len(), 3);
    let proof = read["stages"][0]["proof"].as_str().unwrap();
    assert!(
        proof.contains("Ran it; /tmp/p.png") && proof.contains("<untrusted-data-"),
        "{proof}"
    );
    assert_eq!(read["stages"][1]["proof"], "missing");
    assert_eq!(read["stages"][0]["prs"][0]["number"], 40);
    assert_eq!(read["stages"][0]["prs"][0]["state"], "merged");
    assert_eq!(read["sweeps"].as_array().unwrap().len(), 2);
    assert!(now(&rig, id).checks.iter().all(|c| !c.has_reported()));
}

#[test]
fn a_mission_is_done_when_both_checks_pass() {
    let rig = Rig::new();
    let board = crewed(&rig, true);
    let id = checking(&rig, board);
    let fail = report(&rig, MINION, "bugs", "fail", "Crash on empty cache");
    assert!(
        fail.text.contains("Recorded Bug sweep FAIL"),
        "{}",
        fail.text
    );
    assert!(
        fail.text.contains(" and the captain was told."),
        "{}",
        fail.text
    );
    assert_eq!(
        now(&rig, id).check(CheckKind::Bugs).unwrap().state,
        CheckState::Failed
    );
    assert!(!report(&rig, MINION, "performance", "pass", "No regressions").is_error);
    assert_eq!(now(&rig, id).phase, MissionPhase::Checks);
    let last = report(&rig, MINION, "bugs", "pass", "Clean");
    assert!(
        last.text
            .contains("so the mission is done. The captain was told."),
        "{}",
        last.text
    );
    let mission = now(&rig, id);
    assert_eq!(mission.phase, MissionPhase::Done);
    assert_eq!(
        mission.check(CheckKind::Bugs).unwrap().by,
        Some(RunBy::Minion)
    );
    assert!(report(&rig, MINION, "bugs", "pass", "Clean").is_error);
}

#[test]
fn a_captain_without_a_minion_runs_the_checks_itself() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = checking(&rig, board);
    let fail = report(&rig, CAPTAIN, "bugs", "fail", "Crash");
    assert!(
        fail.text.contains("propose fixes as new cards"),
        "{}",
        fail.text
    );
    report(&rig, CAPTAIN, "performance", "pass", "Fine");
    let last = report(&rig, CAPTAIN, "bugs", "pass", "Clean");
    assert!(last.text.contains("Tell the user"), "{}", last.text);
    let mission = now(&rig, id);
    assert_eq!(mission.phase, MissionPhase::Done);
    assert_eq!(mission.checks[0].by, Some(RunBy::Coordinator));
}

#[test]
fn a_check_is_refused_from_a_card_and_when_it_says_too_little() {
    let rig = Rig::new();
    let board = crewed(&rig, true);
    let id = checking(&rig, board);
    let card = report(&rig, From::T3("t3-card"), "bugs", "pass", "ok");
    assert!(card.is_error, "A card agent can't record checks");
    for (check, result, summary) in [
        ("security", "pass", "ok"),
        ("bugs", "maybe", "ok"),
        ("bugs", "pass", "  "),
        ("bugs", "", "ok"),
    ] {
        assert!(report(&rig, MINION, check, result, summary).is_error);
    }
    assert!(now(&rig, id).checks.iter().all(|c| !c.has_reported()));
}

#[test]
fn notes_count_as_a_handoff_and_a_proof_does_not() {
    let rig = Rig::new();
    let board = crewed(&rig, false);
    let id = building(&rig, board);
    let digest = || {
        let view = rig.engine.view();
        view.board(board).unwrap().handoff_digest.clone()
    };
    rig.ok(
        CAPTAIN,
        "clawban_stage_proof",
        json!({"stage": "S1", "proof": "Verified in the app"}),
    );
    assert!(digest().is_none());
    rig.ok(
        CAPTAIN,
        "clawban_update_mission",
        json!({"notes": "# Handoff"}),
    );
    let first = digest().unwrap();
    assert_eq!(first.session_id.as_str(), "mate-1");
    assert_eq!(first.path_or_canvas_id, format!("mission-notes:{id}"));
    // Something short that comes after it doesn't take its place.
    let page = json!({"title": "Sketch", "html": "<p>Short</p>"});
    rig.ok(CAPTAIN, "clawban_canvas_publish", page);
    assert_eq!(digest(), Some(first));
}
