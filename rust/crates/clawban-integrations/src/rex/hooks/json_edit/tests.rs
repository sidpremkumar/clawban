use super::*;

const FILE: &str = "{\n    \"b\": 1.0e3,\n    \"a\": {\"x\": [1,2 , 3], \"\\u0062\": \"é\\/\"},\n    \"list\": [\n        true\n    ],\n    \"none\": {}\n}\n";

fn at<'a>(root: &'a Node, path: &[&str]) -> &'a Node {
    path.iter().fold(root, |node, key| node.get(key).unwrap())
}

#[test]
fn every_value_has_its_place() {
    let root = parse(FILE).unwrap();
    assert_eq!(&FILE[at(&root, &["b"]).span.clone()], "1.0e3");
    assert_eq!(&FILE[at(&root, &["a", "x"]).span.clone()], "[1,2 , 3]");
    assert_eq!(at(&root, &["a", "b"]).text(), Some("é/"));
    assert_eq!(
        &FILE[root.members()[1].span.clone()],
        "\"a\": {\"x\": [1,2 , 3], \"\\u0062\": \"é\\/\"}"
    );
    assert_eq!(at(&root, &["list"]).items().unwrap().len(), 1);
}

#[test]
fn additions_follow_the_layout_and_removing_them_restores_the_text() {
    let root = parse(FILE).unwrap();
    let new = New::Object(vec![("k", New::List(vec![New::Text("v/\"")]))]);
    let added = insert(FILE, &root, Some("new"), &new);
    assert!(added.ends_with(
        "    \"none\": {},\n    \"new\": {\n        \"k\": [\n            \"v/\\\"\"\n        ]\n    }\n}\n"
    ));
    let last = parse(&added).unwrap().members().len() - 1;
    assert_eq!(remove(&added, &parse(&added).unwrap(), last), FILE);

    let compact = insert(FILE, at(&root, &["a", "x"]), None, &new);
    assert!(
        compact.contains("[1,2 , 3, {\"k\": [\"v/\\\"\"]}], "),
        "{compact}"
    );
    let spread = insert(FILE, at(&root, &["list"]), None, &New::Text("t"));
    assert!(
        spread.contains("        true,\n        \"t\"\n    ],"),
        "{spread}"
    );
    let filled = insert(FILE, at(&root, &["none"]), Some("k"), &New::Text("t"));
    assert!(
        filled.contains("\"none\": {\n        \"k\": \"t\"\n    }\n}"),
        "{filled}"
    );
}

#[test]
fn other_layouts_are_kept_too() {
    let value = New::Object(vec![("k", New::Text("v"))]);
    let add = |text: &str| insert(text, &parse(text).unwrap(), Some("n"), &value);
    assert_eq!(add("{\"a\":1}"), "{\"a\":1, \"n\": {\"k\": \"v\"}}");
    assert_eq!(add("{}"), "{\n  \"n\": {\n    \"k\": \"v\"\n  }\n}");
    assert_eq!(
        add("{\r\n\t\"a\": 1\r\n}"),
        "{\r\n\t\"a\": 1,\r\n\t\"n\": {\r\n\t\t\"k\": \"v\"\r\n\t}\r\n}"
    );
}

#[test]
fn removing_takes_one_comma_along() {
    let text = "[1, 2,3]";
    let root = parse(text).unwrap();
    assert_eq!(remove(text, &root, 0), "[2,3]");
    assert_eq!(remove(text, &root, 1), "[1,3]");
    assert_eq!(remove(text, &root, 2), "[1, 2]");
    assert_eq!(remove("[ 1 ]", &parse("[ 1 ]").unwrap(), 0), "[]");
}

#[test]
fn anything_doubtful_is_refused() {
    for bad in ["", "{", "{\"a\":1,}", "{\"a\":1} x", "// c\n{}", "{'a':1}"] {
        assert!(matches!(parse(bad), Err(JsonError::Invalid(_))), "{bad}");
    }
    let twice = "{\"a\": {\"b\": 1, \"\\u0062\": 2}}";
    assert_eq!(parse(twice), Err(JsonError::Duplicate("b".to_owned())));
}

proptest::proptest! {
    #[test]
    fn whatever_is_added_can_be_taken_out_again(
        keys in proptest::collection::btree_map("[a-z\"\\\\é]{0,4}", -5i32..5, 1..5),
        indent in proptest::sample::select(vec!["", " ", "  ", "\t"]),
        new in ".{0,8}",
    ) {
        let newline = if indent.is_empty() { "" } else { "\n" };
        let members: Vec<_> = keys
            .iter()
            .map(|(key, value)| format!("{newline}{indent}{}:{value}", quoted(key)))
            .collect();
        let text = format!("{{{}{newline}}}", members.join(","));
        let added = insert(&text, &parse(&text).unwrap(), Some("NEW"), &New::Text(&new));
        let root = parse(&added).unwrap();
        proptest::prop_assert_eq!(root.get("NEW").and_then(Node::text), Some(new.as_str()));
        proptest::prop_assert_eq!(remove(&added, &root, keys.len()), text);
    }
}
