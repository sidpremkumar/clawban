//! Publishing, bundling, installing and signing-identity tests for the Rune release scripts.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::scripts::{FAKE_GH, FAKE_RUNE, ScriptsTest, read_project_field, replace_yaml_value};
use common::{CmdOutput, repo_root, run_cmd, write_executable};

fn refuses(t: &ScriptsTest, why: &str, extra_env: &[(&str, &str)]) -> CmdOutput {
    let done = t.script("rune/publish-update.sh", &[], extra_env);
    assert_eq!(done.code, 1, "{}{}", done.stdout, done.stderr);
    assert!(
        done.stderr.contains(why),
        "expected '{why}' in stderr:\n{}",
        done.stderr
    );
    assert!(
        !done.stdout.contains("Building"),
        "stdout:\n{}",
        done.stdout
    );
    assert!(
        !t.base.repo.join("rust/target").exists(),
        "nothing was built"
    );
    assert!(
        !t.calls().iter().any(|c| c.starts_with("release")),
        "unexpected release calls: {:?}",
        t.calls()
    );
    done
}

fn is_hex_64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn has_release_key_sha256(output: &str) -> bool {
    output.lines().any(|line| {
        line.strip_prefix("signed with: release key SHA256:")
            .is_some_and(is_hex_64)
    })
}

// --- Publishing ----------------------------------------------------------------------------------

#[test]
fn test_the_manifests_are_signed_with_the_sparkle_key() {
    let root = repo_root();
    let project_text = fs::read_to_string(root.join("project.yml")).unwrap();
    let project_key = read_project_field(&project_text, "SUPublicEDKey:");
    let pub_lines: Vec<String> = fs::read_to_string(root.join("scripts/rune/manifest-key.pub"))
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(str::to_owned)
        .collect();
    assert_eq!(pub_lines, vec![project_key]);

    let default = "{CLAWBAN_MANIFEST_KEY_FILE:-$HOME/.clawban-release/sparkle-ed25519.key}";
    for file in [
        "scripts/rune/publish-update.sh",
        "rust/docs/releasing-rune.md",
    ] {
        assert!(
            fs::read_to_string(root.join(file))
                .unwrap()
                .contains(default),
            "{file}"
        );
    }
}

#[test]
fn test_the_default_key_is_the_sparkle_key_and_the_override_wins() {
    let t = ScriptsTest::new();
    let default_key = t.default_key(32);
    t.trust(&t.public_key(&default_key));
    let done = refuses(&t, "isn't the key in project.yml's SUPublicEDKey", &[]);
    assert!(has_release_key_sha256(&done.stdout), "{}", done.stdout);

    let other = t.key("manifest.key", 32);
    let other_str = other.to_string_lossy().into_owned();
    let done = refuses(
        &t,
        &format!("{other_str} isn't the key in"),
        &[("CLAWBAN_MANIFEST_KEY_FILE", &other_str)],
    );
    assert!(
        done.stdout.contains("signed with: lab key"),
        "{}",
        done.stdout
    );
}

#[test]
fn test_a_lab_key_in_the_default_place_is_refused() {
    let t = ScriptsTest::new();
    let key = t.default_key(32);
    refuses(&t, "refusing to publish with a lab key", &[]);
    t.sparkle_trusts(&t.public_key(&key));
    refuses(&t, "refusing to publish with a lab key", &[]);
}

#[test]
fn test_a_key_that_cannot_sign_manifests_stops_a_real_run_and_a_dry_run_before_the_build() {
    let t = ScriptsTest::new();
    let key = t.default_key(96);
    t.trust(&t.public_key(&key));
    let key_contents = fs::read_to_string(&key).unwrap().trim().to_owned();

    for args in [&[][..], &["--dry-run"][..]] {
        let done = t.script("rune/publish-update.sh", args, &[]);
        assert_eq!(done.code, 1);
        assert_eq!(done.stderr.matches("error:").count(), 1, "{}", done.stderr);
        assert!(
            done.stderr.contains(&format!(
                "{} is in Sparkle's older 96-byte form",
                key.display()
            )),
            "{}",
            done.stderr
        );
        let combined = format!("{}{}", done.stdout, done.stderr);
        assert!(!combined.contains(&key_contents));
        assert!(!done.stdout.contains("Building"));
        assert!(!t.base.repo.join("rust/target").exists());
    }

    fs::write(&key, "not a key\n").unwrap();
    refuses(&t, "isn't base64", &[]);
    t.default_key(31);
    refuses(&t, "isn't an Ed25519 key", &[]);
}

