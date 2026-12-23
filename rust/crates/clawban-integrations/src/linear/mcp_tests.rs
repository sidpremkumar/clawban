//! From `LinearOAuthTests` and `LinearMilestoneClientTests`, against a server that accepts only "Bearer fresh".

use clawban_domain::card::Priority;
use clawban_domain::time::Span;

use super::*;
use crate::http::fake::{FakeHttp, response};
use crate::linear::fixtures::{Saved, TestClock, fixture, sign_in};
use crate::linear::model::IssueMilestone;

const TEAM: &str = "d9896c67-9f93-4dd1-aed2-443191a9abc6";
const UUID: &str = "11111111-2222-4333-8444-555555555555";

/// A tool's reply as the server sends it.
fn envelope(text: &str, is_error: bool) -> String {
    let message = json!({
        "jsonrpc": "2.0", "id": 1,
        "result": { "content": [{ "type": "text", "text": text }], "isError": is_error },
    });
    format!("event: message\ndata: {message}\n\n")
}

fn server(tool: impl Fn(&str, &Value) -> (String, bool) + Send + Sync + 'static) -> Arc<FakeHttp> {
    FakeHttp::new(move |request| {
        if request.url.path() == "/token" {
            return Ok(response(
                200,
                r#"{"access_token":"fresh","expires_in":3600}"#,
            ));
        }
        if request.sent_header("Authorization") != Some("Bearer fresh") {
            return Ok(response(401, ""));
        }
        let params = &request.sent_json()["params"];
        let name = params["name"].as_str().unwrap();
        let (text, is_error) = tool(name, &params["arguments"]);
        Ok(response(200, &envelope(&text, is_error)))
    })
}

fn linear() -> Arc<FakeHttp> {
    server(|tool, _| {
        let text = match tool {
            "whoami" => fixture!("mcp_whoami"),
            "list_teams" => fixture!("mcp_teams"),
            "list_projects" => fixture!("mcp_projects"),
            "list_issue_statuses" => fixture!("mcp_statuses"),
            "list_issues" => fixture!("mcp_issues"),
            _ => return (fixture!("mcp_refusal").to_owned(), true),
        };
        (text.to_owned(), false)
    })
}

fn client(http: &Arc<FakeHttp>, access: &str) -> McpClient {
    let secrets = sign_in(access, Span::hours(1));
    let save = Saved::default().callback();
    McpClient::new(&secrets, http.clone(), TestClock::still(), save).unwrap()
}

/// The arguments of the last call of a tool.
fn arguments(http: &FakeHttp, tool: &str) -> Value {
    let calls = http
        .requests()
        .into_iter()
        .filter(|r| r.url.path() == "/mcp");
    let mut calls = calls.map(|r| r.sent_json()["params"].clone());
    let found = calls.rfind(|p| p["name"] == tool);
    found.unwrap()["arguments"].clone()
}

#[test]
fn a_sign_in_goes_to_the_mcp_server_as_bearer() {
    let http = linear();
    assert_eq!(client(&http, "fresh").viewer_name().unwrap(), "Ada");
    assert_eq!(http.paths(), ["/mcp"]);
    let request = &http.requests()[0];
    assert_eq!(request.sent_header("Authorization"), Some("Bearer fresh"));
    assert_eq!(request.sent_json()["params"]["name"], "whoami");
}

#[test]
fn a_rejected_token_is_refreshed_once_and_retried() {
    let http = linear();
    assert_eq!(client(&http, "revoked").viewer_name().unwrap(), "Ada");
    assert_eq!(http.paths(), ["/mcp", "/token", "/mcp"]);
    let stubborn = FakeHttp::new(|request| {
        let token = r#"{"access_token":"fresh"}"#;
        let is_token = request.url.path() == "/token";
        Ok(if is_token {
            response(200, token)
        } else {
            response(401, "")
        })
    });
    let refused = client(&stubborn, "revoked").viewer_name();
    assert_eq!(refused, Err(LinearError::SignInRefused));
    assert_eq!(stubborn.paths(), ["/mcp", "/token", "/mcp"]);
}

