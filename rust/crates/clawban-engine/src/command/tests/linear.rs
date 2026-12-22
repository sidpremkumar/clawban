use clawban_domain::board::column::ColumnRole::{Done, InProgress, Todo};
use clawban_domain::card::Priority;
use clawban_domain::ids::{BoardId, LinearIssueId};
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::linear::MissionLinear;
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::api::{IssueDraft, IssuePatch, IssueWriter, SavedIssue};
use clawban_integrations::linear::dates::UTC;
use clawban_integrations::linear::model::{Issue, IssueMilestone, Listing};
use clawban_integrations::linear::sync::{Local, execute, plan};

use crate::command::{
    CardCommand, CardField, LinearCommand, Made, MilestoneResult, SyncPass, agreed,
};
use crate::events::Change;
use crate::testing::{Rig, T0, states};

/// A Linear that takes every write.
struct Agreeable;

impl IssueWriter for Agreeable {
    fn create_issue(&self, _: &IssueDraft) -> Result<SavedIssue, LinearError> {
        Ok(SavedIssue {
            id: "new-101".into(),
            identifier: "ENG-101".to_owned(),
            url: "https://linear.app/acme/issue/ENG-101/x".to_owned(),
            updated_at: Some(T0),
            kept: None,
        })
    }

    fn update_issue(
        &self,
        issue: &LinearIssueId,
        _: &IssuePatch,
    ) -> Result<SavedIssue, LinearError> {
        let number = issue.as_str().trim_start_matches('i');
        Ok(SavedIssue {
            id: issue.clone(),
            identifier: format!("ENG-{number}"),
            url: format!("https://linear.app/acme/issue/ENG-{number}/x"),
            updated_at: Some(T0),
            kept: None,
        })
    }

    fn archive_issue(&self, _: &LinearIssueId) -> Result<(), LinearError> {
        Ok(())
    }
}

fn remote(number: u32, title: &str, state: &str) -> Issue {
    Issue {
        id: format!("i{number}").as_str().into(),
        identifier: format!("ENG-{number}"),
        title: title.to_owned(),
        description: String::new(),
        priority: Priority::None,
        url: format!("https://linear.app/acme/issue/ENG-{number}/x"),
        updated_at: Some(T0),
        due: None,
        sort_order: Some(1.0),
        archived: false,
        state: state.into(),
        project: None,
        labels: vec![],
        parent: None,
        assignee: None,
        milestone: IssueMilestone::Reported(None),
    }
}

/// A pass over the board as it is, with what Linear lists.
fn pass(rig: &Rig, board: BoardId, issues: Vec<Issue>) -> crate::command::Outcome {
    let view = rig.view();
    let work = view.workspace();
    let local = Local {
        board: view.board(board).unwrap(),
        cards: work.cards.on(board),
        missions: view.missions_on(board),
        confirmed: &[],
        zone: &UTC,
    };
    let remote = Listing {
        items: issues,
        is_complete: true,
    };
    let plan = plan(
        &local,
        &remote,
        &agreed(work.linear_sync.get(&board).map(|s| &**s)),
    );
    let executed = execute(&plan, &Agreeable);
    let pass = Box::new(SyncPass { plan, executed });
    rig.run(LinearCommand::Issues { board, pass })
}

#[test]
fn a_pass_brings_cards_up_to_date_and_asks_for_no_push() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let pulled = pass(&rig, board, vec![remote(1, "Offline", "s-prog")]);
    assert_eq!(
        (pulled.made, pulled.errands),
        (Made::Refused(vec![]), vec![])
    );
    assert!(pulled.changes.contains(&Change::CardsChanged(board)));
    let card = rig.view().card_syncing(&"i1".into()).unwrap().id;
    assert_eq!(rig.role(card), InProgress);
    // Both sides are remembered, also after a restart.
    let rig = rig.reopened();
    let kept = rig.view().workspace().linear_sync[&board].clone();
    assert_eq!(kept[&LinearIssueId::new("i1")].title, "Offline");
    // So each side's own change wins over the other's silence.
    let title = CardField::Title("Offline mode".to_owned());
    rig.run(CardCommand::Edit(card, vec![title]));
    pass(&rig, board, vec![remote(1, "Offline", "s-done")]);
    let merged = rig.card(card);
    assert_eq!(
        (merged.title.as_str(), rig.role(card)),
        ("Offline mode", Done)
    );
    assert!(!merged.dirty);
}