#[test]
fn test_with_the_right_key_every_other_guard_still_holds() {
    let t = ScriptsTest::new();
    let key = t.default_key(32);
    let public = t.public_key(&key);
    t.trust(&public);
    refuses(&t, "isn't the key in project.yml's SUPublicEDKey", &[]);
    t.sparkle_trusts(&public);

    let rune_toml = t.base.repo.join("rust/apps/mac/rune.toml");
    let shipped = fs::read_to_string(&rune_toml).unwrap();
    fs::write(
        &rune_toml,
        shipped.replace(
            r#"id = "com.sidpremkumar.clawban""#,
            r#"id = "com.example.other""#,
        ),
    )
    .unwrap();
    refuses(&t, "has the bundle id com.example.other", &[]);
    fs::write(&rune_toml, &shipped).unwrap();

    let project_text = fs::read_to_string(repo_root().join("project.yml")).unwrap();
    let identity = read_project_field(&project_text, "CODE_SIGN_IDENTITY:");
    let team = read_project_field(&project_text, "DEVELOPMENT_TEAM:");
    let sha_a = "A".repeat(40);
    let sha_b = "B".repeat(40);

    t.certificates(&[]);
    refuses(
        &t,
        &format!("no signing identity \"{identity}\" of team {team}"),
        &[],
    );
    t.certificates(&[(&sha_a, &identity, "OTHERTEAM1", 100)]);
    refuses(
        &t,
        &format!("no signing identity \"{identity}\" of team {team}"),
        &[],
    );
    t.certificates(&[
        (&sha_a, &identity, &team, 100),
        (&sha_b, &identity, &team, 200),
    ]);
    t.tool("gh", "#!/bin/sh\nexit 1\n");
    let done = refuses(&t, "gh isn't logged in", &[]);
    assert!(
        done.stderr.contains("SHA-1 BBBBBBBBBBBB…"),
        "{}",
        done.stderr
    );

    t.tool("gh", FAKE_GH);
    refuses(&t, "there are uncommitted changes", &[]);

    let origin = t.base.dir.join("origin.git");
    t.base
        .git(&["init", "-q", "--bare", origin.to_str().unwrap()]);
    t.base
        .git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    t.base.git(&["push", "-q", "origin", "main"]);
    t.save("The release key");
    refuses(&t, "HEAD isn't on origin/main", &[]);

    let version = t.base.git(&["rev-list", "--count", "HEAD"]);
    let tag_ref = format!("main:refs/tags/v0.1.{version}");
    t.base.git(&["push", "-q", "origin", "main", &tag_ref]);
    refuses(&t, &format!("tag v0.1.{version} already exists"), &[]);
}

#[test]
fn test_a_real_run_with_a_lab_key_refuses_to_start() {
    let t = ScriptsTest::new();
    let key = t.key("manifest.key", 32);
    let key_str = key.to_string_lossy().into_owned();
    let done = t.script(
        "rune/publish-update.sh",
        &[],
        &[("CLAWBAN_MANIFEST_KEY_FILE", &key_str)],
    );
    assert_eq!(done.code, 1, "{}", done.stderr);
    assert!(done.stdout.contains("signed with: lab key"));
    assert!(done.stderr.contains("refusing to publish with a lab key"));
    assert!(t.calls().is_empty());
    assert!(!t.base.repo.join("rust/target").exists());
}

