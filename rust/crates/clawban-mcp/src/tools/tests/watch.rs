use clawban_domain::pr::PrDetails;
use clawban_engine::ports::fakes::Quiet;

use super::*;
use crate::testing::thread;

#[test]
fn a_coordinator_watches_a_pull_request_and_stops() {
    let rig = Rig::new();
    let board = rig.board("Work");
    let watch = |from: From<'_>, args: Value| {
        let mut args = args;
        args["board"] = json!("Work");
        rig.call(from, "clawban_watch_pr", args)
    };
    let said = watch(From::User, json!({"pr": "acme/trails#7"})).text;
    assert_eq!(said, "\"Work\" has no captain to tell about the PR.");
    rig.captain(board, thread("captain"));
    let said = watch(From::T3("stranger"), json!({"pr": "acme/trails#7"})).text;
    assert!(
        said.starts_with("Only \"Work\"'s captain or minion"),
        "{said}"
    );

    let captain = From::T3("captain");
    assert!(
        watch(captain, json!({}))
            .text
            .starts_with("You aren't watching any PRs")
    );
    let said = watch(
        captain,
        json!({"pr": "https://github.com/acme/trails/pull/7/files", "why": "ship it"}),
    )
    .text;
    assert!(
        said.starts_with("Watching PR #7. Clawban hasn't read it from GitHub yet"),
        "{said}"
    );
    assert_eq!(data(&said)["url"], "https://github.com/acme/trails/pull/7");
    // Without a new reason it keeps the one it had.
    let said = watch(captain, json!({"pr": 7, "repo": "acme/trails"})).text;
    assert!(said.starts_with("Watching PR #7 (already was)."), "{said}");
    let said = watch(captain, json!({})).text;
    let listed = data(&said);
    assert_eq!(listed["watching"][0]["why"], marked(&said, "ship it"));
    assert_eq!(listed["watching"].as_array().unwrap().len(), 1);

    let said = watch(captain, json!({"pr": "nothing"}));
    assert!(
        said.is_error && said.text.starts_with("Couldn't tell which PR"),
        "{}",
        said.text
    );
    let stop = json!({"pr": "acme/trails#7", "stop": true});
    assert!(
        watch(captain, stop.clone())
            .text
            .starts_with("Stopped watching PR #7.")
    );
    assert!(
        watch(captain, stop)
            .text
            .starts_with("You weren't watching PR #7.")
    );
}

#[test]
fn a_watcher_hears_where_the_pull_request_stands() {
    let url = |number: u64| format!("https://github.com/acme/trails/pull/{number}");
    let mut merged = PrDetails::open(8, url(8), "Old trails");
    merged.state = PrState::Merged;
    let rig = Rig::dry_run(Quiet {
        pulls: vec![PrDetails::open(7, url(7), "New trails"), merged],
        ..Quiet::default()
    });
    let board = rig.board("Work");
    rig.captain(board, thread("captain"));
    let watch = |pr: &str| rig.ok(From::T3("captain"), "clawban_watch_pr", json!({ "pr": pr }));
    let said = watch("acme/trails#7");
    assert!(
        said.contains("It's open · no conflicts now: already ready to merge."),
        "{said}"
    );
    assert_eq!(data(&said)["title"], marked(&said, "New trails"));
    assert!(watch("acme/trails#8").starts_with("PR #8 is already merged: nothing to watch."));
    let view = rig.engine.view();
    let watched = &view.board(board).unwrap().watched_prs;
    assert_eq!(watched.len(), 1);
    assert!(
        watched[0].last_reported.is_some(),
        "only what changes from here on is news"
    );
}
