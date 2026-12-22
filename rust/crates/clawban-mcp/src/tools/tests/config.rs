use clawban_domain::agent_runtime::RexCli;
use clawban_domain::board::Board;
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::ids::BoardId;
use clawban_engine::command::SettingsCommand;
use clawban_engine::ports::fakes::{FakeLookups, Quiet, SampleLinear};

use super::*;
use crate::testing::thread;

fn named(rig: &Rig, name: &str) -> Board {
    let view = rig.engine.view();
    let board = view.boards().into_iter().find(|b| b.name == name);
    board.unwrap().clone()
}

fn model(name: &str) -> Option<ThreadModel> {
    Some(ThreadModel {
        provider: "claudeAgent".to_owned(),
        model: name.to_owned(),
    })
}

/// The first two models the user's T3 has.
fn sample_models() -> [String; 2] {
    let models = FakeLookups::sample().models.remove(0).models;
    let mut ids = models.into_iter().map(|model| model.slug);
    std::array::from_fn(|_| ids.next().unwrap())
}

fn count(rig: &Rig) -> usize {
    rig.engine.view().boards().len()
}

#[test]
fn a_new_board_has_the_calling_thread_as_its_captain() {
    let rig = Rig::new();
    let new = json!({"name": "MCP Plan", "kind": "personal"});
    let answer = rig.ok(From::T3("thread-123"), "clawban_create_board", new);
    let board = named(&rig, "MCP Plan");
    assert!(board.linear.is_none());
    assert_eq!(
        board.captain.unwrap().thread.thread_id.as_str(),
        "thread-123"
    );
    assert!(
        answer.starts_with("Created board \"MCP Plan\" (personal). "),
        "{answer}"
    );
    assert!(answer.contains(&format!("clawban://board/{}", board.id)));
    let told = data(&answer);
    assert_eq!(told["id"], board.id.to_string());
    assert_eq!(told["mate"]["thread_id"], "thread-123");

    let new = json!({"name": "Alone", "make_me_mate": false});
    rig.ok(From::T3("thread-123"), "clawban_create_board", new);
    assert!(named(&rig, "Alone").captain.is_none());
    let answer = rig.ok(
        From::User,
        "clawban_create_board",
        json!({"name": "Nobody"}),
    );
    assert!(
        answer.contains("No captain set: the calling thread's id is unknown."),
        "{answer}"
    );
}

#[test]
fn a_new_board_is_set_up_as_asked() {
    let [opus, _] = sample_models();
    let rig = Rig::new();
    let answer = rig.ok(
        From::User,
        "clawban_create_board",
        json!({
            "name": "PR Review", "kind": "personal", "t3_project": "Trailhead", "base_branch": "develop",
            "auto_move_cards": true, "move_to_review_on_finish": true,
            "models": {"all": format!("claudeAgent/{opus}")},
            "mate_instructions": "Review PRs without posting.",
            "pr_labels": ["agent"], "icon_emoji": "🚀", "start_mate": true,
        }),
    );
    let board = named(&rig, "PR Review");
    let t3 = board.t3.unwrap();
    assert_eq!(
        (t3.project_id.as_str(), t3.base_branch.as_str()),
        ("demo", "develop")
    );
    assert!(t3.auto_move_cards && t3.move_to_review_on_finish);
    let models = board.models.unwrap();
    for one in [models.captain, models.minion, models.agent] {
        assert_eq!(one, model(&opus));
    }
    assert_eq!(
        board.captain_instructions.as_deref(),
        Some("Review PRs without posting.")
    );
    assert_eq!(board.pr_labels, ["agent"]);
    // The board stands, though nothing here can start a captain.
    assert!(
        answer.contains("The captain didn't start: Clawban's services aren't running here"),
        "{answer}"
    );
}

