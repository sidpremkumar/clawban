//! `clawban-xtask beta-notes`: what each copy sees in Sparkle's update window.
//! Ports `BetaReleaseNotesTests.swift`.

mod common;

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use common::{RepoTest, repo_root, run_cmd, write_executable, xtask_bin};
use serde_json::{Value, json};

const SPARKLE: &str = r#"xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle""#;

// Shows the notes in a real WKWebView, marked the way Sparkle's SUWKWebView.m marks the installed build, and prints the
// versions still visible. The page answers through its title, which needs no callback.
const VISIBLE_JS: &str = r#"
ObjC.import("WebKit");
function run([path, installed]) {
  const html = $.NSString.stringWithContentsOfFileEncodingError(path, $.NSUTF8StringEncoding, null);
  const script = `
    document.querySelectorAll('[data-sparkle-version="${installed}"]')
    .forEach(installedVersionElement =>
    installedVersionElement.classList.add('sparkle-installed-version')
    );
    document.title = "visible:" + Array.from(document.querySelectorAll('section.release'))
      .filter(el => getComputedStyle(el).display !== 'none')
      .map(el => el.querySelector('h4').textContent.trim()).join(' ');`;
  const content = $.WKUserContentController.alloc.init;
  content.addUserScript($.WKUserScript.alloc.initWithSourceInjectionTimeForMainFrameOnly(script, 1, true));
  const config = $.WKWebViewConfiguration.alloc.init;
  config.userContentController = content;
  const view = $.WKWebView.alloc.initWithFrameConfiguration($.NSMakeRect(0, 0, 480, 320), config);
  view.loadHTMLStringBaseURL(html, $());
  for (let i = 0; i < 300; i++) {
    $.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(0.1));
    const title = ObjC.unwrap(view.title) || "";
    if (title.startsWith("visible:")) return title.slice(8);
  }
  throw new Error("the page never loaded");
}
"#;

fn release_json(version: &str, sha: &str, build: Option<&str>, prerelease: bool) -> Value {
    let marker = match build {
        Some(b) => format!("Built from `{sha}` (build `{b}`)."),
        None => format!("Built from `{sha}`."),
    };
    json!({
        "tag_name": format!("v{version}"),
        "draft": false,
        "prerelease": prerelease,
        "body": format!("- Old\n\n{marker}"),
        "assets": [],
    })
}

fn run_beta_notes(
    t: &RepoTest,
    version: &str,
    extra: &[&str],
    releases: Option<Value>,
) -> (String, String) {
    let html_out = t.dir.join("notes.html");
    let notes_out = t.dir.join("notes.md");
    let mut args: Vec<String> = vec![
        "beta-notes".to_owned(),
        "--repo-dir".to_owned(),
        t.repo.to_string_lossy().into_owned(),
        "--version".to_owned(),
        version.to_owned(),
        "--build".to_owned(),
        "202612200300".to_owned(),
    ];
    args.extend(extra.iter().map(|s| (*s).to_owned()));
    if let Some(rels) = releases {
        let rel_path = t.dir.join("releases.json");
        fs::write(&rel_path, serde_json::to_string(&rels).expect("json")).expect("write releases");
        args.push("--releases-json".to_owned());
        args.push(rel_path.to_string_lossy().into_owned());
    }
    args.push("--html-out".to_owned());
    args.push(html_out.to_string_lossy().into_owned());
    args.push("--notes-out".to_owned());
    args.push(notes_out.to_string_lossy().into_owned());

    run_cmd(xtask_bin(), &args, Some(&t.env), true);
    (
        fs::read_to_string(&notes_out).expect("read notes.md"),
        fs::read_to_string(&html_out).expect("read notes.html"),
    )
}

