//! Workflow invariants, promotion dry-runs, and release/iOS plan tests.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use common::scripts::ScriptsTest;
use common::{repo_root, run_cmd};
use serde_json::{Value, json};

// --- Workflows -----------------------------------------------------------------------------------

#[test]
fn test_only_the_release_workflow_can_publish_the_mac_app_and_only_from_main() {
    let folder = repo_root().join(".github/workflows");
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    for entry in fs::read_dir(&folder).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|s| s.to_str()) == Some("yml") {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            texts.insert(name, fs::read_to_string(&p).unwrap());
        }
    }
    let expected_names: BTreeSet<String> = ["ci.yml", "ios.yml", "rune-release.yml"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        texts.keys().cloned().collect::<BTreeSet<_>>(),
        expected_names
    );

    for (name, text) in &texts {
        let commands: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        for script_name in ["publish-update.sh", "promote-release.sh"] {
            let mut pos = 0;
            while let Some(rel) = commands[pos..].find(script_name) {
                let abs = pos + rel;
                let prefix = &commands[..abs];
                assert!(
                    prefix.ends_with("rune/"),
                    "{name}: the Swift app's scripts ({script_name})"
                );
                pos = abs + script_name.len();
            }
        }

        let mut publishes = 0usize;
        for target in [
            "scripts/rune/publish-update.sh",
            "scripts/rune/promote-release.sh",
            "blood/pack/publish.sh",
            "blood/pack/promote.sh",
        ] {
            let mut pos = 0;
            while let Some(rel) = commands[pos..].find(target) {
                let end = pos + rel + target.len();
                if !commands[end..].starts_with(" --dry-run") {
                    publishes += 1;
                }
                pos = end;
            }
        }
        assert_eq!(
            publishes,
            if name == "rune-release.yml" { 4 } else { 0 },
            "{name}"
        );
        if commands.contains("pull_request:") {
            assert!(
                commands.contains("head.repo.full_name == github.repository"),
                "{name}"
            );
        }
    }

    assert!(
        !texts["ci.yml"].contains("contents: write"),
        "ci.yml must not have contents: write"
    );
    let release = &texts["rune-release.yml"];
    assert!(!release.contains("pull_request:"));
    let rel_start = release.find("\n  release:").unwrap();
    let dry_start = release.find("\n  dry-run:").unwrap();
    let job = &release[rel_start..dry_start];
    assert!(job.contains(
        "github.event_name == 'push' && github.ref == 'refs/heads/main'\n      && (needs"
    ));
    assert_eq!(release.matches("contents: write").count(), 1);
    assert!(job.contains("contents: write"));
    assert!(release.contains("on:\n  push:\n    branches: [main]\n  workflow_dispatch:\n\n"));
    assert!(!release.contains("vars."), "no switch outside the repo");
}

#[test]
fn test_a_dry_run_has_no_token_to_write_with_and_uploads_nothing() {
    let release =
        fs::read_to_string(repo_root().join(".github/workflows/rune-release.yml")).unwrap();
    let dry_start = release.find("\n  dry-run:").unwrap();
    let job = &release[dry_start..];
    assert!(job.contains("if: github.event_name == 'workflow_dispatch'\n"));

    let mut perm_blocks = Vec::new();
    let lines: Vec<&str> = job.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim() == "permissions:" {
            let mut block = String::new();
            i += 1;
            while i < lines.len() && lines[i].starts_with("      ") {
                block.push_str(lines[i]);
                block.push('\n');
                i += 1;
            }
            perm_blocks.push(block);
        } else {
            i += 1;
        }
    }
    assert_eq!(perm_blocks, vec!["      contents: read\n".to_owned()]);
    assert!(job.contains("scripts/rune/publish-update.sh --dry-run --out"));
    assert!(job.contains("blood/pack/publish.sh --dry-run --out"));
    for word in [
        "GH_TOKEN",
        "github.token",
        "secrets.",
        "upload-artifact",
        "promote-release",
        "pack/promote.sh",
    ] {
        assert!(!job.contains(word), "dry-run must not mention {word}");
    }
}