#[test]
fn a_mistake_leaves_no_board_behind() {
    let refused = FakeLookups {
        is_picture_refused: true,
        ..FakeLookups::sample()
    };
    let rig = Rig::beside(refused);
    for (args, why) in [
        (json!({}), "Missing `name`."),
        (json!({"kind": "team"}), "kind must be"),
        (
            json!({"icon_emoji": ":tada:"}),
            "\":tada:\" isn't an emoji.",
        ),
        (
            json!({"icon_emoji": "🚀", "icon_image_url": "https://example.com/a.png"}),
            "Pass icon_emoji or",
        ),
        (
            json!({"icon_image_url": "https://example.com/a.png"}),
            "This is a dry run, so the picture wasn't downloaded.",
        ),
        (json!({"runtime": "tmux"}), "`runtime` must be"),
        (
            json!({"runtime": "rex", "repo": "/tmp/alpha"}),
            "Rex runtime is not enabled.",
        ),
        (json!({"repo": "/tmp/alpha"}), "Rex runtime is not enabled."),
        (json!({"start_mate": true}), "`start_mate: true` requires"),
        (
            json!({"t3_project": "nope"}),
            "No T3 Code project \"nope\". Projects: trailhead (demo), site (demo-site).",
        ),
        (
            json!({"models": {"crew": "x"}}),
            "Unknown key \"crew\" in `models`.",
        ),
        (json!({"models": {"agent": "gpt-9"}}), "models.agent: "),
        (
            json!({"models": {"agent": {"provider": "claudeAgent"}}}),
            "models.agent object requires `model`.",
        ),
        (json!({"kind": "linear"}), "Missing `linear_team`."),
        (
            json!({"kind": "linear", "linear_team": "NOPE"}),
            "No Linear team \"NOPE\". Teams: TRL (Trailhead).",
        ),
        (
            json!({"kind": "linear", "linear_team": "TRL", "linear_project_id": "nope"}),
            "No project \"nope\" in team Trailhead.",
        ),
        (
            json!({"kind": "linear", "linear_team": "TRL", "create_linear_project": {"name": " "}}),
            "create_linear_project needs a `name`.",
        ),
    ] {
        let mut args = args;
        if !why.starts_with("Missing `name`") {
            args["name"] = json!("Nope");
        }
        let said = rig.refused(From::User, "clawban_create_board", args);
        assert!(said.starts_with(why), "{why}: {said}");
    }
    assert_eq!(count(&rig), 0);
}

#[test]
fn a_linear_board_has_its_teams_columns() {
    let rig = Rig::new();
    let new = json!({"name": "Maps", "kind": "linear", "linear_team": "trl", "linear_project_id": "offline maps"});
    let answer = rig.ok(From::User, "clawban_create_board", new);
    assert!(
        answer.starts_with("Created board \"Maps\" (Linear). "),
        "{answer}"
    );
    let board = named(&rig, "Maps");
    let link = board.linear.unwrap();
    assert_eq!(
        (link.team_key.as_str(), link.project_id.unwrap().as_str()),
        ("TRL", "project-maps")
    );
    let columns: Vec<_> = board.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(columns, ["Backlog", "Todo", "In Progress", "Done"]);
}

/// A board for a Linear project that is still to be made.
fn with_new_project() -> Value {
    json!({
        "name": "Maps", "kind": "linear", "linear_team": "TRL", "linear_project_id": "nope",
        "create_linear_project": {"name": " Trail maps ", "description": "For hikers"},
    })
}

#[test]
fn a_dry_run_makes_neither_the_linear_project_nor_a_board_of_the_whole_team() {
    let rig = Rig::dry_run(Quiet::default());
    let said = rig.ok(From::User, "clawban_create_board", with_new_project());
    let would =
        "the Linear project \"Trail maps\" and the board \"Maps\" for it would have been made";
    assert!(said.contains(would), "{said}");
    assert_eq!(count(&rig), 0);
    assert_eq!(rig.hands.take(), [""; 0]);
}

#[test]
fn a_linear_project_is_made_once_and_the_board_is_linked_to_it() {
    let rig = Rig::live(FakeLookups::sample());
    *rig.hands.linear.lock().unwrap() = Some(Arc::new(SampleLinear {
        makes_projects: true,
        ..SampleLinear::sample()
    }));
    let said = rig.ok(From::User, "clawban_create_board", with_new_project());
    assert!(
        said.contains("\"Trail maps\" (https://linear.app/example/project/new)"),
        "{said}"
    );
    let link = named(&rig, "Maps").linear.unwrap();
    assert_eq!(link.project_id.unwrap().as_str(), "project-new");
    assert_eq!(link.project_name.as_deref(), Some("Trail maps"));
    let mut calls = rig.hands.take();
    calls.retain(|call| call.starts_with("project "));
    assert_eq!(calls, ["project Trail maps"]);
    let log = rig.engine.services().unwrap().tools.out.entries();
    let made = log
        .iter()
        .filter(|entry| entry.act.to_string().contains("Trail maps"));
    assert_eq!(made.count(), 1);
}