#[test]
fn test_a_real_run_without_any_key_refuses_to_start() {
    let t = ScriptsTest::new();
    let done = t.script("rune/publish-update.sh", &[], &[]);
    assert_eq!(done.code, 1);
    assert!(done.stderr.contains("no manifest key"));
    assert!(t.calls().is_empty());
}

#[test]
fn test_the_release_key_is_named_by_its_fingerprint_and_the_other_guards_still_hold() {
    let t = ScriptsTest::new();
    let key = t.key("manifest.key", 32);
    t.trust(&t.public_key(&key));
    let key_str = key.to_string_lossy().into_owned();
    let key_contents = fs::read_to_string(&key).unwrap().trim().to_owned();
    let done = t.script(
        "rune/publish-update.sh",
        &[],
        &[("CLAWBAN_MANIFEST_KEY_FILE", &key_str)],
    );
    assert_eq!(done.code, 1);
    assert!(has_release_key_sha256(&done.stdout), "{}", done.stdout);
    assert!(!format!("{}{}", done.stdout, done.stderr).contains(&key_contents));
    assert!(done.stderr.contains("no Sparkle key"));
    assert!(t.calls().is_empty());
}

#[test]
fn test_a_dry_run_says_which_key_and_certificate_sign_before_it_builds() {
    let t = ScriptsTest::new();
    let identity = "Apple Development: Someone (ABC)";
    let team = "TEAMAAAAAA";
    let project = t.base.repo.join("project.yml");
    let text = fs::read_to_string(&project).unwrap();
    let text = replace_yaml_value(&text, "CODE_SIGN_IDENTITY:", &format!("\"{identity}\""));
    let text = replace_yaml_value(&text, "DEVELOPMENT_TEAM:", team);
    fs::write(&project, text).unwrap();

    let sha_a = "A".repeat(40);
    let sha_b = "B".repeat(40);
    t.certificates(&[(&sha_a, identity, team, 200), (&sha_b, identity, team, 100)]);
    let key = t.default_key(32);
    let public = t.public_key(&key);
    t.trust(&public);
    t.sparkle_trusts(&public);

    let other_key = t.key("other.key", 32);
    let other_str = other_key.to_string_lossy().into_owned();
    let other = t.script(
        "rune/publish-update.sh",
        &["--dry-run"],
        &[("CLAWBAN_SPARKLE_KEY_FILE", &other_str)],
    );
    assert!(
        other
            .stderr
            .contains("isn't the key in project.yml's SUPublicEDKey")
    );
    assert!(!other.stdout.contains("Building"));

    fs::copy(
        t.base.repo.join("rust/scripts/bundle-mac.sh"),
        t.base.repo.join("rust/scripts/real.sh"),
    )
    .unwrap();
    write_executable(
        &t.base.repo.join("rust/scripts/bundle-mac.sh"),
        "#!/bin/sh\n[ $# = 0 ] || exec \"$(dirname \"$0\")/real.sh\" \"$@\"\necho \"asked for $APPLE_SIGN_IDENTITY\"\nexit 1\n",
    );

    let key_contents = fs::read_to_string(&key).unwrap().trim().to_owned();
    let out_dir = t.base.dir.join("out");
    let out_str = out_dir.to_string_lossy().into_owned();
    for args in [
        vec!["--dry-run"],
        vec!["--dry-run", "--out", out_str.as_str()],
    ] {
        let done = t.script("rune/publish-update.sh", &args, &[]);
        assert_eq!(done.code, 1);
        let build_idx = done
            .stdout
            .find("==> Building")
            .expect("expected ==> Building in stdout");
        let before = &done.stdout[..build_idx];
        assert!(
            before.lines().any(|line| {
                if let Some(rest) =
                    line.strip_prefix("manifests will be signed with: release key SHA256:")
                    && let Some((hex, tail)) = rest.split_once(", public key ")
                {
                    return is_hex_64(hex) && tail == public;
                }
                false
            }),
            "before:\n{before}"
        );
        assert!(
            before.contains(&format!(
                "app will be signed with: {identity}, SHA-1 {sha_a}\n"
            )),
            "before:\n{before}"
        );
        assert!(
            done.stderr.contains(&format!("asked for {sha_a}\n")),
            "{}",
            done.stderr
        );
        assert!(!format!("{}{}", done.stdout, done.stderr).contains(&key_contents));
        assert!(t.calls().is_empty());
    }
}