#[test]
fn test_the_workflows_parse() {
    for entry in fs::read_dir(repo_root().join(".github/workflows")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) == Some("yml") {
            run_cmd(
                "/usr/bin/ruby",
                &[
                    "-ryaml",
                    "-e",
                    "YAML.load_file(ARGV[0]).fetch('jobs')",
                    path.to_str().unwrap(),
                ],
                None,
                true,
            );
        }
    }
}

// --- Promoting -----------------------------------------------------------------------------------

fn setup_published(t: &ScriptsTest, assets: &[&str]) -> String {
    let released = t.base.commit("Released", &["rust/a.rs"]);
    t.base.commit("Fix <this> & that", &["rust/a.rs"]);
    let beta = t.base.commit("Add more", &["rust/a.rs"]);
    let asset_objs: Vec<Value> = assets.iter().map(|n| json!({"name": n})).collect();
    t.releases(&json!([
        {
            "tag_name": "v0.1.9",
            "draft": false,
            "prerelease": true,
            "assets": asset_objs,
            "body": format!("- Add more\n\nBuilt from `{beta}` (build `202612200300`)."),
        },
        {
            "tag_name": "v0.1.7",
            "draft": false,
            "prerelease": false,
            "assets": [],
            "body": format!("Built from `{released}`."),
        }
    ]));
    beta
}

