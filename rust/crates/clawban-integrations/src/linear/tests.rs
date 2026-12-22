//! The two clients against made-up servers, from `LinearOAuthTests` and `LinearMilestoneClientTests`.

use std::sync::Arc;

use clawban_domain::card::Priority;
use clawban_domain::ids::LinearMilestoneId;
use clawban_domain::secrets::{Redacted, SecretKey};
use clawban_domain::time::Span;
use serde_json::{Value, json};

use super::api::{IssueDraft, IssuePatch, IssueWriter, LinearApi};
use super::fixtures::{Saved, Secrets, TestClock, api_key, at, fixture, now, sign_in};
use super::graphql::GraphQlClient;
use super::model::IssueMilestone;
use super::oauth::{OAuthError, Tokens};
use super::{LinearError, connect};
use crate::http::fake::{FakeHttp, response};
use crate::http::{HttpError, Response};

const KEY: &str = "lin_api_ok";

fn graphql(http: Arc<FakeHttp>) -> GraphQlClient {
    GraphQlClient::new(&api_key(KEY), http, TestClock::still()).unwrap()
}

fn draft() -> IssueDraft {
    IssueDraft {
        team: "t".into(),
        project: Some("p".into()),
        state: None,
        title: "x".to_owned(),
        description: String::new(),
        priority: Priority::None,
        due: None,
        milestone: None,
    }
}

/// Answers every mutation as if it worked.
fn writable() -> Arc<FakeHttp> {
    let issue = json!({
        "id": "i1", "identifier": "ENG-1", "url": "u", "updatedAt": "2026-12-05T10:00:00.000Z",
        "title": "x", "description": null,
    });
    let answer = json!({ "data": {
        "issueCreate": { "success": true, "issue": issue },
        "issueUpdate": { "success": true, "issue": issue },
        "issueArchive": { "success": true },
        "projectMilestoneCreate": { "success": true, "projectMilestone": { "id": "ms-new", "name": "Gamma" } },
        "projectMilestoneUpdate": { "success": true, "projectMilestone": { "id": "ms-1", "name": "Alpha 2" } },
    } });
    FakeHttp::always(200, &answer.to_string())
}

/// The `input` of the last request.
fn input(http: &FakeHttp) -> Value {
    http.requests().last().unwrap().sent_json()["variables"]["input"].clone()
}

