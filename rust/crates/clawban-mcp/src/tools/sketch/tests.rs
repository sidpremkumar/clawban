use serde_json::{Value, json};

use super::*;

fn page(spec: Value) -> Result<String, Refusal> {
    serde_json::from_value::<Sketch>(spec).unwrap().html()
}

/// What the page's script is given.
#[track_caller]
fn data(page: &str) -> Value {
    let (_, data) = page.split_once("var s=").unwrap();
    let (data, _) = data.split_once(";if(window.clawban").unwrap();
    serde_json::from_str(data).unwrap()
}

fn flow() -> Value {
    json!({"title": "Cutover <plan>", "blocks": [{
        "type": "flow",
        "nodes": [
            {"id": "a", "label": "Access rules to Terraform", "note": "needs your OK on apply", "tone": "warn"},
            {"id": "b", "label": "Move all 36 apps", "tone": "good"},
            {"id": "c", "label": "Retire old cluster"},
        ],
        "edges": [
            {"from": "a", "to": "b", "label": "then"},
            {"from": "b", "to": "c", "dashed": true},
            {"from": "c", "to": "a"},
        ],
    }]})
}

#[test]
fn a_flow_hands_the_page_its_data_and_keeps_a_plain_list() {
    let page = page(flow()).unwrap();
    assert!(page.contains("clawban.diagram('#nkf0',s)"));
    assert!(page.contains("Cutover &lt;plan&gt;") && !page.contains("<plan>"));
    assert_eq!(page.matches("<script>").count(), 1);
    assert!(page.contains("<li>Access rules to Terraform → Move all 36 apps (then)</li>"));
    let data = data(&page);
    assert_eq!(data["nodes"].as_array().unwrap().len(), 3);
    assert_eq!(data["nodes"][0]["status"], "warn");
    assert_eq!(data["nodes"][1]["status"], "done");
    assert_eq!(data["nodes"][0]["sub"], "needs your OK on apply");
    let edges = data["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 3, "the arrow that closes a circle stays");
    assert_eq!(data.get("steps"), None);
}

#[test]
fn what_an_agent_wrote_cant_end_the_script() {
    let page = page(json!({"blocks": [{
        "type": "flow", "direction": "tb", "legend": {"done": "live already", "bogus": "x"},
        "nodes": [
            {"id": "a", "label": "</script><b>A", "status": "running", "detail": "Reads <!-- the topic", "group": "Prod"},
            {"id": "b", "label": "B", "status": "nonsense"},
            {"id": "a", "label": "again"},
        ],
        "edges": [{"from": "a", "to": "b", "live": true}, {"from": "a", "to": "gone"}],
    }]}))
    .unwrap();
    assert_eq!(page.matches("</script>").count(), 1);
    assert!(!page.contains("<!--"));
    let data = data(&page);
    let nodes = data["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 2, "an id counts once");
    assert_eq!(nodes[0]["label"], "</script><b>A");
    assert_eq!(nodes[0]["status"], "running");
    assert_eq!(nodes[0]["group"], "Prod");
    assert_eq!(nodes[1].get("status"), None);
    assert_eq!(
        data["edges"],
        json!([{"from": "a", "to": "b", "live": true}])
    );
    assert_eq!(data["direction"], "TB");
    assert_eq!(data["legend"], json!({"done": "live already"}));
}

#[test]
fn a_walkthrough_keeps_only_the_steps_that_lead_somewhere() {
    let page = page(json!({"blocks": [{
        "type": "flow",
        "nodes": [
            {"id": "b", "label": "Browser"},
            {"id": "g", "label": "Gateway"},
            {"id": "o", "label": "Orders"},
        ],
        "edges": [{"from": "b", "to": "g"}, {"from": "g", "to": "o"}],
        "steps": [
            {"from": "b", "to": "g", "say": "POST /orders", "payload": "{\"cart\":1}"},
            {"from": "g", "to": "o", "say": "Forward"},
            {"node": "o", "say": "Orders owns it"},
            {"from": "g", "to": "nope", "say": "nowhere"},
            {"from": "b", "to": "g"},
            {"node": "zzz", "say": "nowhere either"},
        ],
    }]}))
    .unwrap();
    let steps = &data(&page)["steps"];
    assert_eq!(steps.as_array().unwrap().len(), 3);
    assert_eq!(steps[0]["payload"], "{\"cart\":1}");
    assert_eq!(steps[2]["node"], "o");
}

#[test]
fn a_flow_may_have_forty_nodes() {
    let node = |n: usize| json!({"id": format!("n{n}"), "label": format!("Node {n}")});
    let edge = |n: usize| json!({"from": format!("n{}", n - 1), "to": format!("n{n}")});
    let nodes: Vec<_> = (0..45).map(node).collect();
    let edges: Vec<_> = (1..45).map(edge).collect();
    let page = page(json!({"blocks": [{"type": "flow", "nodes": nodes, "edges": edges}]})).unwrap();
    assert_eq!(data(&page)["nodes"].as_array().unwrap().len(), MAX_NODES);
    assert_eq!(
        data(&page)["edges"].as_array().unwrap().len(),
        MAX_NODES - 1
    );
}

#[test]
fn options_checklists_and_notes_are_drawn() {
    let page = page(json!({"blocks": [
        {"type": "compare", "columns": [
            {"title": "Wait", "points": ["one pause"], "verdict": "my pick", "tone": "good"},
            {"title": "Move 35"},
        ]},
        {"type": "steps", "items": [
            {"label": "Terraform PR", "status": "doing"},
            {"label": "Apply", "status": "bogus"},
        ]},
        {"type": "note", "text": "Say go", "tone": "ask"},
    ]}))
    .unwrap();
    for part in [
        "nk-card t-good",
        "my pick",
        "<li>one pause</li>",
        "st-doing",
        "st-todo",
        "nk-sticky t-ask",
    ] {
        assert!(page.contains(part), "{part}");
    }
}

#[test]
fn a_block_that_cant_be_drawn_says_why() {
    for (spec, why) in [
        (json!({}), "The sketch needs `blocks`"),
        (json!({"blocks": "none"}), "The sketch needs `blocks`"),
        (
            json!({"blocks": [{"type": "pie"}]}),
            "Unknown block type \"pie\"",
        ),
        (
            json!({"blocks": [{"type": "flow", "nodes": []}]}),
            "A flow needs `nodes`: [{id, label}].",
        ),
        (
            json!({"blocks": [{"type": "compare"}]}),
            "A compare needs `columns`",
        ),
        (
            json!({"blocks": [{"type": "steps"}]}),
            "Steps needs `items`",
        ),
    ] {
        let said = page(spec).unwrap_err().to_string();
        assert!(said.starts_with(why), "{said}");
    }
}

#[test]
fn slips_are_passed_over() {
    let page = page(json!({"title": 7, "blocks": [{
        "type": "Flow", "height": "tall",
        "nodes": [{"id": "x", "label": "X", "note": 3}, {"id": "x", "label": "again"}, {"note": "nameless"}],
        "edges": [{"from": "x", "to": "nope"}, {"from": "x", "to": "x"}, {}],
    }]}))
    .unwrap();
    assert!(!page.contains("<h1"));
    assert_eq!(
        data(&page),
        json!({"edges": [], "nodes": [{"id": "x", "label": "X"}]})
    );
}