#[test]
fn states_follow_linears_type_order() {
    let states = client(&linear(), "fresh").states(&TEAM.into()).unwrap();
    let names: Vec<_> = states.iter().map(|s| &s.state.name[..]).collect();
    assert_eq!(
        names,
        ["Triage", "Backlog", "In Progress", "Done", "Canceled"]
    );
    let positions: Vec<_> = states.iter().map(|s| s.position).collect();
    assert_eq!(positions, [0.0, 1.0, 2.0, 3.0, 4.0]);
    let colors: Vec<_> = states
        .iter()
        .map(|s| s.color.map(|c| c.to_string()))
        .collect();
    assert_eq!(colors, [None, None, Some("#F2C94C".to_owned()), None, None]);
}

#[test]
fn issues_are_mapped_and_limited_to_the_team() {
    let http = linear();
    let project = "proj-1".into();
    let listing = client(&http, "fresh")
        .issues(&TEAM.into(), Some(&project))
        .unwrap();
    assert!(listing.is_complete);
    let [issue] = &listing.items[..] else {
        panic!("not the sub-team's: {listing:?}")
    };
    assert_eq!(
        (issue.id.as_str(), &issue.identifier[..]),
        ("uuid-2", "ENG-2")
    );
    assert_eq!(issue.priority, Priority::High);
    assert_eq!(issue.state.as_str(), "s-prog");
    assert_eq!(issue.labels, ["Bug"]);
    assert_eq!(issue.parent.as_ref().unwrap().identifier, "ENG-1");
    assert_eq!(issue.due.unwrap().to_string(), "2026-12-15");
    assert_eq!(issue.project, None);
    // The reply only names the assignee: it's the user when the name is theirs.
    assert!(issue.assignee.as_ref().unwrap().is_you);
    let asked = arguments(&http, "list_issues");
    assert_eq!(asked["team"], "ENG");
    assert_eq!(asked["includeSubTeams"], false);
    assert_eq!(asked["project"], "proj-1");
}