#[test]
fn test_only_a_build_made_to_ship_has_the_installed_apps_identity() {
    let t = ScriptsTest::new();
    let shipped = "com.sidpremkumar.clawban clawban\n";
    let lab = "com.sidpremkumar.clawban.runelab clawban-runelab\n";
    let cases: &[(Option<&str>, &str)] = &[
        (None, lab),
        (Some(""), lab),
        (Some("0"), lab),
        (Some("1"), shipped),
    ];
    for &(switch, expected) in cases {
        let mut env = t.base.env.clone();
        if let Some(val) = switch {
            env.insert("CLAWBAN_SHIPPED".to_owned(), val.to_owned());
        } else {
            env.remove("CLAWBAN_SHIPPED");
        }
        let done = run_cmd(
            repo_root().join("rust/scripts/bundle-mac.sh"),
            &["--identity"],
            Some(&env),
            true,
        );
        assert_eq!(done.stdout, expected, "switch={switch:?}");
    }
}

#[test]
fn test_the_appcast_offers_the_build_to_apple_silicon_only() {
    let t = ScriptsTest::new();
    let notes_html = t.base.dir.join("notes.html");
    fs::write(&notes_html, "<ul><li>A &amp; b</li></ul>").unwrap();
    let feed = t.base.dir.join("appcast.xml");
    let xml = run_cmd(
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
    fs::write(&feed, &xml).unwrap();
    run_cmd(
        "/usr/bin/xmllint",
        &["--noout", feed.to_str().unwrap()],
        None,
        true,
    );
    assert_eq!(
        xml.matches("<sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>")
            .count(),
        1
    );
    assert!(xml.contains("<sparkle:minimumSystemVersion>15.0</sparkle:minimumSystemVersion>"));
}

// --- Bundling ------------------------------------------------------------------------------------

#[test]
fn test_the_programs_come_from_where_cargo_built_them() {
    let t = ScriptsTest::new();
    let rust = t.base.repo.join("rust");
    fs::copy(repo_root().join("rust/Cargo.toml"), rust.join("Cargo.toml")).unwrap();
    let cargo_toml = fs::read_to_string(rust.join("Cargo.toml")).unwrap();
    let rev = cargo_toml
        .lines()
        .find(|l| l.starts_with("rune = "))
        .and_then(|l| l.split("rev = \"").nth(1))
        .and_then(|s| s.split('"').next())
        .expect("rune rev in Cargo.toml");
    let rune_bin = rust.join(format!("target/rune-tools/{rev}/bin/rune"));
    write_executable(&rune_bin, FAKE_RUNE);

    t.tool(
        "cargo",
        r#"#!/bin/sh
case "$*" in *--release*) profile=release ;; *) profile=debug ;; esac
folder=${CARGO_TARGET_DIR:-target}/$profile
mkdir -p "$folder"
for name in clawban clawban-mcp-bridge clawban-rex-hook; do echo "$name, $profile, just built" >"$folder/$name"; done
"#,
    );
    t.tool(
        "codesign",
        r#"#!/bin/sh
case "$1" in -dv) echo "Identifier=com.sidpremkumar.clawban.runelab" >&2 ;; esac
"#,
    );

    let programs: BTreeMap<&str, &str> = BTreeMap::from([
        ("clawban", "clawban"),
        ("clawban-mcp", "clawban-mcp-bridge"),
        ("clawban-mcp-bridge", "clawban-mcp-bridge"),
        ("clawban-rex-hook", "clawban-rex-hook"),
    ]);

    let run_bundle = |profile: &str, args: &[&str], target_dir: Option<&str>| {
        let _ = fs::remove_dir_all(rust.join("target/bundle"));
        for old in ["debug", "release"] {
            fs::create_dir_all(rust.join("target").join(old)).unwrap();
            for built in ["clawban", "clawban-mcp-bridge", "clawban-rex-hook"] {
                fs::write(
                    rust.join("target").join(old).join(built),
                    "left from an earlier build",
                )
                .unwrap();
            }
        }
        let mut env = t.base.env.clone();
        if let Some(dir) = target_dir {
            env.insert("CARGO_TARGET_DIR".to_owned(), dir.to_owned());
        }
        let done = run_cmd(rust.join("scripts/bundle-mac.sh"), args, Some(&env), false);
        assert_eq!(done.code, 0, "{}", done.stderr);
        let macos = rust.join("target/bundle/Clawban.app/Contents/MacOS");
        let actual: BTreeMap<String, String> = fs::read_dir(&macos)
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                (
                    p.file_name().unwrap().to_string_lossy().into_owned(),
                    fs::read_to_string(&p).unwrap(),
                )
            })
            .collect();
        let expected: BTreeMap<String, String> = programs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), format!("{v}, {profile}, just built\n")))
            .collect();
        assert_eq!(actual, expected);
    };

    let space_dir = t.base.dir.join("else where").to_string_lossy().into_owned();
    for target_dir in [None, Some(space_dir.as_str()), Some("target/other")] {
        run_bundle("debug", &["--debug"], target_dir);
        run_bundle("release", &[], target_dir);
    }
}

