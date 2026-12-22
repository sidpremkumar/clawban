use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::time::Duration;

use clawban_domain::agent_runtime::WorktreeKind;
use clawban_rex_protocol::state::file_name;
use tempfile::TempDir;

use super::*;
use crate::process::{FakeRunner, Output};
use crate::rex::testing::TestClock;

const AGENT: &str = "cb_11111111111111111111111111111111";
const BLOCK: &str = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0b42";

struct Home {
    folder: TempDir,
    workspace: PathBuf,
    projects: PathBuf,
    runner: Arc<FakeRunner>,
    clock: Arc<TestClock>,
}

impl Home {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let workspace = folder.path().join("web_app.clove/fix-auth");
        let projects = folder.path().join("projects");
        fs::create_dir_all(&workspace).unwrap();
        fs::create_dir_all(projects.join(project_folder_name(&workspace))).unwrap();
        fs::create_dir(folder.path().join("states")).unwrap();
        let text = "\u{1B}[33mkey=ghp_1234567890abcdefghijklmnopQRSTUV\u{1B}[0m";
        let answer = Output::ok(text);
        Self {
            folder,
            workspace,
            projects,
            runner: Arc::new(FakeRunner::always(Ok(answer))),
            clock: Arc::new(TestClock::new()),
        }
    }

    fn own_file(&self, name: &str) -> PathBuf {
        self.projects
            .join(project_folder_name(&self.workspace))
            .join(name)
    }

    /// A reader for an agent whose hook reported `transcript`.
    fn reader(&self, cli: RexCli, transcript: &Path) -> TranscriptReader {
        let states = self.folder.path().join("states");
        let state = format!(
            r#"{{"agent_id":"{AGENT}","block_id":"{BLOCK}","state":"running","transcript_path":"{}"}}"#,
            transcript.display()
        );
        fs::write(states.join(file_name(AGENT, BLOCK)), state).unwrap();
        let redactor: Arc<Redactor> = Arc::default();
        let agent = RexAgentRef {
            agent_id: AGENT.into(),
            session_id: "session:0001".into(),
            window_id: "window:0001".into(),
            block_id: BLOCK.into(),
            cli,
            model: None,
            worktree_kind: WorktreeKind::None,
            pane_count: None,
        };
        let sources = TranscriptSources {
            projects: self.projects.clone(),
            client: RexClient::new(self.runner.clone(), "/Users/alice", || {}),
            telemetry: Arc::new(Telemetry::new(states, redactor.clone(), self.clock.clone())),
            redactor,
            clock: self.clock.clone(),
        };
        TranscriptReader::new(agent, &self.workspace, sources)
    }

    fn opens(&self, path: &Path) -> bool {
        open_confined(path, &self.workspace, &self.projects).is_some()
    }
}

fn line(id: &str, role: &str, content: &str) -> String {
    format!(
        r#"{{"uuid":"{id}","type":"{role}","message":{{"role":"{role}","content":{content}}}}}"#
    ) + "\n"
}

fn texts(items: &[Item]) -> Vec<(bool, &str)> {
    let message = |item: &'_ Item| match &item.kind {
        ItemKind::Message { is_user, .. } => *is_user,
        other => panic!("{other:?}"),
    };
    let text = |item| match item {
        &Item {
            kind: ItemKind::Message { ref text, .. },
            ..
        } => &**text,
        other => panic!("{other:?}"),
    };
    items
        .iter()
        .map(|item| (message(item), text(item)))
        .collect()
}

#[test]
fn only_transcripts_of_the_same_workspace_are_opened() {
    let home = Home::new();
    let name = project_folder_name(&home.workspace);
    assert!(name.ends_with("web-app-clove-fix-auth"), "{name}");
    assert!(!name.contains(['.', '_', '/']));

    let own = home.own_file("session.jsonl");
    let other = home.projects.join("-other-repo/secret.jsonl");
    fs::create_dir(other.parent().unwrap()).unwrap();
    for file in [&own, &other] {
        fs::write(file, "{}\n").unwrap();
    }
    assert!(home.opens(&own));
    assert!(!home.opens(&other));
    assert!(!home.opens(&home.own_file("../-other-repo/secret.jsonl")));
    assert!(!home.opens(&home.own_file("")));
    let link = home.own_file("escape.jsonl");
    symlink(&other, &link).unwrap();
    assert!(!home.opens(&link));

    // The workspace's folder is itself a link to somewhere else.
    let folder = home.own_file("");
    fs::remove_dir_all(&folder).unwrap();
    symlink(other.parent().unwrap(), home.projects.join(&name)).unwrap();
    assert!(!home.opens(&home.own_file("secret.jsonl")));
}

