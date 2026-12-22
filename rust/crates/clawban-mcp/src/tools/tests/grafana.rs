use clawban_engine::for_mcp::{Datasource, GrafanaError, QueryResult};
use clawban_engine::ports::fakes::{FakeGrafana, FakeLookups};

use super::*;

const NOT_SET_UP: &str = "Grafana isn't set up";

fn source(uid: &str, name: &str, kind: &str) -> Datasource {
    Datasource {
        uid: uid.to_owned(),
        name: name.to_owned(),
        kind: kind.to_owned(),
        is_default: false,
    }
}

fn table(rows: usize) -> QueryResult {
    QueryResult::Table {
        columns: vec!["host".to_owned(), "load".to_owned()],
        rows: (0..rows)
            .map(|n| vec![format!("host-{n}"), n.to_string()])
            .collect(),
    }
}

fn rig(answers: Vec<(&str, Result<QueryResult, GrafanaError>)>) -> Rig {
    let answers = answers.into_iter();
    Rig::beside(FakeLookups {
        grafana: Some(FakeGrafana {
            sources: vec![
                source("p1", "mimir", "prometheus"),
                source("l1", "loki", "loki"),
            ],
            answers: answers.map(|(q, said)| (q.to_owned(), said)).collect(),
        }),
        ..FakeLookups::default()
    })
}

#[test]
fn datasources_say_whether_a_canvas_may_read_them() {
    let said = rig(vec![]).ok(From::User, "clawban_grafana_datasources", json!({}));
    assert!(
        said.starts_with(
            "mimir — uid p1, prometheus\nloki — uid l1, loki (not allowed in canvases)"
        ),
        "{said}"
    );
    let sources = &data(&said)["datasources"];
    assert_eq!(
        sources[0],
        json!({"uid": "p1", "name": "mimir", "type": "prometheus", "allowed": true})
    );
    assert_eq!(sources[1]["allowed"], false);
}

#[test]
fn a_query_shows_its_first_rows_and_how_many_there_are() {
    let rig = rig(vec![("select 1", Ok(table(8)))]);
    let query = json!({"datasource": "clicks", "sql": "select 1"});
    let said = rig.ok(From::User, "clawban_grafana_query", query);
    let columns = Fence::found_in(std::slice::from_ref(&said))[0].inline("host, load");
    let own = format!("8 row(s); columns: {columns}.");
    assert!(below(&said).starts_with(&own), "{said}");
    let data = data(&said);
    assert_eq!(data["total_rows"], 8);
    assert_eq!(data["rows"].as_array().unwrap().len(), 5);
    let nowhere = rig.refused(From::User, "clawban_grafana_query", json!({"expr": "up"}));
    assert!(nowhere.contains("datasource"), "{nowhere}");
}

#[test]
fn without_grafana_both_tools_say_how_to_set_it_up() {
    let rig = Rig::new();
    let query = json!({"datasource": "mimir", "expr": "up"});
    for (tool, args) in [
        ("clawban_grafana_datasources", json!({})),
        ("clawban_grafana_query", query),
    ] {
        let said = rig.refused(From::User, tool, args);
        assert!(said.starts_with(NOT_SET_UP), "{said}");
    }
}

#[test]
fn a_canvass_queries_are_tried_when_it_is_published() {
    let not_allowed = GrafanaError::NotAllowed {
        name: "loki".to_owned(),
        kind: "loki".to_owned(),
    };
    let rig = rig(vec![
        ("up", Ok(table(0))),
        ("logs", Err(not_allowed)),
        ("load", Ok(table(2))),
    ]);
    rig.board("Trails");
    let publish = |rig: &Rig, expr: &str| {
        let data = json!({"cpu": {"datasource": "mimir", "expr": expr}});
        let args = json!({"board": "Trails", "html": "x", "data": data});
        rig.ok(From::User, "clawban_canvas_publish", args)
    };
    let said = publish(&rig, "up");
    assert!(said.contains("Query \"cpu\" returned no rows"), "{said}");
    let said = publish(&rig, "logs");
    let why = "may only read Prometheus and ClickHouse";
    assert!(said.contains(why), "{said}");
    let said = publish(&rig, "load");
    assert!(!said.contains("Query \"cpu\""), "{said}");

    let bare = Rig::new();
    bare.board("Trails");
    let said = publish(&bare, "up");
    assert!(said.contains(NOT_SET_UP), "{said}");
}