#[test]
fn a_linear_project_that_cant_be_made_leaves_no_board() {
    let rig = Rig::live(FakeLookups::sample());
    *rig.hands.linear.lock().unwrap() = Some(Arc::new(SampleLinear::sample()));
    let said = rig.refused(From::User, "clawban_create_board", with_new_project());
    let why = "Couldn't create the Linear project: ";
    let said = below(&said);
    assert!(
        said.starts_with(why) && said.ends_with(". No board was made."),
        "{said}"
    );
    assert_eq!(rig.hands.take(), ["project Trail maps"]);
    assert_eq!(count(&rig), 0);
}

#[test]
fn what_is_not_connected_says_so() {
    let rig = Rig::beside(FakeLookups::default());
    rig.board("One");
    let linear = "Linear isn't connected.";
    let t3 = "T3 Code's CLI isn't installed";
    for (tool, args, why) in [
        ("list_linear_teams", json!({}), linear),
        ("list_linear_projects", json!({"team": "TRL"}), linear),
        (
            "import_linear_issue",
            json!({"board": "One", "issue": "TRL-41"}),
            linear,
        ),
        ("list_t3_projects", json!({}), t3),
        (
            "import_t3_thread",
            json!({"board": "One", "thread": "t"}),
            t3,
        ),
        (
            "update_board",
            json!({"board": "One", "t3_project": "x"}),
            t3,
        ),
        (
            "create_due_today_board",
            json!({}),
            "Clawban's services aren't running here",
        ),
    ] {
        let said = rig.refused(From::User, &format!("clawban_{tool}"), args);
        assert!(said.starts_with(why), "{tool}: {said}");
    }
}

#[test]
fn teams_and_projects_are_listed() {
    let rig = Rig::new();
    let teams = data(&rig.ok(From::User, "clawban_list_linear_teams", json!({})));
    let team = json!({"id": "team-trail", "key": "TRL", "name": "Trailhead"});
    assert_eq!(teams, json!({ "teams": [team] }));
    let projects = rig.ok(
        From::User,
        "clawban_list_linear_projects",
        json!({"team": "TRL"}),
    );
    let maps = json!({"id": "project-maps", "name": "Offline maps", "state": "started"});
    assert_eq!(
        data(&projects),
        json!({"team": "Trailhead", "projects": [maps]})
    );
    let projects = data(&rig.ok(From::User, "clawban_list_t3_projects", json!({})));
    let first = json!({"id": "demo", "title": "trailhead", "path": "~/code/trailhead"});
    assert_eq!(projects["projects"][0], first);
}

#[test]
fn a_board_is_changed_and_what_was_set_is_cleared() {
    let rig = Rig::new();
    rig.board("Triage");
    let update = |args: Value| {
        let mut args = args;
        args["board"] = json!("Triage");
        rig.call(From::User, "clawban_update_board", args)
    };
    assert!(
        rig.refused(From::User, "clawban_start_mate", json!({"board": "Triage"}))
            .contains("has no T3 project")
    );
    for (args, why) in [
        (json!({}), "No fields to update."),
        (json!({"name": " "}), "`name` can't be empty."),
        (
            json!({"auto_move_cards": false}),
            "Link a `t3_project` before setting `auto_move_cards`.",
        ),
        (
            json!({"base_branch": "x"}),
            "Link a `t3_project` before setting `base_branch`.",
        ),
    ] {
        let said = update(args);
        assert!(said.is_error && said.text.starts_with(why), "{}", said.text);
    }

    let [opus, sonnet] = sample_models();
    let answer = update(json!({
        "t3_project": "demo", "move_to_review_on_finish": true, "mate_instructions": "Only run on call.",
        "models": {"all": opus, "agent": {"provider": "claudeAgent", "model": sonnet}},
    }));
    let start =
        "Updated \"Triage\" (t3_project, move_to_review_on_finish, models, mate_instructions).";
    assert!(answer.text.starts_with(start), "{}", answer.text);
    let board = named(&rig, "Triage");
    let t3 = board.t3.unwrap();
    assert_eq!(
        (t3.project_id.as_str(), t3.base_branch.as_str()),
        ("demo", "main")
    );
    assert!(t3.move_to_review_on_finish);
    let models = board.models.unwrap();
    assert_eq!(
        (&models.captain, &models.minion),
        (&model(&opus), &model(&opus))
    );
    assert_eq!(models.agent, model(&sonnet));
    assert_eq!(
        board.captain_instructions.as_deref(),
        Some("Only run on call.")
    );

    let answer = update(
        json!({"mate_instructions": "", "models": {"agent": ""}, "move_to_review_on_finish": false}),
    );
    assert!(!answer.is_error, "{}", answer.text);
    let board = named(&rig, "Triage");
    assert_eq!(board.captain_instructions, None);
    let models = board.models.unwrap();
    assert!(models.agent.is_none() && models.captain.is_some());
    assert!(!board.t3.unwrap().move_to_review_on_finish);
}