#[test]
fn a_transcript_is_read_as_it_grows() {
    let home = Home::new();
    let file = home.own_file("session.jsonl");
    let said = line(
        "u1",
        "assistant",
        r#"[{"type":"text","text":"Hello with AKIAIOSFODNN7EXAMPLE"}]"#,
    );
    fs::write(&file, said).unwrap();
    let mut reader = home.reader(RexCli::Claude, &file);
    assert_eq!(texts(&reader.read()), [(false, "Hello with [REDACTED]")]);

    // The second line arrives in two parts.
    let next = line("u2", "user", r#""Follow up""#);
    let (start, end) = next.split_at(30);
    let mut open = fs::File::options().append(true).open(&file).unwrap();
    open.write_all(start.as_bytes()).unwrap();
    assert_eq!(reader.read().len(), 1);
    open.write_all(end.as_bytes()).unwrap();
    let items = reader.read();
    assert_eq!(texts(&items)[1..], [(true, "Follow up")]);
    assert_eq!(items[1].id.as_str(), "u2-0");

    // A new one starts over.
    fs::write(&file, line("u3", "user", r#""Again""#)).unwrap();
    assert_eq!(texts(&reader.read()), [(true, "Again")]);
    assert!(home.runner.calls().is_empty());
}

#[test]
fn a_line_that_is_too_long_is_left_out() {
    let home = Home::new();
    let file = home.own_file("big.jsonl");
    let long = "A".repeat(CHUNK as usize + 50_000) + "\n";
    let good = line("after", "assistant", r#""Recovered""#);
    fs::write(&file, long.clone() + &good).unwrap();
    let mut reader = home.reader(RexCli::Claude, &file);
    assert_eq!(texts(&reader.read()), [(false, "Recovered")]);

    // The same while it's being read.
    let mut open = fs::File::options().append(true).open(&file).unwrap();
    open.write_all((long + &good).as_bytes()).unwrap();
    assert_eq!(reader.read().len(), 1);
    assert_eq!(reader.read().len(), 2);
}

#[test]
fn tools_and_thoughts_are_items_too() {
    let content = r#"[
        {"type":"thinking","thinking":"Hm"},
        {"type":"tool_use","name":"Bash","input":{"command":"ls"}},
        {"type":"tool_result","content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]},
        {"type":"text","text":"  "},
        {"type":"image"}
    ]"#
    .replace('\n', "");
    let line = line("x", "assistant", &content);
    let items = items(line.trim_end().as_bytes(), 1, &Redactor::default());
    let ids: Vec<_> = items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["x-0", "x-1", "x-2"]);
    assert_eq!(items[0].kind, ItemKind::Reasoning("Hm".to_owned()));
    let ItemKind::Tool(tool) = &items[1].kind else {
        panic!()
    };
    assert_eq!(tool.kind, ToolKind::Command);
    assert_eq!(tool.input.as_deref(), Some(r#"{"command":"ls"}"#));
    let ItemKind::Tool(tool) = &items[2].kind else {
        panic!()
    };
    assert_eq!(tool.output.as_deref(), Some("a\nb"));
}

#[test]
fn the_text_of_a_pane_is_asked_for_every_two_seconds() {
    let home = Home::new();
    let mut reader = home.reader(RexCli::Codex, Path::new("/none"));
    let first = reader.read();
    assert_eq!(reader.read(), first);
    assert_eq!(home.runner.calls().len(), 1);
    let texts = texts(&first);
    assert!(
        texts[0].1.contains("[REDACTED]") && !texts[0].1.contains("ghp_"),
        "{texts:?}"
    );

    home.clock.go_on(Duration::from_millis(2500));
    reader.read();
    assert_eq!(home.runner.calls().len(), 2);
}

fn append(file: &Path, text: &str) {
    let mut open = fs::File::options().append(true).open(file).unwrap();
    open.write_all(text.as_bytes()).unwrap();
}

/// How the items came, and what they say.
fn update(reader: &mut TranscriptReader) -> (&'static str, Vec<String>) {
    let (how, items) = match reader.read_changes() {
        Update::Unchanged => ("unchanged", vec![]),
        Update::Added(items) => ("added", items),
        Update::Replaced(items) => ("replaced", items),
    };
    let texts = texts(&items).into_iter().map(|(_, text)| text.to_owned());
    (how, texts.collect())
}

fn said(how: &'static str, texts: &[&str]) -> (&'static str, Vec<String>) {
    (how, texts.iter().map(|&text| text.to_owned()).collect())
}

#[test]
fn an_unchanged_transcript_is_not_read_again() {
    let home = Home::new();
    let file = home.own_file("session.jsonl");
    fs::write(&file, line("u1", "user", r#""One""#)).unwrap();
    let mut reader = home.reader(RexCli::Claude, &file);
    assert_eq!(update(&mut reader), said("replaced", &["One"]));
    let read = CHUNKS_READ.get();
    assert_eq!(update(&mut reader), said("unchanged", &[]));
    assert_eq!(update(&mut reader), said("unchanged", &[]));
    assert_eq!(CHUNKS_READ.get(), read);

    append(&file, &line("u2", "user", r#""Two""#));
    assert_eq!(update(&mut reader), said("added", &["Two"]));
    // A line that hasn't ended yet is no item.
    let next = line("u3", "user", r#""Three""#);
    let (start, end) = next.split_at(30);
    append(&file, start);
    assert_eq!(update(&mut reader), said("unchanged", &[]));
    append(&file, end);
    assert_eq!(update(&mut reader), said("added", &["Three"]));
    assert_eq!(texts(&reader.read()).len(), 3, "read still has them all");
    assert_eq!(update(&mut reader), said("unchanged", &[]));
}

#[test]
fn a_transcript_written_anew_replaces_the_old_one() {
    let home = Home::new();
    let file = home.own_file("session.jsonl");
    let one = |text: &str| line("u1", "user", &format!("{text:?}"));
    fs::write(&file, one("One") + &one("Two")).unwrap();
    let mut reader = home.reader(RexCli::Claude, &file);
    update(&mut reader);

    fs::write(&file, one("Cut")).unwrap();
    assert_eq!(update(&mut reader), said("replaced", &["Cut"]));
    // As long as before, with another time.
    fs::write(&file, one("New")).unwrap();
    let open = fs::File::options().write(true).open(&file).unwrap();
    open.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(5))
        .unwrap();
    assert_eq!(update(&mut reader), said("replaced", &["New"]));
    // Longer than before.
    fs::write(&file, one("Longer") + &one("than before")).unwrap();
    assert_eq!(
        update(&mut reader),
        said("replaced", &["Longer", "than before"])
    );
    // Another file in its place, with the same start.
    let other = home.own_file("other.jsonl");
    fs::write(&other, one("Longer") + &one("than before") + &one("More")).unwrap();
    fs::rename(&other, &file).unwrap();
    assert_eq!(
        update(&mut reader),
        said("replaced", &["Longer", "than before", "More"])
    );
    assert_eq!(update(&mut reader), said("unchanged", &[]));
}

#[test]
fn a_long_addition_is_read_to_its_end() {
    let home = Home::new();
    let file = home.own_file("session.jsonl");
    fs::write(&file, line("u0", "user", r#""Start""#)).unwrap();
    let mut reader = home.reader(RexCli::Claude, &file);
    update(&mut reader);
    // More than a chunk without an item, then one: the file doesn't change between the reads.
    let filler = "{}\n".repeat(CHUNK as usize / 3 + 1000);
    append(&file, &(filler + &line("u1", "user", r#""End""#)));
    assert_eq!(update(&mut reader), said("unchanged", &[]));
    assert_eq!(update(&mut reader), said("added", &["End"]));
}

#[test]
fn a_pane_is_replaced_only_when_its_text_changed() {
    let home = Home::new();
    let mut reader = home.reader(RexCli::Codex, Path::new("/none"));
    assert_eq!(update(&mut reader).0, "replaced");
    home.clock.go_on(Duration::from_secs(3));
    assert_eq!(update(&mut reader), said("unchanged", &[]));
    assert_eq!(home.runner.calls().len(), 2, "it was asked for again");
}

/// The numbers in the pull request: `cargo test --release -p clawban-integrations polling_200 -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn polling_200_unchanged_transcripts() {
    const ROUNDS: u32 = 20;
    let home = Home::new();
    let file = home.own_file("session.jsonl");
    let text = format!("{:?}", "word ".repeat(200));
    let lines: String = (0..300)
        .map(|n| line(&n.to_string(), "user", &text))
        .collect();
    fs::write(&file, lines).unwrap();
    let mut readers: Vec<_> = (0..200)
        .map(|_| home.reader(RexCli::Claude, &file))
        .collect();
    for reader in &mut readers {
        reader.read_changes();
    }
    let mut measure = |what: &str, poll: &dyn Fn(&mut TranscriptReader)| {
        let read = CHUNKS_READ.get();
        let start = home.clock.instant();
        (0..ROUNDS).for_each(|_| readers.iter_mut().for_each(poll));
        let each = start.elapsed() / ROUNDS;
        let reads = (CHUNKS_READ.get() - read) / ROUNDS as usize;
        println!("{what}: {each:?} and {reads} file reads for 200 transcripts");
    };
    measure("before, read", &|reader| {
        assert_eq!(reader.read().len(), 300)
    });
    measure("after, read_changes", &|reader| {
        assert_eq!(reader.read_changes(), Update::Unchanged);
    });
}