// --- Installing ----------------------------------------------------------------------------------

fn setup_install() -> (ScriptsTest, String, String) {
    let t = ScriptsTest::new();
    let project_text =
        fs::read_to_string(repo_root().join("project.yml")).expect("read project.yml");
    let identity = read_project_field(&project_text, "CODE_SIGN_IDENTITY:");
    let team = read_project_field(&project_text, "DEVELOPMENT_TEAM:");
    write_executable(
        &t.base.repo.join("rust/scripts/bundle-mac.sh"),
        "#!/bin/sh\necho \"shipped $CLAWBAN_SHIPPED, asked for ${APPLE_SIGN_IDENTITY-nothing}\"\nexit 1\n",
    );
    for name in ["pkill", "open"] {
        t.tool(name, "#!/bin/sh\nexit 1\n");
    }
    (t, identity, team)
}

#[test]
fn test_of_two_certificates_with_the_name_one_signs_by_its_sha1() {
    let (t, identity, team) = setup_install();
    let sha_a = "A".repeat(40);
    let sha_b = "B".repeat(40);
    let old = (sha_a.as_str(), identity.as_str(), team.as_str(), 100);
    let new = (sha_b.as_str(), identity.as_str(), team.as_str(), 200);

    for (listed, expected_sha) in [
        (vec![old], sha_a.as_str()),
        (vec![old, new], sha_b.as_str()),
        (vec![new, old], sha_b.as_str()),
    ] {
        t.certificates(&listed);
        let done = t.script("install.sh", &[], &[]);
        assert_eq!(done.code, 1);
        assert!(!t.base.home.join("Applications").exists());
        assert_eq!(
            done.stdout,
            format!("shipped 1, asked for {expected_sha}\n"),
            "{}",
            done.stderr
        );
        assert!(
            done.stderr
                .contains(&format!("SHA-1 {}…", &expected_sha[..12]))
        );
    }
}

#[test]
fn test_without_the_identity_the_build_is_signed_ad_hoc() {
    let (t, _, team) = setup_install();
    let sha_a = "A".repeat(40);
    let other = (
        sha_a.as_str(),
        "Apple Development: Someone (ABC)",
        team.as_str(),
        100,
    );
    for listed in [vec![], vec![other]] {
        t.certificates(&listed);
        let done = t.script("install.sh", &[], &[]);
        assert_eq!(done.code, 1);
        assert!(!t.base.home.join("Applications").exists());
        assert_eq!(done.stdout, "shipped 1, asked for nothing\n");
        assert_eq!(
            done.stderr,
            "Note: Apple Development signing identity not found in Keychain; building with ad-hoc signing (-).\n"
        );
    }
}