#[test]
fn test_a_dry_run_rewrites_only_the_notes_and_uploads_nothing() {
    let t = ScriptsTest::new();
    let beta = setup_published(
        &t,
        &[
            "Clawban-0.1.9.zip",
            "appcast.xml",
            "beta.json",
            "stable.json",
        ],
    );
    let notes_html = t.base.dir.join("notes.html");
    fs::write(&notes_html, "<ul><li>Add more</li></ul>").unwrap();
    let appcast = run_cmd(
        repo_root().join("scripts/rune/appcast.sh"),
        &[
            "0.1.9",
            "202612200300",
            "https://example.com/a.zip",
            r#"sparkle:edSignature="abc" length="1""#,
            notes_html.to_str().unwrap(),
        ],
        Some(&t.base.env),
        true,
    )
    .stdout;
    fs::write(t.gh_dir.join("appcast.xml"), appcast).unwrap();

    let mut manifest = json!({
        "schema": 1,
        "app": "clawban",
        "artifact": "mac",
        "channel": "stable",
        "sequence": 202612200300i64,
        "release": {
            "version": "0.1.9",
            "notes": "- Add more",
            "targets": {
                "darwin-aarch64": {
                    "url": "https://example.com/a.zip",
                    "size": 1,
                    "sha256": "0".repeat(64),
                    "signature": "s"
                }
            }
        }
    });
    fs::write(
        t.gh_dir.join("stable.json"),
        serde_json::to_string(&manifest).unwrap(),
    )
    .unwrap();

    let out_dir = t.base.dir.join("out");
    let done = t.script(
        "rune/promote-release.sh",
        &["--dry-run", "--out", out_dir.to_str().unwrap()],
        &[],
    );
    assert_eq!(done.code, 0, "{}", done.stderr);
    assert!(done.stdout.contains("gh release edit v0.1.9"));
    assert!(done.stdout.ends_with("dry run: nothing uploaded\n"));
    assert!(!t.calls().iter().any(|c| {
        c.starts_with("release upload")
            || c.starts_with("release edit")
            || c.starts_with("release create")
    }));

    let mut promoted: Value =
        serde_json::from_str(&fs::read_to_string(out_dir.join("stable.json")).unwrap()).unwrap();
    let notes = promoted["release"]
        .as_object_mut()
        .unwrap()
        .remove("notes")
        .unwrap();
    assert_eq!(notes, json!("- Add more\n- Fix <this> & that"));
    manifest["release"].as_object_mut().unwrap().remove("notes");
    assert_eq!(promoted, manifest, "all that is signed stays as it was");

    let xml = fs::read_to_string(out_dir.join("appcast.xml")).unwrap();
    assert!(xml.contains("<li>Fix &lt;this&gt; &amp; that</li>"));
    assert!(xml.contains(r#"sparkle:edSignature="abc""#));
    assert!(xml.contains("<sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>"));

    let body = fs::read_to_string(out_dir.join("release-body.md")).unwrap();
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(
        &lines[lines.len() - 2..],
        &[
            format!("Built from `{beta}`.").as_str(),
            format!("Promoted at `{beta}`.").as_str()
        ]
    );
}

#[test]
fn test_a_swift_build_is_not_promoted() {
    let t = ScriptsTest::new();
    setup_published(&t, &["Clawban-0.1.9.zip", "appcast.xml"]);
    let done = t.script("rune/promote-release.sh", &["--dry-run"], &[]);
    assert_eq!(done.code, 1);
    assert!(done.stderr.contains("it is a Swift build"));
}

#[test]
fn test_a_blood_build_is_not_promoted() {
    let t = ScriptsTest::new();
    let beta = setup_published(&t, &["Clawban-0.1.9.zip", "appcast.xml", "stable.json"]);
    let releases = t.gh_dir.join("releases.json");
    let mut all: Value = serde_json::from_str(&fs::read_to_string(&releases).unwrap()).unwrap();
    // As GitHub gives a body back, too.
    for (says, is_blood) in [
        ("App: blood\n", true),
        ("App: blood\r\n", true),
        ("Not App: blood\n", false),
    ] {
        all[0]["body"] = json!(format!("- Add more\n\n{says}Built from `{beta}`."));
        t.releases(&all);
        let done = t.script("rune/promote-release.sh", &["--dry-run"], &[]);
        assert_eq!(done.code, 1, "{says:?}");
        let told = done.stderr.contains("is one of the app in blood/");
        assert_eq!(told, is_blood, "{says:?}: {}", done.stderr);
        let calls = t.calls();
        let went_on = calls.iter().any(|c| c.starts_with("release download"));
        assert_eq!(went_on, !is_blood, "{says:?}");
    }
    assert!(!t.calls().iter().any(|c| {
        c.starts_with("release upload")
            || c.starts_with("release edit")
            || c.starts_with("release create")
    }));
}

#[test]
fn test_a_real_run_only_promotes_from_main() {
    let t = ScriptsTest::new();
    setup_published(
        &t,
        &[
            "Clawban-0.1.9.zip",
            "appcast.xml",
            "beta.json",
            "stable.json",
        ],
    );
    let origin = t.base.dir.join("origin.git");
    t.base
        .git(&["init", "-q", "--bare", origin.to_str().unwrap()]);
    t.base
        .git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    t.base.git(&["push", "-q", "origin", "main"]);
    t.base.commit("Not on main", &["rust/a.rs"]);
    let done = t.script("rune/promote-release.sh", &[], &[]);
    assert_eq!(done.code, 1);
    assert!(done.stderr.contains("HEAD isn't on origin/main"));
    assert_eq!(t.calls(), vec!["auth status"]);
}

// --- Plans ---------------------------------------------------------------------------------------

fn release_plan(t: &ScriptsTest, files: &[&str], message: &str) -> String {
    let built = t.base.git(&["rev-parse", "--short", "HEAD"]);
    t.releases(&json!([{
        "tag_name": "v0.1.1",
        "draft": false,
        "prerelease": true,
        "body": format!("Built from `{built}` (build `1`).")
    }]));
    t.base.commit(message, files);
    let done = t.script("ci-release-plan.sh", &["-v"], &[]);
    assert_eq!(done.code, 0, "{}", done.stderr);
    done.stdout.trim().to_owned()
}

fn ios_plan(t: &ScriptsTest, files: &[&str]) -> String {
    t.base.git(&["tag", "-f", "ios-build-1"]);
    t.base.commit("Change", files);
    let done = t.script("ci-ios-plan.sh", &["-v"], &[]);
    assert_eq!(done.code, 0, "{}", done.stderr);
    done.stdout.trim().to_owned()
}

#[test]
fn test_only_what_the_app_is_built_from_counts() {
    let t = ScriptsTest::new();
    for file in [
        "rust/apps/mac/src/main.rs",
        "rust/crates/clawban-engine/src/lib.rs",
        "rust/Cargo.lock",
        "rust/bins/clawban-rex-hook/src/main.rs",
        "rust/scripts/bundle-mac.sh",
        "rust/apps/mac/rune.toml",
        "rust/crates/clawban-engine/src/crew/texts/captain.md",
    ] {
        assert_eq!(release_plan(&t, &[file], "# Change"), "release", "{file}");
    }

    let non_app = [
        "rust/docs/releasing-rune.md",
        "rust/goldens/a/b.png",
        "rust/crates/clawban-kit/tests/a.rs",
        "rust/crates/clawban-integrations/fixtures/linear/a.json",
        "rust/crates/clawban-engine/examples/a.rs",
        "rust/crates/clawban-store/src/testing.rs",
        "rust/apps/mac/src/shell/goldens.rs",
        "rust/apps/mac/src/screens/README.md",
        "rust/scripts/signing-identity.sh",
        "rust/scripts/xtask.sh",
        "rust/scripts/ed25519.sh",
        ".github/workflows/rune-release.yml",
        ".github/workflows/ci.yml",
        "scripts/rune/promote-release.sh",
        "scripts/ci-release-plan.sh",
        "scripts/ci-promote-plan.sh",
        "scripts/testflight.sh",
        "Sources/ClawbanIOS/Assets.xcassets/Contents.json",
        "rust/crates/clawban-engine/src/board/tests.rs",
        "rust/crates/clawban-engine/src/board_tests.rs",
        "rust/apps/workbench/src/main.rs",
        "rust/apps/ios/src/lib.rs",
        "rust/xtask/src/main.rs",
        "rust/xtask/tests/release_scripts.rs",
        "rust/scripts/check.sh",
        "rust/scripts/sparkle-host/main.swift",
        "rust/AGENTS.md",
        "rust/scripts/lab-data.sh",
        "rust/scripts/render-tour-video.sh",
        "Sources/Clawban/App.swift",
        "project.yml",
        "docs/releasing.md",
        "scripts/rune/publish-update.sh",
    ];
    assert_eq!(release_plan(&t, &non_app, "# Change"), "none");
    assert_eq!(
        release_plan(
            &t,
            &["rust/docs/a.md", "rust/crates/a/src/lib.rs"],
            "# Change"
        ),
        "release"
    );
    assert_eq!(
        release_plan(&t, &["rust/crates/a/src/lib.rs"], "Later\n\n[skip release]"),
        "none"
    );
    assert_eq!(
        release_plan(&t, &["rust/crates/a/src/lib.rs"], "Later\n\nRelease: none"),
        "none"
    );
}

#[test]
fn test_a_label_promotes_and_nothing_else_does() {
    let t = ScriptsTest::new();
    let built = t.base.git(&["rev-parse", "--short", "HEAD"]);
    t.releases(&json!([{
        "tag_name": "v0.1.1",
        "draft": false,
        "prerelease": false,
        "body": format!("Built from `{built}`.")
    }]));
    t.base.commit("Labelled", &["rust/a.rs"]);
    assert_eq!(t.script("ci-promote-plan.sh", &[], &[]).stdout, "none\n");
    let head = t.base.git(&["rev-parse", "HEAD"]);
    t.pull_requests(&json!([{"number": 1, "title": "T", "mergeCommit": {"oid": head}}]));
    assert_eq!(t.script("ci-promote-plan.sh", &[], &[]).stdout, "promote\n");
}

#[test]
fn test_a_label_waits_for_the_next_push_however_many_betas_came_since_the_release() {
    let t = ScriptsTest::new();
    let released = t.base.git(&["rev-parse", "--short", "HEAD"]);
    let mut rels: Vec<Value> = (101..=200)
        .rev()
        .map(|n| {
            json!({
                "tag_name": format!("v0.1.{n}"),
                "draft": false,
                "prerelease": true,
                "body": ""
            })
        })
        .collect();
    rels.push(json!({
        "tag_name": "v0.1.1",
        "draft": false,
        "prerelease": false,
        "body": format!("Built from `{released}`.")
    }));
    t.releases(&Value::Array(rels));
    t.base.commit("Labelled", &["rust/a.rs"]);
    let head = t.base.git(&["rev-parse", "HEAD"]);
    t.pull_requests(&json!([{"number": 1, "title": "T", "mergeCommit": {"oid": head}}]));
    t.base
        .commit("Its release failed, and this came after", &["rust/a.rs"]);
    assert_eq!(t.script("ci-promote-plan.sh", &[], &[]).stdout, "promote\n");
    assert!(
        t.calls()
            .join("\n")
            .contains("api repos/sidpremkumar/clawban/releases/latest")
    );
}

#[test]
fn test_only_what_the_iphone_app_is_built_from_uploads_to_testflight() {
    let t = ScriptsTest::new();
    for file in [
        "rust/apps/ios/src/lib.rs",
        "rust/crates/clawban-kit/src/lib.rs",
        "rust/crates/clawban-domain/src/lib.rs",
        "rust/Cargo.toml",
        "rust/Cargo.lock",
        "rust/rust-toolchain.toml",
        "rust/scripts/build-ios-xcframework.sh",
        "Sources/ClawbanIOS/Assets.xcassets/Contents.json",
        "project.yml",
    ] {
        assert_eq!(ios_plan(&t, &[file]), "testflight", "{file}");
    }
    let non_ios = [
        "rust/crates/clawban-engine/src/lib.rs",
        "rust/crates/clawban-store/src/lib.rs",
        "rust/apps/mac/src/main.rs",
        "rust/goldens/ios/home.png",
        "Sources/Clawban/App.swift",
        "docs/ios.md",
    ];
    assert_eq!(ios_plan(&t, &non_ios), "none");
}

#[test]
fn test_the_iphone_paths_name_every_crate_the_app_depends_on() {
    let t = ScriptsTest::new();
    let root = repo_root();
    let manifest = root.join("rust/Cargo.toml");
    let tree = run_cmd(
        "cargo",
        &[
            "tree",
            "--locked",
            "--manifest-path",
            manifest.to_str().unwrap(),
            "-p",
            "clawban-ios",
            "--target",
            "aarch64-apple-ios",
            "-e",
            "normal,build",
            "--prefix",
            "none",
        ],
        None,
        true,
    )
    .stdout;
    let marker = format!("({}/rust/crates/", root.display());
    let mut needed = BTreeSet::new();
    for line in tree.lines() {
        if let Some(pos) = line.find(&marker) {
            let rest = &line[pos + marker.len()..];
            if let Some(end) = rest.find([')', '/']) {
                needed.insert(rest[..end].to_owned());
            }
        }
    }
    assert!(needed.contains("clawban-kit"), "needed={needed:?}");

    let mut crates = BTreeSet::new();
    for entry in fs::read_dir(root.join("rust/crates")).unwrap() {
        let p = entry.unwrap().path();
        if p.join("Cargo.toml").exists() {
            crates.insert(p.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    let planned: BTreeSet<String> = crates
        .into_iter()
        .filter(|crate_name| {
            ios_plan(&t, &[&format!("rust/crates/{crate_name}/src/lib.rs")]) == "testflight"
        })
        .collect();
    assert_eq!(planned, needed, "IOS_APP in scripts/ci-ios-plan.sh");

    let ios_yml = fs::read_to_string(root.join(".github/workflows/ios.yml")).unwrap();
    let yml_crates: BTreeSet<String> = ios_yml
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            let rest = trimmed.strip_prefix("- 'rust/crates/")?;
            let crate_name = rest.strip_suffix("/**'")?;
            Some(crate_name.to_owned())
        })
        .collect();
    assert_eq!(yml_crates, needed);
}
