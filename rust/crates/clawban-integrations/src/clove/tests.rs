use super::*;

const T3CODE_FILE: &str = r#"{
  "$schema": "https://t3.codes/schema/t3.json",
  "iconPath": "assets/dev/icon.png",
  "scripts": [
    {
      "name": "Setup Worktree",
      "command": "node scripts/setup-worktree.ts",
      "runOnWorktreeCreate": true
    }
  ]
}
"#;

#[test]
fn layouts() {
    assert_eq!(layout(None), Layout::None);
    for (text, expected) in [
        (T3CODE_FILE, Layout::None),
        ("not json", Layout::Invalid),
        ("[1]", Layout::Invalid),
        (
            r#"{"worktreeLayout": {"create": "  clove new x"}}"#,
            Layout::Clove,
        ),
        (
            r#"{"worktreeLayout": {"create": "./scripts/layout.sh"}}"#,
            Layout::Other,
        ),
        (
            r#"{"worktreeLayout": {"create": "cloverleaf"}}"#,
            Layout::Other,
        ),
        (r#"{"worktreeLayout": 5}"#, Layout::Other),
    ] {
        assert_eq!(layout(Some(text)), expected, "{text}");
    }
}

#[test]
fn enabling_makes_a_new_file() {
    let text = enabling(None).unwrap();
    assert_eq!(layout(Some(&text)), Layout::Clove);
    let root = json_edit::parse(&text).unwrap();
    let layout = root.get(LAYOUT).unwrap();
    assert_eq!(layout.get("create").and_then(Node::text), Some(CREATE));
    assert_eq!(layout.get("remove").and_then(Node::text), Some(REMOVE));
    assert_eq!(root.get("$schema").and_then(Node::text), Some(SCHEMA_URL));
    assert_eq!(disabling(&text), None, "a file left with only $schema goes");
}

#[test]
fn only_the_layout_changes() {
    let text = enabling(Some(T3CODE_FILE)).unwrap();
    assert_eq!(layout(Some(&text)), Layout::Clove);
    // Everything before and after the added member is what it was, byte for byte.
    let root = json_edit::parse(&text).unwrap();
    let added = &root.members().last().unwrap().span;
    let kept = T3CODE_FILE.strip_suffix("\n}\n").unwrap();
    assert_eq!(text[..added.start], format!("{kept},\n  "));
    assert_eq!(&text[added.end..], "\n}\n");
    assert!(text[added.clone()].starts_with("\"worktreeLayout\": {\n    \"create\": \"clove new"));
    assert_eq!(
        enabling(Some(&text)).unwrap(),
        text,
        "twice changes nothing"
    );
    assert_eq!(
        disabling(&text).unwrap(),
        T3CODE_FILE,
        "and back, byte for byte"
    );
}

#[test]
fn indentation_follows_the_file() {
    let tabbed = "{\n\t\"iconPath\": \"a.png\"\n}";
    let text = enabling(Some(tabbed)).unwrap();
    assert!(
        text.contains("\n\t\"worktreeLayout\": {\n\t\t\"create\""),
        "{text}"
    );
    assert_eq!(disabling(&text).unwrap(), tabbed);
}

#[test]
fn empty_objects_and_one_line_files() {
    let from_empty = enabling(Some("{}")).unwrap();
    assert_eq!(layout(Some(&from_empty)), Layout::Clove);
    assert_eq!(disabling(&from_empty), None);

    let one_line = r#"{"iconPath":"a.png","scripts":[{"name":"x,}]","command":"echo \"}\""}]}"#;
    let text = enabling(Some(one_line)).unwrap();
    assert_eq!(layout(Some(&text)), Layout::Clove);
    assert_eq!(disabling(&text).unwrap(), one_line);
}

#[test]
fn disabling_a_first_member_takes_the_comma_after_it() {
    let text = "{\n  \"worktreeLayout\": { \"create\": \"clove new x\", \"remove\": \"clove rm y\" },\n  \"iconPath\": \"a.png\"\n}";
    assert_eq!(disabling(text).unwrap(), "{\n  \"iconPath\": \"a.png\"\n}");
}

#[test]
fn other_layouts_and_broken_files_are_refused() {
    let custom = r#"{"worktreeLayout": {"create": "./layout.sh"}}"#;
    assert_eq!(enabling(Some(custom)), Err(CloveError::OtherLayout));
    assert_eq!(disabling(custom).unwrap(), custom, "it is left alone");
    assert_eq!(enabling(Some("{\"a\": ")), Err(CloveError::Invalid));
}

#[test]
fn switching_writes_and_removes_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let file = root.join(PROJECT_FILE);

    set_enabled(true, root).unwrap();
    assert_eq!(layout_of_repo(root), Layout::Clove);
    set_enabled(false, root).unwrap();
    assert!(!file.exists(), "the file Clawban made goes again");
    set_enabled(false, root).unwrap();

    fs::write(&file, T3CODE_FILE).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    set_enabled(true, root).unwrap();
    let mode = fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
    set_enabled(false, root).unwrap();
    assert_eq!(read(root).unwrap().as_deref(), Some(T3CODE_FILE));

    let unreadable = [0x7B, 0xFF, 0xFE, 0x7D];
    fs::write(&file, unreadable).unwrap();
    assert_eq!(layout_of_repo(root), Layout::Invalid);
    assert!(set_enabled(true, root).is_err());
    assert_eq!(
        fs::read(&file).unwrap(),
        unreadable,
        "it is never written over"
    );
}

#[test]
fn clove_repos_in_every_shape() {
    let count = |json: &str| parse_repos(json.as_bytes(), Path::new("/home/sam")).len();
    assert_eq!(count(r#"["/tmp/a", "/tmp/b"]"#), 2);
    assert_eq!(count(r#"[{"path":"/tmp/x"},{"repo_path":"/tmp/y"}]"#), 2);
    assert_eq!(count(r#"{"repos":[{"root":"/tmp/z"}]}"#), 1);
    assert_eq!(count("[]"), 0);
    assert_eq!(count("nope"), 0);
    let tilde = parse_repos(br#"["~/dev/x"]"#, Path::new("/home/sam"));
    assert!(tilde.contains(Path::new("/home/sam/dev/x")));
}

#[test]
fn a_failed_layout_says_what_to_do() {
    use crate::t3::db::failures::suggested_fix;
    use clawban_domain::card::needs_you::failure_summary;

    let cases = [
        (
            "Workspace preparation failed: This project lays out its worktrees with its own command (worktreeLayout in \
             t3.json), which nobody has approved as it is written now. Review and approve it…",
            "Workspace setup failed: worktree command not approved",
            "Worktree layout",
        ),
        (
            "Workspace preparation failed: The project's worktree layout command failed: exit 127",
            "Workspace setup failed: worktree command failed",
            "clove init",
        ),
    ];
    for (failure, summary, fix) in cases {
        assert_eq!(failure_summary(Some(failure)).as_deref(), Some(summary));
        assert!(
            suggested_fix(Some(failure), None).contains(fix),
            "{failure}"
        );
    }
}