#[test]
fn a_local_card_is_left_alone_until_it_becomes_a_ticket() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let card = rig.add_local(board, Todo, "Later");
    pass(&rig, board, vec![]);
    assert!(rig.card(card).linear.is_none());
    rig.run(CardCommand::CreateTicket(card));
    pass(&rig, board, vec![]);
    let saved = rig.card(card);
    assert_eq!(saved.linear.unwrap().identifier, "ENG-101");
    assert!(!saved.dirty);
    assert_eq!(rig.view().cards_on(board).count(), 1);
}

#[test]
fn columns_follow_the_workflow() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let todo = rig.column(board, Todo);
    let mut states = states();
    states[0].state.name = "Up next".to_owned();
    states.pop();
    rig.run(LinearCommand::Columns { board, states });
    let columns = rig.board(board).columns;
    assert_eq!((columns[0].id, columns[0].name.as_str()), (todo, "Up next"));
    assert_eq!(columns.len(), 2);
}

#[test]
fn a_passs_end_is_noted_on_the_board() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let finished = |error: Option<&str>| {
        let error = error.map(str::to_owned);
        rig.run(LinearCommand::Finished { board, error });
        let link = rig.board(board).linear.unwrap();
        (link.last_synced_at, link.last_sync_error)
    };
    assert_eq!(
        finished(Some("offline")),
        (None, Some("offline".to_owned()))
    );
    assert_eq!(finished(None), (Some(T0), None));
}

#[test]
fn a_milestone_is_created_merged_and_forgotten() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", Some("p"));
    let id = rig.propose(board, "Saved trails work offline");
    let send = |result| {
        let sent = rig.run(LinearCommand::Milestone {
            board,
            mission: id,
            result: Box::new(result),
        });
        assert_eq!(sent.errands, []);
        rig.mission(id)
    };
    let before = rig.mission(id);
    let link = MissionLinear {
        milestone_id: "ms-1".into(),
        project_id: "p".into(),
        pushed_name: before.title.clone(),
        pushed_goal: before.goal.clone(),
        url: Some("https://linear.app/acme/project/p".to_owned()),
        remote_updated_at: None,
    };
    assert_eq!(
        send(MilestoneResult::Created(link))
            .linear
            .unwrap()
            .url
            .unwrap()
            .len(),
        33
    );
    // The title was edited here meanwhile, the goal in Linear.
    let merged = send(MilestoneResult::Merged {
        title: "What it was".to_owned(),
        goal: before.goal.clone(),
        name_now: "From Linear".to_owned(),
        goal_now: "A better goal".to_owned(),
        url: None,
        updated_at: Some(T0),
    });
    assert_eq!(
        (&merged.title, merged.goal.as_str()),
        (&before.title, "A better goal")
    );
    let link = merged.linear.unwrap();
    assert_eq!(
        (link.pushed_name.as_str(), link.remote_updated_at),
        ("From Linear", Some(T0))
    );
    assert!(link.url.is_some());
    let gone = send(MilestoneResult::Deleted);
    assert!(gone.linear.is_none() && !gone.sync_to_linear && gone.linear_note.is_some());
}

/// From `MissionLinearTests`.
#[test]
fn a_cancelled_mission_never_pulls_issues_back_from_its_milestone() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", Some("p"));
    let id = rig.propose(board, "Saved trails work offline");
    let autonomy = MissionAutonomy::RunToEnd;
    rig.step(board, id, MissionEvent::PlanningStarted { autonomy });
    let now = rig.mission(id);
    let created = MilestoneResult::Created(MissionLinear {
        milestone_id: "ms-1".into(),
        project_id: "p".into(),
        pushed_name: now.title,
        pushed_goal: now.goal,
        url: None,
        remote_updated_at: None,
    });
    rig.run(LinearCommand::Milestone {
        board,
        mission: id,
        result: Box::new(created),
    });
    let in_milestone = |number| {
        let mut issue = remote(number, "Offline", "s-prog");
        issue.milestone = IssueMilestone::Reported(Some("ms-1".into()));
        issue
    };
    let card = |number: &str| rig.view().card_syncing(&number.into()).unwrap().clone();
    pass(&rig, board, vec![in_milestone(1)]);
    rig.run(CardCommand::Edit(
        card("i1").id,
        vec![CardField::Mission(Some(id))],
    ));
    let delete_unstarted = false;
    rig.step(
        board,
        id,
        MissionEvent::CancelConfirmed { delete_unstarted },
    );
    assert_eq!(card("i1").mission_id, None);
    pass(&rig, board, vec![in_milestone(1), in_milestone(2)]);
    for number in ["i1", "i2"] {
        assert_eq!(card(number).mission_id, None, "{number}");
    }
}