// --- SigningIdentity -----------------------------------------------------------------------------

const TEST_NAME: &str = "Apple Development: Someone (ABC)";
const TEST_TEAM: &str = "TEAMAAAAAA";

fn find_identity(t: &ScriptsTest, listed: &[(&str, &str, &str, i64)]) -> CmdOutput {
    t.certificates(listed);
    run_cmd(
        t.base.repo.join("rust/scripts/signing-identity.sh"),
        &["find", TEST_NAME, TEST_TEAM],
        Some(&t.base.env),
        false,
    )
}

fn assert_finds(t: &ScriptsTest, sha1: &str, listed: &[(&str, &str, &str, i64)]) -> String {
    let done = find_identity(t, listed);
    assert_eq!(
        (done.code, done.stdout.as_str()),
        (0, format!("{sha1}\n").as_str()),
        "{}",
        done.stderr
    );
    assert_eq!(done.stderr.matches('\n').count(), 1, "one line");
    assert!(
        done.stderr.contains(&format!(
            "\"{TEST_NAME}\", SHA-1 {}…, expires ",
            &sha1[..12]
        )) && done.stderr.contains(" GMT"),
        "{}",
        done.stderr
    );
    done.stderr
}

fn assert_finds_none(t: &ScriptsTest, listed: &[(&str, &str, &str, i64)]) {
    let done = find_identity(t, listed);
    assert_eq!((done.code, done.stdout.as_str()), (1, ""));
    assert!(
        done.stderr.contains(&format!(
            "no signing identity \"{TEST_NAME}\" of team {TEST_TEAM}"
        )),
        "{}",
        done.stderr
    );
}

#[test]
fn test_one_match() {
    let t = ScriptsTest::new();
    let old = "A".repeat(40);
    let stderr = assert_finds(&t, &old, &[(&old, TEST_NAME, TEST_TEAM, 100)]);
    assert!(!stderr.contains("the last to expire"));
}

#[test]
fn test_of_two_with_the_name_the_last_to_expire_signs_in_whatever_order() {
    let t = ScriptsTest::new();
    let old_sha = "A".repeat(40);
    let new_sha = "B".repeat(40);
    let old = (old_sha.as_str(), TEST_NAME, TEST_TEAM, 100);
    let new = (new_sha.as_str(), TEST_NAME, TEST_TEAM, 200);
    for listed in [[old, new], [new, old]] {
        let stderr = assert_finds(&t, &new_sha, &listed);
        assert!(stderr.contains("the last to expire of 2"), "{stderr}");
    }
    let same_day = (old_sha.as_str(), TEST_NAME, TEST_TEAM, 200);
    assert_eq!(
        find_identity(&t, &[new, same_day]).stdout,
        find_identity(&t, &[same_day, new]).stdout
    );
}

#[test]
fn test_a_certificate_listed_twice_counts_once() {
    let t = ScriptsTest::new();
    let old = "A".repeat(40);
    let one = (old.as_str(), TEST_NAME, TEST_TEAM, 100);
    let stderr = assert_finds(&t, &old, &[one, one]);
    assert!(!stderr.contains("the last to expire"));
}

#[test]
fn test_another_team_another_name_and_an_expired_one_never_sign() {
    let t = ScriptsTest::new();
    let old = "A".repeat(40);
    let new = "B".repeat(40);
    let other_name = format!("{TEST_NAME} 2");
    let one = (old.as_str(), TEST_NAME, TEST_TEAM, 100);
    for other in [
        (new.as_str(), TEST_NAME, "TEAMBBBBBB", 200),
        (new.as_str(), TEST_NAME, TEST_TEAM, -1),
        (new.as_str(), other_name.as_str(), TEST_TEAM, 200),
    ] {
        assert_finds(&t, &old, &[one, other]);
        assert_finds_none(&t, &[other]);
    }
}