#[test]
fn an_api_key_goes_bare_to_graphql() {
    let http = FakeHttp::always(200, r#"{"data":{"viewer":{"name":"Ada"}}}"#);
    let linear = connect(
        &api_key(KEY),
        http.clone(),
        TestClock::still(),
        Saved::default().callback(),
    );
    assert_eq!(linear.unwrap().viewer_name().unwrap(), "Ada");
    assert_eq!(http.paths(), ["/graphql"]);
    assert_eq!(http.requests()[0].sent_header("Authorization"), Some(KEY));
}

#[test]
fn a_rejected_api_key_is_not_retried() {
    for status in [400, 401] {
        let http = FakeHttp::always(status, fixture!("error_auth"));
        let refused = graphql(http.clone()).viewer_name();
        assert_eq!(refused, Err(LinearError::KeyRefused));
        assert_eq!(http.requests().len(), 1);
    }
}

#[test]
fn a_sign_in_wins_over_an_api_key() {
    let http = FakeHttp::always(500, "");
    let used = |secrets: &Secrets| {
        http.clear();
        let save = Saved::default().callback();
        let linear = connect(secrets, http.clone(), TestClock::still(), save);
        linear.map(|linear| {
            let _ = linear.viewer_name();
            http.paths()
        })
    };
    let mut both = sign_in("fresh", Span::hours(1));
    both.0.extend(api_key(KEY).0);
    assert_eq!(used(&both).unwrap(), ["/mcp"]);
    assert_eq!(used(&api_key(KEY)).unwrap(), ["/graphql"]);
    assert_eq!(used(&Secrets::default()), Err(LinearError::NotConnected));
    assert_eq!(used(&api_key("  ")), Err(LinearError::NotConnected));
}

#[test]
fn errors_are_told_apart() {
    let ask = |status, body: &str| graphql(FakeHttp::always(status, body)).viewer_name();
    let limited = LinearError::RateLimited { until: None };
    assert_eq!(ask(400, fixture!("error_rate_limited")), Err(limited));
    let refused = "A duplicate needs the issue it duplicates.".to_owned();
    assert_eq!(
        ask(200, fixture!("error_refused")),
        Err(LinearError::Refused(refused))
    );
    assert_eq!(ask(503, "<html>"), Err(LinearError::Unavailable(503)));
    assert_eq!(ask(200, "<html>"), Err(LinearError::Unreadable));
    assert_eq!(
        ask(200, r#"{"data":{"viewer":null}}"#),
        Err(LinearError::Unreadable)
    );

    let reset = now() + Span::minutes(5);
    let http = FakeHttp::new(move |_| {
        let header = (
            "x-ratelimit-requests-reset".to_owned(),
            reset.unix_millis().to_string(),
        );
        Ok(Response {
            headers: vec![header],
            ..response(429, "")
        })
    });
    let limited = LinearError::RateLimited { until: Some(reset) };
    assert_eq!(graphql(http).viewer_name(), Err(limited));

    // Only a refusal of the very change undoes it.
    assert!(LinearError::Refused(String::new()).is_refusal());
    for passing in [
        LinearError::KeyRefused,
        LinearError::RateLimited { until: None },
        LinearError::Unavailable(500),
        LinearError::Http(HttpError::TimedOut),
        LinearError::SignIn(OAuthError::Expired),
    ] {
        assert!(!passing.is_refusal(), "{passing}");
    }
}

#[test]
fn issues_are_read_page_by_page() {
    let http = FakeHttp::new(|request| {
        let is_second = request.sent_json()["variables"]["after"] == "next";
        Ok(response(
            200,
            if is_second {
                fixture!("issues_page_2")
            } else {
                fixture!("issues_page_1")
            },
        ))
    });
    let listing = graphql(http.clone())
        .issues(&"t".into(), Some(&"p".into()))
        .unwrap();
    assert!(listing.is_complete);
    let [first, second] = &listing.items[..] else {
        panic!("{listing:?}")
    };
    assert_eq!(first.identifier, "ENG-1");
    assert_eq!(
        (first.priority, &first.description[..]),
        (Priority::High, "")
    );
    assert_eq!(first.updated_at, Some(at("2026-12-01T10:00:00Z")));
    assert_eq!(first.due.unwrap().to_string(), "2026-12-25");
    assert_eq!(first.labels, ["bug"]);
    assert!(first.assignee.as_ref().unwrap().is_you);
    assert_eq!(second.parent.as_ref().unwrap().identifier, "ENG-1");
    assert!(first.parent.is_none());
    let filter = &http.requests()[0].sent_json()["variables"]["filter"];
    assert_eq!(filter["team"]["id"]["eq"], "t");
    assert_eq!(filter["project"]["id"]["eq"], "p");
}

#[test]
fn a_list_cut_short_says_so() {
    let http = FakeHttp::always(200, fixture!("issues_page_1"));
    let listing = graphql(http.clone()).issues(&"t".into(), None).unwrap();
    assert_eq!((listing.items.len(), listing.is_complete), (20, false));
    assert_eq!(http.requests().len(), 20);
}

#[test]
fn one_issue_comes_with_its_comments_when_asked() {
    let http = FakeHttp::always(200, fixture!("issue"));
    let issue = graphql(http.clone()).issue("ENG-42", true).unwrap();
    assert_eq!((&issue.team.name[..], issue.labels.len()), ("Eng", 2));
    let authors: Vec<_> = issue.comments.iter().map(|c| c.author.as_deref()).collect();
    assert_eq!(authors, [Some("Ana"), None]);
    assert_eq!(
        http.requests()[0].sent_json()["variables"]["withComments"],
        true
    );

    let gone = graphql(FakeHttp::always(200, r#"{"data":{"issue":null}}"#)).issue("ENG-9", false);
    assert_eq!(gone.unwrap_err().to_string(), "Linear has no issue ENG-9.");
}

#[test]
fn states_come_in_linears_order() {
    let http = FakeHttp::always(
        200,
        r##"{"data":{"team":{"states":{"nodes":[
            {"id":"b","name":"Done","type":"completed","position":2,"color":"#5e6ad2"},
            {"id":"a","name":"Todo","type":"unstarted","position":1.5,"color":"none"},
            {"id":"c","name":"Later","type":"brand-new","position":3,"color":null}]}}}}"##,
    );
    let states = graphql(http).states(&"t".into()).unwrap();
    let names: Vec<_> = states.iter().map(|s| &s.state.name[..]).collect();
    assert_eq!(names, ["Todo", "Done", "Later"]);
    let color = states[1].color.map(|c| c.to_string());
    assert_eq!((states[0].color, color.as_deref()), (None, Some("#5E6AD2")));
}

