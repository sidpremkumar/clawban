//! The update lab's data folder: which one its app opens, and what counts as the boards having survived.

mod common;

use std::fs;
use std::path::Path;

use common::{CmdOutput, RepoTest, repo_root, run_cmd};
use serde_json::Value;

fn lab(t: &RepoTest, args: &[&str], check: bool) -> CmdOutput {
    let script = repo_root().join("rust/scripts/lab-data.sh");
    let mut full = vec![
        "-c".to_owned(),
        r#". "$0"; sleep() { :; }; "$@""#.to_owned(),
        script.to_string_lossy().into_owned(),
    ];
    full.extend(args.iter().map(|s| (*s).to_owned()));
    run_cmd("/bin/bash", &full, Some(&t.env), check)
}

fn refused(t: &RepoTest, data: &Path, why: &str, extra: &[&str]) {
    let data_str = data.to_string_lossy().into_owned();
    let mut args: Vec<&str> = vec!["lab_data_check", &data_str];
    args.extend_from_slice(extra);
    let done = lab(t, &args, false);
    assert_eq!(done.code, 1, "expected failure: {}", done.stdout);
    assert!(
        done.stderr.contains(why),
        "expected '{why}' in stderr: {}",
        done.stderr
    );
}

fn change_workspace(data: &Path, edit: impl FnOnce(&mut Value)) {
    let path = data.join("workspace.json");
    let mut boards: Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("read workspace")).expect("json");
    edit(&mut boards);
    fs::write(&path, serde_json::to_string(&boards).expect("serialize")).expect("write workspace");
}

#[test]
fn test_boards_that_say_the_same_have_survived_however_they_are_written() {
    let t = RepoTest::new();
    let data = t.dir.join("data");
    let d = data.to_str().unwrap();
    lab(&t, &["lab_data_seed", d], true);

    fs::write(data.join("mcp.json"), r#"{"pid": 42}"#).unwrap();
    change_workspace(&data, |_| {});
    lab(&t, &["lab_data_check", d, "42"], true);
    lab(&t, &["lab_data_check", d, "7", "42"], true);
    lab(&t, &["lab_data_check", d], true);
}

#[test]
fn test_a_changed_missing_or_unreadable_board_has_not() {
    let t = RepoTest::new();
    let data = t.dir.join("data");
    let d = data.to_str().unwrap();
    lab(&t, &["lab_data_seed", d], true);

    change_workspace(&data, |boards| {
        boards["cards"][0]["notes"] = Value::String(String::new());
    });
    refused(&t, &data, "changed", &[]);

    lab(&t, &["lab_data_seed", d], true);
    fs::write(
        data.join("workspace.unreadable-20260101T000000Z.json"),
        "{}",
    )
    .unwrap();
    refused(&t, &data, "put the boards aside", &[]);

    lab(&t, &["lab_data_seed", d], true);
    lab(&t, &["lab_data_check", d], true);
    fs::remove_file(data.join("workspace.json")).unwrap();
    refused(&t, &data, "changed", &[]);
}

#[test]
fn test_an_app_that_opened_another_folder_is_noticed() {
    let t = RepoTest::new();
    let data = t.dir.join("data");
    let d = data.to_str().unwrap();
    lab(&t, &["lab_data_seed", d], true);

    refused(&t, &data, "doesn't have the boards", &["42"]);
    fs::write(data.join("mcp.json"), r#"{"pid": 41}"#).unwrap();
    refused(&t, &data, "doesn't have the boards", &["42"]);
}

#[test]
fn test_the_app_is_told_its_folder_by_its_own_bundle() {
    let t = RepoTest::new();
    let data = t.dir.join("data");
    let d = data.to_str().unwrap();
    lab(&t, &["lab_data_seed", d], true);

    let app = t.dir.join("Clawban.app");
    let info = app.join("Contents/Info.plist");
    fs::create_dir_all(info.parent().unwrap()).unwrap();
    let mut dict = plist::Dictionary::new();
    dict.insert(
        "CFBundleName".to_owned(),
        plist::Value::String("Clawban".to_owned()),
    );
    plist::Value::Dictionary(dict).to_file_xml(&info).unwrap();

    lab(&t, &["lab_data_use", d, app.to_str().unwrap()], true);
    let updated = plist::Value::from_file(&info).unwrap();
    let ls_env = updated
        .as_dictionary()
        .and_then(|dict| dict.get("LSEnvironment"))
        .and_then(plist::Value::as_dictionary)
        .expect("LSEnvironment dict");
    assert_eq!(
        ls_env.get("CLAWBAN_HOME").and_then(plist::Value::as_string),
        Some(d)
    );
}

#[test]
fn test_every_build_of_the_lab_gets_the_folder_before_it_is_signed_and_no_other_build_does() {
    let scripts = repo_root().join("rust/scripts");
    let lab_text = fs::read_to_string(scripts.join("update-lab.sh")).unwrap();
    assert!(lab_text.contains("\nLAB=$PWD/target/update-lab\n"));
    assert!(lab_text.contains("\nDATA=$LAB/data\n"));

    let start = lab_text.find("make_build() {").unwrap();
    let end = lab_text.find("seal() {").unwrap();
    let make_build = &lab_text[start..end];
    let use_pos = make_build
        .find(r#"lab_data_use "$DATA" "$app""#)
        .expect("lab_data_use in make_build");
    let seal_pos = make_build[use_pos..]
        .find(r#"seal "$3" "$app""#)
        .expect("seal after lab_data_use");
    assert!(seal_pos > 0);

    let mut checked = vec![scripts.join("bundle-mac.sh")];
    for entry in fs::read_dir(repo_root().join("scripts/rune")).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|s| s.to_str()) == Some("sh") {
            checked.push(p);
        }
    }
    for script in checked {
        let text = fs::read_to_string(&script).unwrap();
        assert!(
            !text.contains("lab-data") && !text.contains("LSEnvironment"),
            "{}",
            script.display()
        );
    }
}