#[test]
fn test_none() {
    let t = ScriptsTest::new();
    assert_finds_none(&t, &[]);
}

#[test]
fn test_the_update_lab_finds_it_the_same_way() {
    let t = ScriptsTest::new();
    let old = "A".repeat(40);
    t.certificates(&[(&old, TEST_NAME, "TEAMBBBBBB", 100)]);
    let mut env = t.base.env.clone();
    env.insert("APPLE_SIGN_IDENTITY".to_owned(), TEST_NAME.to_owned());
    let done = run_cmd(
        t.base.repo.join("rust/scripts/update-lab.sh"),
        &[] as &[&str],
        Some(&env),
        false,
    );
    assert_eq!(done.code, 1);
    assert!(
        done.stderr
            .contains(&format!("no signing identity \"{TEST_NAME}\" of team ")),
        "{}",
        done.stderr
    );
    assert!(!t.base.repo.join("rust/target").exists());
}

#[test]
fn test_a_signed_app_has_to_be_one_that_installed_copies_accept() {
    let t = ScriptsTest::new();
    let app_id = "com.example.app";
    let own = format!(
        "identifier \"{app_id}\" and anchor apple generic and certificate leaf[subject.CN] = \"{TEST_NAME}\" and certificate 1[field.1.2.840.113635.100.6.2.1] /* exists */"
    );

    let bundle = t.base.dir.join("A.app");
    fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
    fs::write(bundle.join("Contents/MacOS/helper"), "").unwrap();

    let run_check = |name: &str, team: &str, designated: &str, refuse: &str, helper: &str| {
        t.tool(
            "codesign",
            &format!(
                r#"#!/bin/sh
case "$*" in
  *--verbose=2*/helper) printf '%s\n' 'Authority={TEST_NAME}' 'TeamIdentifier={helper}' ;;
  *--verbose=2*) printf '%s\n' 'Authority={name}' 'Authority=Apple Root CA' 'TeamIdentifier={team}' ;;
  *-r-*) printf '%s\n' 'designated => {designated}' ;;
  *--verify*'{refuse}'*) echo 'failed to satisfy' >&2; exit 3 ;;
esac
"#
            ),
        );
        run_cmd(
            t.base.repo.join("rust/scripts/signing-identity.sh"),
            &[
                "check",
                bundle.to_str().unwrap(),
                app_id,
                TEST_NAME,
                TEST_TEAM,
            ],
            Some(&t.base.env),
            false,
        )
    };

    let ok = run_check(TEST_NAME, TEST_TEAM, &own, "nothing", TEST_TEAM);
    assert_eq!(ok.code, 0, "{}", ok.stderr);
    let _ = Path::new(&bundle);

    for (done, why) in [
        (
            run_check(TEST_NAME, "TEAMBBBBBB", &own, "nothing", TEST_TEAM),
            "signed by team TEAMBBBBBB",
        ),
        (
            run_check(TEST_NAME, "not set", &own, "nothing", TEST_TEAM),
            "signed by team not set",
        ),
        (
            run_check(TEST_NAME, TEST_TEAM, &own, "nothing", "TEAMBBBBBB"),
            "helper is signed by team TEAMBBBBBB",
        ),
        (
            run_check("Someone else", TEST_TEAM, &own, "nothing", TEST_TEAM),
            "signed by \"Someone else\"",
        ),
        (
            run_check(TEST_NAME, TEST_TEAM, &own, "subject.CN", TEST_TEAM),
            "Swift copies (Sparkle) would refuse",
        ),
        (
            run_check(TEST_NAME, TEST_TEAM, &own, "subject.OU", TEST_TEAM),
            "Rune copies would refuse",
        ),
        (
            run_check(TEST_NAME, TEST_TEAM, "cdhash H\"00\"", "nothing", TEST_TEAM),
            "designated requirement has changed",
        ),
    ] {
        assert_eq!(done.code, 1, "expected failure for {why}");
        assert!(
            done.stderr.contains(why),
            "expected '{why}' in {}",
            done.stderr
        );
    }
}