struct LocalServer {
    url: String,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl LocalServer {
    fn start(body: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind 127.0.0.1:0");
        listener.set_nonblocking(true).expect("set_nonblocking");
        let port = listener.local_addr().expect("local_addr").port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let mut buf = [0u8; 4096];
                        let _ = stream.read(&mut buf);
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("http://127.0.0.1:{port}/appcast.xml"),
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[test]
fn test_partitions_commits_per_beta_stops_at_stable_and_survives_the_promote_rewrite() {
    let t = RepoTest::new();
    let pre_stable = t.commit("Pre-stable change", &["a.txt"]);
    let stable = t.commit("Stable release commit", &["b.txt"]);
    t.commit("Beta 12 change A", &["c.txt"]);
    let beta12 = t.commit("Beta 12 change B", &["d.txt"]);
    let beta13 = t.commit("Beta 13 <xml> & ]]> fix", &["e.txt"]);
    t.commit("Beta 14 latest change", &["f.txt"]);

    // Beta 13's body has no build number, so it is read from its appcast.
    let server = LocalServer::start(format!(
        "<rss {SPARKLE}><channel><item><sparkle:version>202612200200</sparkle:version></item></channel></rss>"
    ));
    let mut draft_14 = release_json("0.1.14", &beta13, None, true);
    draft_14["draft"] = json!(true);
    let mut rel_13 = release_json("0.1.13", &beta13, None, true);
    rel_13["assets"] = json!([{"name": "appcast.xml", "browser_download_url": server.url}]);

    let (notes, html) = run_beta_notes(
        &t,
        "0.1.14",
        &[],
        Some(json!([
            {"tag_name": "beta-feed", "draft": false, "prerelease": true, "body": "Rolling feed"},
            draft_14,
            rel_13,
            release_json("0.1.12", &beta12, Some("202612200100"), true),
            release_json("0.1.10", &stable, None, false),
            release_json("0.1.9", &pre_stable, Some("202612190000"), true),
        ])),
    );

    assert_eq!(notes, "- Beta 14 latest change\n");
    for build in ["202612200300", "202612200200", "202612200100"] {
        assert!(
            html.contains(&format!(
                r#"<section class="release" data-sparkle-version="{build}">"#
            )),
            "missing build {build} in {html}"
        );
    }
    for item in [
        "Beta 14 latest change",
        "Beta 13 &lt;xml&gt; &amp; ]]&gt; fix",
        "Beta 12 change B",
        "Beta 12 change A",
    ] {
        assert!(
            html.contains(&format!("<li>{item}</li>")),
            "missing {item} in {html}"
        );
    }
    assert!(!html.contains("Stable release commit"));
    assert!(!html.contains("Pre-stable change"));

    // In the appcast the Rune scripts write, it is valid XML, and promoting can replace it.
    let root = repo_root();
    let appcast_path = t.dir.join("appcast.xml");
    let appcast = run_cmd(
        root.join("scripts/rune/appcast.sh"),
        &[
            "0.1.14",
            "202612200300",
            "https://example.com/a.zip",
            r#"sparkle:edSignature="abc" length="1""#,
            t.dir.join("notes.html").to_str().unwrap(),
        ],
        Some(&t.env),
        true,
    )
    .stdout;
    fs::write(&appcast_path, appcast).unwrap();
    run_cmd(
        "/usr/bin/xmllint",
        &["--noout", appcast_path.to_str().unwrap()],
        None,
        true,
    );

    let promote = fs::read_to_string(root.join("scripts/rune/promote-release.sh")).unwrap();
    let rewrite = promote
        .lines()
        .find(|line| line.contains("s{<description>"))
        .expect("promote rewrite line")
        .trim()
        .trim_end_matches(" \\")
        .trim_matches('\'');
    let mut perl_env = t.env.clone();
    perl_env.insert(
        "NOTES_HTML".to_owned(),
        "<li>Promoted release</li>".to_owned(),
    );
    run_cmd(
        "/usr/bin/perl",
        &["-0pi", "-e", rewrite, appcast_path.to_str().unwrap()],
        Some(&perl_env),
        true,
    );
    run_cmd(
        "/usr/bin/xmllint",
        &["--noout", appcast_path.to_str().unwrap()],
        None,
        true,
    );
    let rewritten = fs::read_to_string(&appcast_path).unwrap();
    assert!(rewritten.contains("<li>Promoted release</li>"));
    assert!(!rewritten.contains("data-sparkle-version"));
}

#[test]
fn test_sparkles_web_view_hides_the_installed_and_older_betas() {
    let t = RepoTest::new();
    let stable = t.commit("Stable", &["s.txt"]);
    let beta12 = t.commit("Beta 12 change", &["b12.txt"]);
    let beta13 = t.commit("Beta 13 change", &["b13.txt"]);
    t.commit("Beta 14 change", &["b14.txt"]);

    run_beta_notes(
        &t,
        "0.1.14",
        &[],
        Some(json!([
            release_json("0.1.13", &beta13, Some("202612200200"), true),
            release_json("0.1.12", &beta12, Some("202612200100"), true),
            release_json("0.1.10", &stable, None, false),
        ])),
    );

    let script = t.dir.join("visible.js");
    fs::write(&script, VISIBLE_JS).unwrap();
    for (installed, visible) in [
        ("202612200200", "0.1.14"),               // the previous beta
        ("202612200100", "0.1.14 0.1.13"),        // skipped one
        ("202612190000", "0.1.14 0.1.13 0.1.12"), // the last release
    ] {
        let shown = run_cmd(
            "/usr/bin/osascript",
            &[
                "-l",
                "JavaScript",
                script.to_str().unwrap(),
                t.dir.join("notes.html").to_str().unwrap(),
                installed,
            ],
            None,
            true,
        );
        assert_eq!(shown.stdout.trim(), visible, "from {installed}");
    }
}

#[test]
fn test_a_rebuilt_beta_keeps_its_marker_and_dry_run_and_override_work() {
    let t = RepoTest::new();
    let stable = t.commit("Stable", &["s.txt"]);
    let same = t.commit("Feature X", &["x.txt"]);
    let releases = json!([
        release_json("0.1.12", &same, Some("202612200200"), true),
        release_json("0.1.11", &same, Some("202612200100"), true),
        release_json("0.1.10", &stable, None, false),
    ]);

    let (_, html) = run_beta_notes(&t, "0.1.13", &[], Some(releases.clone()));
    assert!(html.contains(r#"data-sparkle-version="202612200200""#));
    assert!(html.contains(r#"data-sparkle-version="202612200100""#));
    assert!(html.contains("Rebuilt from"));

    let (notes, html) = run_beta_notes(
        &t,
        "0.1.13",
        &["--override-notes", "- Custom note A\n- Custom note B"],
        Some(releases),
    );
    assert_eq!(notes, "- Custom note A\n- Custom note B\n");
    for item in ["Custom note A", "Custom note B", "Feature X"] {
        assert!(html.contains(&format!("<li>{item}</li>")));
    }

    let (notes, html) = run_beta_notes(&t, "0.1.13", &["--dry-run"], None);
    assert_eq!(notes, "- Feature X\n");
    assert!(html.contains(r#"data-sparkle-version="202612200300""#));
    assert!(html.contains("<li>Feature X</li>"));
}

#[test]
fn test_the_last_release_is_found_behind_more_betas_than_one_page_holds() {
    let mut t = RepoTest::new();
    let stable = t.commit("Stable", &["s.txt"]);
    t.commit("Feature A", &["a.txt"]);
    let beta = t.commit("Feature B", &["b.txt"]);
    t.commit("Feature C", &["c.txt"]);

    let bin_dir = t.dir.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    fs::write(
        bin_dir.join("page.json"),
        serde_json::to_string(&json!([release_json(
            "0.1.12",
            &beta,
            Some("202612200200"),
            true
        )]))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        bin_dir.join("latest.json"),
        serde_json::to_string(&release_json("0.1.10", &stable, None, false)).unwrap(),
    )
    .unwrap();

    write_executable(
        &bin_dir.join("gh"),
        r#"#!/bin/sh
dir="$(cd "$(dirname "$0")" && pwd)"
case "$2" in
  "repos/o/r/releases?per_page=100") cat "$dir/page.json" ;;
  "repos/o/r/releases/latest") cat "$dir/latest.json" ;;
  *) echo "unexpected gh $*" >&2; exit 1 ;;
esac
"#,
    );

    let orig_path = t.env.get("PATH").cloned().unwrap_or_default();
    t.env.insert(
        "PATH".to_owned(),
        format!("{}:{orig_path}", bin_dir.display()),
    );

    let (_, html) = run_beta_notes(&t, "0.1.13", &["--repo", "o/r"], None);
    for item in ["Feature A", "Feature B", "Feature C"] {
        assert!(html.contains(&format!("<li>{item}</li>")), "missing {item}");
    }
    assert!(!html.contains("<li>Stable</li>"));
}