#[test]
fn a_reply_that_cant_be_read_is_never_an_empty_board() {
    let ask = |issues: &'static str| {
        let http = server(move |tool, _| {
            let text = match tool {
                "list_teams" => fixture!("mcp_teams"),
                "list_issue_statuses" => fixture!("mcp_statuses"),
                _ => issues,
            };
            (text.to_owned(), false)
        });
        client(&http, "fresh").issues(&TEAM.into(), None)
    };
    for odd in ["{}", "[]", "Here are your issues", r#"{"issues":"none"}"#] {
        assert_eq!(ask(odd), Err(LinearError::Unreadable), "{odd}");
    }
    for partial in [
        r#"{"issues":[{"id":"ENG-1"}]}"#,
        r#"{"issues":[{"id":"ENG-1","uuid":"u","title":"t"}]}"#,
        r#"{"issues":[7]}"#,
        r#"{"issues":[],"hasNextPage":true}"#,
    ] {
        assert!(!ask(partial).unwrap().is_complete, "{partial}");
    }
    assert!(ask(r#"{"issues":[]}"#).unwrap().is_complete);
}

#[test]
fn my_projects_are_active_ones_with_a_known_team() {
    let http = linear();
    let projects = client(&http, "fresh").my_projects().unwrap();
    let found: Vec<_> = projects
        .iter()
        .map(|p| (p.id.as_str(), &p.teams[0].key[..]))
        .collect();
    assert_eq!(found, [("uuid-p1", "ENG"), ("uuid-p3", "POD")]);
    assert_eq!(arguments(&http, "list_projects")["member"], "me");
}

#[test]
fn tool_errors_come_back_as_linear_errors() {
    let refused = client(&linear(), "fresh")
        .issue("ENG-404", false)
        .unwrap_err();
    assert_eq!(refused.to_string(), "Could not find referenced Issue.");
    assert!(refused.is_refusal());
    let failing = |text: &'static str| {
        let http = server(move |_, _| (text.to_owned(), true));
        client(&http, "fresh").viewer_name().unwrap_err()
    };
    let limited = LinearError::RateLimited { until: None };
    assert_eq!(failing(r#"{"status":429,"message":"slow down"}"#), limited);
    assert_eq!(failing(r#"{"status":502}"#), LinearError::Unavailable(502));
    assert_eq!(failing("").to_string(), "Linear refused whoami.");
}

#[test]
fn reads_plain_json_and_event_stream_replies() {
    let json = r#"{"jsonrpc":"2.0","id":1,"result":{"content":[]}}"#;
    assert!(matches!(reply(json.as_bytes()), Some(Reply::Result { .. })));
    for stream in [
        format!("event: message\ndata: {json}\n\n"),
        format!("event: message\r\ndata:{json}\r\n\r\n"),
        format!("data: {{\"method\":\"ping\"}}\n\ndata: {json}\n\n"),
    ] {
        let found = reply(stream.as_bytes());
        assert!(matches!(found, Some(Reply::Result { .. })), "{stream}");
    }
    assert!(reply(b"oops").is_none());
}

#[test]
fn due_issues_are_filtered_by_day() {
    let due = |day: &str, overdue| {
        let found = client(&linear(), "fresh").due_issues(day.parse().unwrap(), overdue);
        found
            .unwrap()
            .into_iter()
            .map(|i| i.identifier)
            .collect::<Vec<_>>()
    };
    assert_eq!(due("2026-12-15", false), ["ENG-2"]);
    assert_eq!(due("2026-12-16", true), ["ENG-2"]);
    assert!(due("2026-12-16", false).is_empty());
    assert!(due("2026-12-14", true).is_empty());
}

#[test]
fn deleting_moves_the_issue_to_canceled() {
    let http = server(|tool, _| {
        let text = match tool {
            "get_issue" => r#"{"teamId":"t"}"#,
            "list_issue_statuses" => fixture!("mcp_statuses"),
            _ => "{}",
        };
        (text.to_owned(), false)
    });
    client(&http, "fresh").archive_issue(&"i1".into()).unwrap();
    let sent = arguments(&http, "save_issue");
    assert_eq!(sent, json!({ "id": "i1", "state": "s-cxl" }));
}

#[test]
fn a_save_that_leaves_something_out_is_read_back() {
    let http = server(|tool, _| {
        let text = match tool {
            "save_issue" => r#"{"issue":{"id":"ENG-5"}}"#,
            _ => r#"{"id":"ENG-5","uuid":"u5","url":"w","updatedAt":"2026-12-05T10:00:00Z"}"#,
        };
        (text.to_owned(), false)
    });
    let linear = client(&http, "fresh");
    let saved = linear
        .update_issue(&"u5".into(), &IssuePatch::default())
        .unwrap();
    assert_eq!(
        (saved.id.as_str(), &saved.url[..], saved.kept),
        ("u5", "w", None)
    );
    assert_eq!(arguments(&http, "get_issue")["id"], "ENG-5");
}

#[test]
fn a_new_project_named_only_by_its_slug_is_looked_up() {
    let http = server(|tool, _| {
        let text = match tool {
            "save_project" => r#"{"id":"billing-1","name":"Billing"}"#,
            _ => fixture!("mcp_projects"),
        };
        (text.to_owned(), false)
    });
    let made = client(&http, "fresh").create_project("Billing", Some(""), &["t".into()]);
    assert_eq!(made.unwrap().id.as_str(), "uuid-p1");
    let sent = arguments(&http, "save_project");
    assert_eq!(sent, json!({ "name": "Billing", "setTeams": ["t"] }));
}

fn milestones(reply: Value) -> Vec<RemoteMilestone> {
    let rows: MilestoneRows = serde_json::from_value(reply).unwrap();
    rows.read().0
}

#[test]
fn parses_bare_list_and_object() {
    let rows =
        json!([{ "id": "m1", "name": "A", "description": "d" }, { "id": "m2", "name": "B" }]);
    let bare = milestones(rows.clone());
    let ids: Vec<_> = bare.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["m1", "m2"]);
    assert_eq!(milestones(json!({ "milestones": rows })), bare);
    assert_eq!(milestones(json!({ "projectMilestones": rows })), bare);
    assert_eq!(bare[0].description.as_deref(), Some("d"));
    assert!(serde_json::from_value::<MilestoneRows>(json!("nope")).is_err());
    // An empty list may be a reply that wasn't understood, so it doesn't count as "none left".
    let http = server(|_, _| (r#"{"milestones":[]}"#.to_owned(), false));
    let found = client(&http, "fresh")
        .project_milestones(&"p".into())
        .unwrap();
    assert!(!found.is_complete);
}

#[test]
fn parses_single_milestone_wrapped() {
    let read = |reply| serde_json::from_value::<OneMilestone>(reply).ok()?.read();
    let bare = read(json!({ "id": "m1", "name": "A" })).unwrap();
    assert_eq!((bare.id.as_str(), &bare.name[..]), ("m1", "A"));
    assert_eq!(
        read(json!({ "milestone": { "id": "m1", "name": "A" } })),
        Some(bare)
    );
    assert_eq!(read(json!({ "foo": 1 })), None);
}

#[test]
fn issue_milestone_is_unreported_without_a_uuid() {
    let read = |milestone: Value| {
        let row = json!({ "uuid": UUID, "id": "ENG-1", "title": "t", "milestone": milestone });
        let row: IssueRow = serde_json::from_value(row).unwrap();
        row.issue(&[], None).unwrap().milestone
    };
    assert_eq!(read(Value::Null), IssueMilestone::Unreported);
    assert_eq!(read(json!("Alpha")), IssueMilestone::Unreported);
    let reported = IssueMilestone::Reported(Some(UUID.into()));
    assert_eq!(read(json!({ "id": UUID, "name": "Alpha" })), reported);
    assert_eq!(read(json!(UUID)), reported);
}

#[test]
fn milestone_arguments() {
    let sent = |milestone| {
        let patch = IssuePatch {
            milestone,
            ..IssuePatch::default()
        };
        patch_arguments(&"i".into(), &patch)
    };
    assert_eq!(sent(None), json!({ "id": "i" }));
    assert_eq!(
        sent(Some(Some("m".into()))),
        json!({ "id": "i", "milestone": "m" })
    );
    assert_eq!(sent(Some(None)), json!({ "id": "i", "milestone": null }));
}

// AssigneeTests, testMCPAssigneeParsing
#[test]
fn an_assignee_is_a_name_or_an_object() {
    let read = |assignee: Value, viewer: Option<&str>| {
        let row = json!({ "uuid": UUID, "id": "ENG-1", "title": "t", "assignee": assignee });
        let row: IssueRow = serde_json::from_value(row).unwrap();
        let found = row.issue(&[], viewer).unwrap().assignee?;
        Some((found.name, found.is_you))
    };
    let ada = |is_you| Some(("Ada".to_owned(), is_you));
    assert_eq!(read(json!("Ada"), Some("Ada")), ada(true));
    assert_eq!(read(json!("Ada"), None), ada(false));
    assert_eq!(read(json!({ "name": "Ada" }), Some("Bo")), ada(false));
    assert_eq!(
        read(json!({ "name": "Ada", "isMe": true }), None),
        ada(true)
    );
    assert_eq!(read(json!(""), None), None);
    assert_eq!(read(Value::Null, None), None);
}