#[test]
fn a_mutation_that_did_not_work_is_a_refusal() {
    let http = FakeHttp::always(200, r#"{"data":{"issueArchive":{"success":false}}}"#);
    let refused = graphql(http).archive_issue(&"i1".into()).unwrap_err();
    assert!(refused.is_refusal(), "{refused}");
}

// LinearMilestoneClientTests

fn sent_for(patch: &IssuePatch) -> Value {
    let http = writable();
    graphql(http.clone())
        .update_issue(&"i1".into(), patch)
        .unwrap();
    input(&http)
}

fn milestone(to: Option<&str>) -> IssuePatch {
    IssuePatch {
        milestone: Some(to.map(LinearMilestoneId::from)),
        ..IssuePatch::default()
    }
}

#[test]
fn update_set_sends_milestone_id() {
    let patch = IssuePatch {
        title: Some("t".to_owned()),
        ..milestone(Some("ms-1"))
    };
    assert_eq!(
        sent_for(&patch),
        json!({ "title": "t", "projectMilestoneId": "ms-1" })
    );
}

#[test]
fn update_clear_sends_null() {
    assert_eq!(
        sent_for(&milestone(None)),
        json!({ "projectMilestoneId": null })
    );
}

#[test]
fn update_keep_omits_key() {
    assert_eq!(sent_for(&IssuePatch::default()), json!({}));
    let no_due = IssuePatch {
        due: Some(None),
        project: Some(None),
        ..IssuePatch::default()
    };
    assert_eq!(
        sent_for(&no_due),
        json!({ "dueDate": null, "projectId": null })
    );
}

#[test]
fn create_issue_milestone() {
    let http = writable();
    let linear = graphql(http.clone());
    let plain = json!({ "teamId": "t", "projectId": "p", "title": "x", "priority": 0 });
    linear.create_issue(&draft()).unwrap();
    assert_eq!(input(&http), plain);
    let with = IssueDraft {
        milestone: Some("ms-2".into()),
        ..draft()
    };
    let saved = linear.create_issue(&with).unwrap();
    assert_eq!(input(&http)["projectMilestoneId"], "ms-2");
    assert_eq!(saved.kept, Some(("x".to_owned(), String::new())));
}

#[test]
fn list_milestones_decodes() {
    let http = FakeHttp::always(200, fixture!("milestones"));
    let found = graphql(http).project_milestones(&"p".into()).unwrap();
    assert_eq!(found.url.as_deref(), Some("https://linear.app/x/project/p"));
    let [alpha, beta] = &found.milestones[..] else {
        panic!("{found:?}")
    };
    assert_eq!(
        (&alpha.name[..], alpha.description.as_deref()),
        ("Alpha", Some("first"))
    );
    assert_eq!(
        (&beta.name[..], &beta.description, beta.updated_at),
        ("Beta", &None, None)
    );
    assert!(found.is_complete);
}

#[test]
fn create_and_update_milestone() {
    let http = writable();
    let linear = graphql(http.clone());
    let made = linear.create_milestone(&"p".into(), "Gamma", None).unwrap();
    assert_eq!((made.id.as_str(), &made.name[..]), ("ms-new", "Gamma"));
    assert_eq!(input(&http), json!({ "projectId": "p", "name": "Gamma" }));
    let kept = linear
        .update_milestone(&"ms-1".into(), "Alpha 2", Some("x"))
        .unwrap();
    assert_eq!((kept.id.as_str(), &kept.name[..]), ("ms-1", "Alpha 2"));
    assert_eq!(
        input(&http),
        json!({ "name": "Alpha 2", "description": "x" })
    );
}

#[test]
fn issues_query_decodes_project_milestone() {
    let read = |page| {
        let listing = graphql(FakeHttp::always(200, page)).issues(&"t".into(), None);
        listing.unwrap().items.swap_remove(0).milestone
    };
    let reported = IssueMilestone::Reported(Some("ms-1".into()));
    assert_eq!(read(fixture!("issues_page_1")), reported);
    assert_eq!(
        read(fixture!("issues_page_2")),
        IssueMilestone::Reported(None)
    );
}

/// Every client and every error, printed after a known secret went through.
#[test]
fn no_secret_is_ever_printed() {
    const SECRETS: [&str; 4] = [
        "lin_api_tops3cret",
        "access-tops3cret",
        "refresh-tops3cret",
        "tops3cret",
    ];
    let json = format!(
        r#"{{"accessToken":"{}","refreshToken":"{}","clientID":"c"}}"#,
        SECRETS[1], SECRETS[2]
    );
    let both = Secrets(vec![
        (SecretKey::LinearApiKey, SECRETS[0].to_owned()),
        (SecretKey::LinearOAuthTokens, json.clone()),
    ]);
    let mut printed = format!("{:?}", Tokens::from_saved(&json).unwrap());
    // A server that repeats everything it was sent, in every way it can answer.
    for status in [200, 302, 400, 401, 403, 404, 429, 500] {
        for shape in 0..5 {
            let http = FakeHttp::new(move |request| {
                let headers = request.headers.iter();
                let heard: Vec<_> = headers.map(|(_, value)| value.expose().clone()).collect();
                let heard = format!("{} {}", heard.join(" "), request.text());
                let body = match shape {
                    0 => json!({ "errors": [{ "message": heard }] }),
                    1 => json!({ "error": { "code": -32602, "message": heard } }),
                    2 => json!({ "result": { "isError": true, "content": [{ "text": heard }] } }),
                    3 => json!({ "error": heard, "error_description": heard }),
                    _ => json!(heard),
                };
                Ok(response(status, &body.to_string()))
            });
            let save = Saved::default().callback();
            let keyed = GraphQlClient::new(&both, http.clone(), TestClock::still()).unwrap();
            let signed_in =
                super::mcp::McpClient::new(&both, http.clone(), TestClock::still(), save).unwrap();
            printed += &format!("{keyed:?} {keyed:#?} {signed_in:?} {signed_in:#?}");
            for linear in [&keyed as &dyn LinearApi, &signed_in] {
                let errors = [
                    linear.viewer_name().unwrap_err(),
                    linear.create_issue(&draft()).unwrap_err(),
                    linear.archive_issue(&"i".into()).unwrap_err(),
                ];
                for error in errors {
                    printed += &format!("{error} {error:?} ");
                }
            }
            printed += &format!("{:?}", http.requests());
        }
    }
    for error in [
        LinearError::Http(HttpError::Connection("refused".to_owned())),
        LinearError::SignIn(OAuthError::Mismatch),
    ] {
        printed += &format!("{error} {error:?}");
    }
    printed += &format!("{:?}", Redacted::new(SECRETS[0]));
    for secret in SECRETS {
        let found = printed
            .find(secret)
            .map(|at| &printed[at.saturating_sub(200)..at]);
        assert_eq!(found, None);
    }
}
