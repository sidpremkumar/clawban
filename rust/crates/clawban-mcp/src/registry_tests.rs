use std::collections::BTreeMap;

use super::*;

fn parse(body: &str) -> Call {
    Call::parse(body.as_bytes(), Bearer::Main).unwrap()
}

#[test]
fn every_definition_is_the_swift_apps() {
    let ours: Value = serde_json::from_str(definitions()).unwrap();
    let ours = ours["tools"].clone();
    let swift = include_str!("../fixtures/swift-tools.json");
    let swift: Value = serde_json::from_str(swift).unwrap();
    let by_name = |all: &Value| -> BTreeMap<String, Value> {
        let tools = all.as_array().unwrap().iter();
        tools
            .map(|t| (t["name"].as_str().unwrap().to_owned(), t.clone()))
            .collect()
    };
    let (ours_by_name, swift_by_name) = (by_name(&ours), by_name(&swift));
    let names = |all: &BTreeMap<String, Value>| all.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&ours_by_name), names(&swift_by_name));
    for (name, definition) in &swift_by_name {
        assert_eq!(&ours_by_name[name], definition, "{name}");
    }
    // The order is what an agent reads first.
    assert_eq!(ours, swift);
    assert_eq!(ours_by_name.len(), 55);
    println!("{} of 55 schemas match the Swift app's", ours_by_name.len());
}

#[test]
fn a_tool_is_filed_under_the_name_in_its_definition() {
    for tool in tools::ALL {
        let definition: Value = serde_json::from_str(tool.schema).unwrap();
        assert_eq!(definition["name"], tool.name);
    }
}

#[test]
fn the_names_from_when_captains_were_masters_still_work() {
    let call = parse(
        r#"{"name":"clawban_set_master","arguments":{"master_thread_id":"t","by":"master"}}"#,
    );
    assert_eq!(call.name, "clawban_set_mate");
    assert_eq!(
        Value::Object(call.arguments),
        serde_json::json!({"mate_thread_id": "t", "by": "mate"})
    );

    let call = parse(r#"{"name":"clawban_tell_master","arguments":{"by":"captain"}}"#);
    assert_eq!(call.name, "clawban_tell_mate");
    assert_eq!(call.arguments["by"], "mate");

    // The new name wins when both are there.
    let both = r#"{"name":"x","arguments":{"start_master":true,"start_mate":false,"make_me_master":true}}"#;
    let call = parse(both);
    assert_eq!(
        (
            &call.arguments["start_mate"],
            &call.arguments["make_me_mate"]
        ),
        (&false.into(), &true.into())
    );
}

#[test]
fn a_call_needs_only_a_name() {
    let call = parse(r#"{"name":"x"}"#);
    assert_eq!(call.context, Context::default());
    assert!(call.arguments.is_empty());
    assert!(
        parse(r#"{"name":"x","arguments":[1],"context":null}"#)
            .arguments
            .is_empty()
    );
    let from =
        parse(r#"{"name":"x","context":{"t3ThreadId":"t","rexBlockId":"","clawbanAgentId":"a"}}"#);
    let thread = Some("t".into());
    assert_eq!(
        from.context,
        Context {
            thread,
            block: None
        }
    );
    for bad in ["", "[]", "{}", r#"{"name":1}"#, r#"{"arguments":{}}"#] {
        assert_eq!(
            Call::parse(bad.as_bytes(), Bearer::Main),
            Err(NotACall),
            "{bad}"
        );
    }
}

#[test]
fn an_answer_is_mcp_content() {
    let reply = Reply {
        text: "Hi".into(),
        is_error: true,
    };
    let body = Response::from(reply).body;
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"content": [{"type": "text", "text": "Hi"}], "isError": true})
    );
    let broken: Value = serde_json::from_slice(&broke().body).unwrap();
    assert_eq!(broken["isError"], true);
}