#[test]
fn a_board_with_its_crew_starts_no_second_one() {
    let rig = Rig::new();
    let board = rig.board("Triage");
    rig.captain(board, thread("mate-1"));
    rig.minion(board, thread("minion-1"));
    let answer = rig.ok(From::User, "clawban_start_mate", json!({"board": "Triage"}));
    let said = "Board \"Triage\" already has a captain (mate-1) and minion (minion-1).";
    assert!(answer.starts_with(said), "{answer}");
}

#[test]
fn a_board_is_deleted_only_by_its_exact_name_and_when_it_is_nobody_elses() {
    let rig = Rig::new();
    let scratch = rig.board("Scratch");
    let card = rig.card(scratch, "x", "");
    let eng = json!({"name": "Eng", "kind": "linear", "linear_team": "TRL"});
    rig.ok(From::User, "clawban_create_board", eng);
    let delete = |board: &str, name: &str| {
        let args = json!({"board": board, "confirm_name": name});
        rig.call(From::User, "clawban_delete_board", args)
    };
    assert!(
        delete(&scratch.to_string(), "scratch")
            .text
            .contains("must be exactly \"Scratch\"")
    );
    assert!(delete("Eng", "Eng").text.contains("is a Linear board"));
    rig.agent(card, |_| {});
    assert!(
        delete("Scratch", "Scratch")
            .text
            .contains("still working on \"x\"")
    );
    assert_eq!(count(&rig), 2);
    rig.agent(card, |a| a.status = AgentStatus::Completed);
    let answer = delete("Scratch", "Scratch");
    assert_eq!(answer.text, "Deleted board \"Scratch\" and its 1 card(s).");
    let gone = |id: BoardId| rig.engine.view().board(id).is_none();
    assert!(gone(scratch) && rig.engine.view().card(card).is_none());
}

#[test]
fn labels_for_pull_requests_are_set_and_turned_off() {
    let rig = Rig::new();
    let board = rig.board("Work");
    let set = |labels: Value| {
        let args = json!({"board": "Work", "labels": labels});
        rig.ok(From::User, "clawban_set_pr_labels", args)
    };
    assert!(set(json!(["agent", " Agent ", "maps"])).contains("will be labelled agent, maps."));
    assert_eq!(
        rig.engine.view().board(board).unwrap().pr_labels,
        ["agent", "maps"]
    );
    assert!(set(json!([])).contains("won't be labelled any more"));
    assert!(rig.engine.view().board(board).unwrap().pr_labels.is_empty());
    rig.refused(
        From::User,
        "clawban_set_pr_labels",
        json!({"board": "Work"}),
    );
}

#[test]
fn a_dry_run_says_that_nobody_was_started() {
    let rig = Rig::dry_run(Quiet::default());
    let new = json!({"name": "Work", "t3_project": "demo", "start_mate": true});
    let answer = rig.ok(From::User, "clawban_create_board", new);
    let dry = "This is a dry run: a captain and a minion would have been started, and nothing was.";
    assert!(answer.contains(dry), "{answer}");
    let answer = rig.ok(From::User, "clawban_start_mate", json!({"board": "Work"}));
    assert!(answer.contains(dry), "{answer}");
    let board = named(&rig, "Work");
    assert!(board.captain.is_none() && board.minion.is_none());
    let desk = rig.engine.services().unwrap();
    assert_eq!(
        desk.tools.out.tally().withheld,
        4,
        "{}",
        desk.tools.out.summary()
    );
}

#[test]
fn the_tickets_due_today_get_a_board() {
    let mut linear = SampleLinear::sample();
    linear.issues[0].due = "2026-12-10".parse().ok();
    let rig = Rig::dry_run(Quiet {
        linear: Some(std::sync::Arc::new(linear)),
        ..Quiet::default()
    });
    let make = |args: Value| rig.call(From::User, "clawban_create_due_today_board", args);
    assert!(make(json!({"runtime": "rex", "repo": "/tmp/alpha"})).is_error);
    assert_eq!(count(&rig), 0);
    let answer = make(json!({"start_mate": false, "instructions": "Triage them"}));
    assert!(!answer.is_error, "{}", answer.text);
    let made = data(&answer.text);
    let view = rig.engine.view();
    let board = view.boards()[0];
    assert_eq!(made["id"], board.id.to_string());
    assert!(
        answer
            .text
            .contains(&format!("clawban://board/{}", board.id))
    );
    assert_eq!(board.captain_instructions.as_deref(), Some("Triage them"));
    let titles: Vec<_> = view.cards_on(board.id).map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Download maps for a region"]);

    let rig = Rig::dry_run(Quiet::default());
    let said = rig.refused(From::User, "clawban_create_due_today_board", json!({}));
    assert_eq!(said, "Connect Linear in Settings first.");
}

#[test]
fn a_rex_board_works_in_a_registered_repo() {
    let rig = Rig::new();
    let mut rex = rig.engine.settings().rex.clone();
    rex.enabled = true;
    let repo = json!({"path": "/nowhere/my-repo", "title": "my-repo", "defaultBranch": "trunk", "usesClove": true});
    rex.local_repos = serde_json::from_value(json!([repo])).unwrap();
    rig.run(SettingsCommand::Rex(Box::new(rex)));
    for (args, why) in [
        (
            json!({"runtime": "rex"}),
            "`runtime: \"rex\"` requires `repo`",
        ),
        (
            json!({"repo": "other"}),
            "Repository \"other\" is not registered in Clawban.",
        ),
        (
            json!({"repo": "my-repo", "base_branch": "--upload-pack=x"}),
            "Invalid `base_branch`",
        ),
        (
            json!({"repo": "my-repo", "cli": "vim"}),
            "Unknown `cli` \"vim\".",
        ),
        (
            json!({"repo": "my-repo", "model": "--dangerously-skip-permissions"}),
            "Invalid model slug",
        ),
        (
            json!({"repo": "my-repo", "model": "bad model\n"}),
            "Invalid model slug",
        ),
    ] {
        let mut args = args;
        args["name"] = json!("Nope");
        let said = rig.refused(From::User, "clawban_create_board", args);
        assert!(said.starts_with(why), "{said}");
    }
    let new = json!({
        "name": "Rex Board", "runtime": "rex", "repo": "/nowhere/my-repo", "cli": "codex", "model": "gpt-5.4",
        "move_to_review_on_finish": true, "pr_labels": ["ai-generated", "rex"],
    });
    rig.ok(From::User, "clawban_create_board", new);
    let board = named(&rig, "Rex Board");
    assert_eq!(board.pr_labels, ["ai-generated", "rex"]);
    let rex = board.rex.unwrap();
    assert_eq!(
        (rex.repo_path.as_str(), rex.base_branch.as_str()),
        ("/nowhere/my-repo", "trunk")
    );
    assert!(rex.use_clove && rex.auto_move_cards && rex.move_to_review_on_finish);
    let models = rex.models.unwrap();
    for one in [models.captain, models.minion, models.agent] {
        let one = one.unwrap();
        assert_eq!(
            (one.cli, one.model.as_deref()),
            (RexCli::Codex, Some("gpt-5.4"))
        );
    }

    rig.ok(
        From::User,
        "clawban_create_board",
        json!({"name": "T3 Board", "t3_project": "demo"}),
    );
    let saved = serde_json::to_string(&named(&rig, "T3 Board")).unwrap();
    assert!(!saved.contains("\"rex\""), "{saved}");
}

#[test]
fn a_boards_labels_and_that_it_is_finished_are_shown() {
    let rig = Rig::new();
    let new = json!({"name": "L", "kind": "personal", "pr_labels": ["ai-generated", " ai-generated", ""]});
    let made = data(&rig.ok(From::User, "clawban_create_board", new));
    assert_eq!(made["pr_labels"], json!(["ai-generated"]));
    let set = |labels: Value| {
        let args = json!({"board": "L", "labels": labels});
        data(&rig.ok(From::User, "clawban_set_pr_labels", args))
    };
    let both = json!(["security-audit", "ai-generated"]);
    assert_eq!(set(both.clone())["pr_labels"], both);
    assert!(set(json!([]))["pr_labels"].is_null());

    let shown = || data(&rig.ok(From::User, "clawban_get_board", json!({"board": "L"})));
    assert!(shown()["completed"].is_null());
    rig.run(BoardCommand::SetCompleted(named(&rig, "L").id, true));
    assert_eq!(shown()["completed"], true);
}
