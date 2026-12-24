mod last_checks;
mod lost;

use std::collections::BTreeSet;
use std::fs::{self, File, FileTimes};
use std::os::unix::fs::symlink;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Barrier, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use clawban_domain::pr::PrState;
use clawban_domain::time::Timestamp;

use super::testing::{HEAD, Machine, listed, open};
use super::*;
use crate::process::{FakeRunner, PATIENT, SystemRunner};

/// When pull requests were merged: long after any file of a test was written.
const LATER: i64 = 4_000_000_000;

fn target<'a>(machine: &'a Machine, path: &'a Path, policy: Policy) -> Target<'a> {
    Target {
        repo: &machine.repo,
        path,
        kind: WorktreeKind::Git,
        branch: None,
        policy,
        known_prs: &[],
    }
}

fn pr(number: u64, branch: &str, state: PrState, head: &str) -> PrDetails {
    let url = format!("https://github.com/o/r/pull/{number}");
    let mut pr = PrDetails::open(number, &url, "A change");
    pr.state = state;
    pr.head_ref_name = Some(branch.to_owned());
    pr.head_sha = Some(head.to_owned());
    pr.merged_at = (state == PrState::Merged).then_some(Timestamp::from_unix(LATER));
    pr
}

/// What `gh pr list` says about pull requests from the project's own branches.
fn on_github(prs: &[PrDetails]) -> String {
    let own = r#""headRepository":{"name":"r"},"headRepositoryOwner":{"login":"o"}"#;
    let prs = prs.iter().map(|pr| {
        let (state, url) = (pr.state.as_str().to_uppercase(), &pr.url);
        let head = pr.head_sha.as_deref().unwrap();
        let merged = pr.merged_at.map(|at| format!(r#""mergedAt":"{at}","#));
        let merged = merged.unwrap_or_default();
        format!(r#"{{"state":"{state}","headRefOid":"{head}",{merged}"url":"{url}",{own}}}"#)
    });
    format!("[{}]", prs.collect::<Vec<_>>().join(","))
}

/// The words of every call to a command that would change something.
fn changes(runner: &FakeRunner) -> Vec<Vec<String>> {
    let calls = runner.calls().into_iter();
    let calls = calls.map(|call| call.args_text());
    let changes = ["rm", "remove", "new", "add"];
    calls
        .filter(|args| args.iter().any(|arg| changes.contains(&&**arg)))
        .collect()
}

fn unsafe_because(result: Result<(), WorktreeError>) -> Vec<Violation> {
    match result {
        Err(WorktreeError::Unsafe(report)) => report.violations,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn clove_tries_a_second_name_and_reports_forks() {
    let machine = Machine::new();
    let clone = machine.folder("app.clove/task-1-ab12");
    let made = format!(r#"{{"path":"{}"}}"#, clone.display());
    let tries = AtomicUsize::new(0);
    let runner = Arc::new(FakeRunner::new(move |_| {
        Ok(match tries.fetch_add(1, Ordering::Relaxed) {
            0 => Output::failed(1, "error: branch 'clawban/task-1' already exists"),
            _ => Output::ok(made.clone()),
        })
    }));
    let new = NewWorktree {
        repo: &machine.repo,
        branch: "clawban/task-1",
        base: "main",
        use_clove: true,
        approve_clove_steps: false,
    };
    let created = Worktrees::new(runner.clone(), "/Users/alice")
        .create(&new)
        .unwrap();
    assert_eq!((created.kind, &created.path), (WorktreeKind::Clove, &clone));
    let calls = changes(&runner);
    assert_eq!(calls.len(), 2);
    let repo = machine.repo.to_str().unwrap();
    let args = [
        "-C",
        repo,
        "new",
        "clawban/task-1",
        "--base",
        "main",
        "--no-setup",
        "--json",
    ];
    assert_eq!(calls[0], args);
    assert_eq!(calls[1][3], created.branch);
    assert_eq!(created.branch.len(), "clawban/task-1-ab12".len());
    assert!(created.branch.starts_with("clawban/task-1-"));

    machine.say(|says| says.rm = Output::failed(1, "Clone has dependent forks; pass --keep-forks"));
    let (worktrees, runner) = machine.worktrees();
    let clone = Target {
        kind: WorktreeKind::Clove,
        ..target(&machine, &clone, Policy::LocalOnly)
    };
    let options = RemoveOptions::default();
    let result = worktrees.remove(&clone, options, Confirmed::by_user(clone.path));
    assert!(
        matches!(result, Err(WorktreeError::Forked(_))),
        "{result:?}"
    );
    let path = clone.path.to_str().unwrap();
    assert_eq!(
        changes(&runner),
        [["-C", repo, "rm", "--no-teardown", "--", path]]
    );
}

#[test]
fn git_is_used_when_clove_is_missing() {
    let machine = Machine::new();
    let runner = Arc::new(FakeRunner::new(|call| match call.tool {
        Tool::Clove => Err(ProcessError::NotInstalled(Tool::Clove)),
        _ => Ok(Output::ok("")),
    }));
    let new = NewWorktree {
        repo: &machine.repo,
        branch: "feat/x",
        base: "main",
        use_clove: true,
        approve_clove_steps: false,
    };
    let worktrees = Worktrees::new(runner.clone(), "/Users/alice");
    let created = worktrees.create(&new).unwrap();
    assert_eq!(created.kind, WorktreeKind::Git);
    assert_eq!(
        created.path,
        machine.repo.with_file_name("app.worktrees").join("feat-x")
    );

    let calls = runner.calls().len();
    for (branch, base) in [("--exec=evil", "main"), ("feat/y", "a..b")] {
        let result = worktrees.create(&NewWorktree {
            branch,
            base,
            ..new
        });
        assert!(matches!(result, Err(WorktreeError::BadRef(_))));
    }
    assert_eq!(runner.calls().len(), calls);
}

/// The real git, with all the time it needs, and an `lsof` that says what a test wants: the real one reads every open file
/// of the machine, which takes as long as it takes.
struct RealGit {
    git: SystemRunner,
    open: Mutex<String>,
    /// What `gh pr list` says. `None` when it can't be asked.
    prs: Mutex<Option<String>>,
    /// Sees every call first, and may answer it.
    before: Mutex<Option<Before>>,
}

type Before = Box<dyn FnMut(&Invocation) -> Option<Output> + Send>;

impl ProcessRunner for RealGit {
    fn run(&self, invocation: &Invocation) -> Result<Output, ProcessError> {
        let mut before = self.before.lock().unwrap();
        if let Some(answer) = before.as_mut().and_then(|before| before(invocation)) {
            return Ok(answer);
        }
        match invocation.tool {
            Tool::Gh => match &*self.prs.lock().unwrap() {
                Some(prs) => Ok(Output::ok(prs.clone())),
                None => Ok(Output::failed(1, "not signed in")),
            },
            Tool::Git => self.git.run(&invocation.clone().timeout(PATIENT)),
            Tool::Lsof => Ok(Output::ok(self.open.lock().unwrap().clone())),
            other => Err(ProcessError::NotInstalled(other)),
        }
    }
}

/// A repo with one pushed commit, made by the real git.
struct RealRepo {
    machine: Machine,
    runner: Arc<RealGit>,
}

impl RealRepo {
    fn new() -> Self {
        let machine = Machine::new();
        let real = Self {
            machine,
            runner: Arc::new(RealGit {
                git: SystemRunner::new(),
                open: Mutex::default(),
                prs: Mutex::default(),
                before: Mutex::default(),
            }),
        };
        let repo = real.machine.repo.clone();
        let remote = real.machine.folder("remote.git");
        real.git(&remote, &["init", "-q", "--bare"]);
        real.git(&repo, &["init", "-q", "-b", "main"]);
        real.commit(&repo, "README.md");
        real.git(
            &repo,
            &["remote", "add", "origin", remote.to_str().unwrap()],
        );
        real.git(&repo, &["push", "-q", "origin", "main"]);
        real
    }

    fn git(&self, folder: &Path, args: &[&str]) {
        let config = [
            "user.name=Alice",
            "user.email=alice@example.com",
            "commit.gpgsign=false",
        ];
        let config = config.iter().flat_map(|setting| ["-c", setting]);
        let args = config
            .chain(["-C", folder.to_str().unwrap()])
            .chain(args.iter().copied());
        let output = self.runner.run(&Invocation::new(Tool::Git, args)).unwrap();
        assert!(output.is_success(), "{}", output.stderr_text());
    }

    fn commit(&self, folder: &Path, file: &str) {
        fs::write(folder.join(file), "hello\n").unwrap();
        self.git(folder, &["add", file]);
        self.git(folder, &["commit", "-q", "-m", file]);
    }

    fn worktrees(&self) -> Worktrees {
        Worktrees::new(self.runner.clone(), "/Users/alice")
    }

    fn create(&self, branch: &str) -> Created {
        let new = NewWorktree {
            repo: &self.machine.repo,
            branch,
            base: "main",
            use_clove: false,
            approve_clove_steps: false,
        };
        self.worktrees().create(&new).unwrap()
    }

    fn remove(&self, path: &Path) -> Result<(), WorktreeError> {
        let target = target(&self.machine, path, Policy::LocalOnly);
        let options = RemoveOptions::default();
        self.worktrees()
            .remove(&target, options, Confirmed::by_user(path))
    }

    /// The one pull request there is, merged with the commit `path` is at.
    fn merged(&self, path: &Path) -> [PrDetails; 1] {
        let known = [pr(1, "feat/x", PrState::Merged, &self.head(path))];
        *self.runner.prs.lock().unwrap() = Some(on_github(&known));
        known
    }
}

/// `cargo test -p clawban-integrations the_real_lsof -- --ignored`
#[test]
#[ignore = "reads every open file of this Mac within the app's own limit, which a busy one can exceed"]
fn the_real_lsof_sees_what_this_test_has_open() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().canonicalize().unwrap().join("held.txt");
    let _held = File::create(&path).unwrap();
    let all = occupants::all(&SystemRunner::new()).unwrap();
    let ours = |by: &occupants::Occupant| by.pid as u32 == std::process::id() && by.path == path;
    assert!(all.iter().any(ours));
}

#[test]
fn real_git_makes_worktrees_and_keeps_those_with_work_in_them() {
    let real = RealRepo::new();
    let created = real.create("clawban/wt-test");
    assert_eq!(
        (created.kind, created.branch.as_str()),
        (WorktreeKind::Git, "clawban/wt-test")
    );
    let path = &created.path;
    assert!(path.join("README.md").exists());
    assert_ne!(
        real.create("clawban/wt-test").branch,
        created.branch,
        "the name is taken"
    );
    let main = real.worktrees().main_repo(path, WorktreeKind::Git);
    assert_eq!(main.as_ref(), Some(&real.machine.repo));
    assert_eq!(
        real.worktrees()
            .main_repo(&real.machine.repo, WorktreeKind::Git),
        None
    );

    // Uncommitted.
    fs::write(path.join("notes.txt"), "work\n").unwrap();
    assert_eq!(real.remove(path), Err(WorktreeError::Dirty(path.clone())));

    // Committed but not pushed.
    real.commit(path, "notes.txt");
    let why = unsafe_because(real.remove(path));
    assert_eq!(why, [Violation::Unpushed { count: 1 }]);
    real.git(path, &["push", "-q", "origin", "HEAD"]);

    // Open in a program.
    *real.runner.open.lock().unwrap() = open(777, "vim", &path.join("README.md"));
    let why = unsafe_because(real.remove(path));
    assert!(matches!(&why[..], [Violation::Occupied(by)] if by.pid == 777));
    real.runner.open.lock().unwrap().clear();

    // Through a link, although the link is where worktrees go.
    let link = path.with_file_name("link");
    symlink(path, &link).unwrap();
    assert_eq!(unsafe_because(real.remove(&link)), [Violation::Link]);

    assert!(path.join("notes.txt").exists());
    real.remove(path).unwrap();
    assert!(!path.exists());

    let dirty = real.create("clawban/given-up").path;
    fs::write(dirty.join("notes.txt"), "work\n").unwrap();
    assert_eq!(
        real.remove(&dirty),
        Err(WorktreeError::Dirty(dirty.clone()))
    );
    assert!(dirty.join("notes.txt").exists());
}

#[test]
fn nothing_is_removed_without_a_confirmation_for_that_path() {
    let machine = Machine::new();
    let (one, other) = (
        machine.folder("app.worktrees/a"),
        machine.folder("app.worktrees/b"),
    );
    let (worktrees, runner) = machine.worktrees();
    let result = worktrees.remove(
        &target(&machine, &one, Policy::LocalOnly),
        RemoveOptions::default(),
        Confirmed::by_user(other),
    );
    assert_eq!(result, Err(WorktreeError::NotConfirmed(one)));
    assert!(runner.calls().is_empty());
}

#[test]
fn a_squashed_pull_request_covers_its_commits() {
    let machine = Machine::new();
    let path = machine.folder("app.clove/x");
    fs::write(path.join("README.md"), "hello").unwrap();
    // The branch is deleted, so no remote has the commits.
    machine.say(|says| (says.ahead, says.nowhere) = (None, 3));
    let known = [pr(42, "feat/x", PrState::Merged, HEAD)];
    machine.say(|says| says.prs = on_github(&known));
    let target = Target {
        known_prs: &known,
        ..target(&machine, &path, Policy::Merged)
    };
    let report = machine.worktrees().0.check(&target);
    assert!(report.is_safe(), "{}", report.reasons());
    assert_eq!(report.pr.unwrap().state, "MERGED");
}

#[test]
fn a_pull_request_has_to_be_merged_with_the_same_commit() {
    let machine = Machine::new();
    let path = machine.folder("app.worktrees/x");
    let (other, url) = ("1".repeat(40), "https://github.com/o/r/pull/10");
    let merged = r#""mergedAt":"2026-12-20T18:00:00Z""#;
    let violations = |prs: String| {
        machine.say(|says| says.prs = prs);
        let target = target(&machine, &path, Policy::Merged);
        machine.worktrees().0.check(&target).violations
    };
    let own = r#""headRepository":{"name":"r"},"headRepositoryOwner":{"login":"o"}"#;
    let one = |state: &str, head: &str, merged: &str| {
        format!(r#"{{"state":"{state}","headRefOid":"{head}",{merged},"url":"{url}",{own}}}"#)
    };

    let closed = violations(format!("[{}]", one("CLOSED", HEAD, r#""mergedAt":null"#)));
    assert_eq!(
        closed,
        [Violation::ClosedUnmerged {
            url: Some(url.to_owned())
        }]
    );
    let mismatch = violations(format!("[{}]", one("MERGED", &other, merged)));
    let expected = Violation::OtherHead {
        worktree: HEAD.to_owned(),
        merged: other.clone(),
    };
    assert_eq!(mismatch, [expected]);
    let two = [
        one("CLOSED", &other, r#""mergedAt":null"#),
        one("MERGED", HEAD, merged),
    ];
    let many = Violation::ManyPrs {
        count: 2,
        branch: "feat/x".to_owned(),
    };
    assert_eq!(violations(format!("[{}]", two.join(","))), [many]);
    let none = Violation::NoPr {
        branch: "feat/x".to_owned(),
    };
    assert_eq!(violations("[]".to_owned()), [none]);
    assert!(matches!(
        violations("{not-json".to_owned())[..],
        [Violation::PrUnknown(_)]
    ));
}

#[test]
fn uncommitted_and_unpushed_work_is_counted() {
    let machine = Machine::new();
    let path = machine.folder("app.worktrees/x");
    machine.say(|says| {
        says.status = " M Sources/A.swift\n?? nested/new.txt\n".to_owned();
        says.ahead = Some(2);
    });
    let (worktrees, runner) = machine.worktrees();
    let report = worktrees.check(&target(&machine, &path, Policy::LocalOnly));
    let expected = [
        Violation::Uncommitted { count: 2 },
        Violation::Unpushed { count: 2 },
    ];
    assert_eq!(report.violations, expected);
    assert_eq!(
        report.reasons(),
        "2 uncommitted changes; 2 unpushed commits"
    );
    let mut calls = runner.calls().into_iter().map(|call| call.args_text());
    assert!(calls.any(|args| args.ends_with(&["--untracked-files=all".to_owned()])));
}

#[test]
fn a_program_in_the_worktree_keeps_it() {
    let machine = Machine::new();
    let path = machine.folder("app.clove/wt");
    let (sibling, nested) = (
        machine.folder("app.clove/wt-other"),
        machine.folder("app.clove/wt/a/b"),
    );
    let violations = |lsof: Option<String>| {
        machine.say(|says| says.lsof = lsof);
        let target = target(&machine, &path, Policy::LocalOnly);
        machine.worktrees().0.check(&target).violations
    };
    let elsewhere = open(101, "Finder", &path) + &open(202, "zsh", &sibling);
    assert_eq!(violations(Some(elsewhere)), []);
    let zsh = Occupant {
        pid: 303,
        command: "zsh".to_owned(),
        path: nested.clone(),
    };
    let found = violations(Some(open(303, "zsh", &nested)));
    assert_eq!(found, [Violation::Occupied(zsh)]);
    // Not knowing is no reason to go on.
    assert!(matches!(
        violations(None)[..],
        [Violation::OccupantsUnknown(_)]
    ));
}

#[test]
fn nothing_gets_past_where_it_is_and_who_is_in_it() {
    let machine = Machine::new();
    let path = machine.folder("app.worktrees/a");
    let refusals = |path: &Path| {
        let (worktrees, runner) = machine.worktrees();
        let target = target(&machine, path, Policy::LocalOnly);
        let options = RemoveOptions::default();
        let why = unsafe_because(worktrees.remove(&target, options, Confirmed::by_user(path)));
        assert_eq!(changes(&runner), Vec::<Vec<String>>::new());
        why
    };
    assert!(refusals(&machine.repo).contains(&Violation::MainRepo));

    let listing = listed(&machine.repo, HEAD, "main") + listed(&path, HEAD, "feat/x").trim_end();
    machine.say(|says| says.list = listing + "\nlocked keeping for release\n");
    assert_eq!(
        refusals(&path),
        [Violation::Locked("keeping for release".to_owned())]
    );
    machine.say(|says| says.list = String::new());

    machine.say(|says| says.lsof = Some(open(777, "claude", &path)));
    assert!(matches!(refusals(&path)[..], [Violation::Occupied(_)]));
    machine.say(|says| says.lsof = Some(String::new()));

    // Outside, and a link that leads there from where worktrees go.
    let outside = machine.folder("elsewhere/wt");
    assert_eq!(refusals(&outside), [Violation::OutsideManagedRoot]);
    let link = machine.folder("app.clove").join("escape");
    symlink(&outside, &link).unwrap();
    assert_eq!(
        refusals(&link),
        [Violation::Link, Violation::OutsideManagedRoot]
    );
    let missing = path.with_file_name("missing");
    assert_eq!(
        refusals(&missing),
        [Violation::Unresolvable(missing.clone())]
    );

    let claude = machine.folder("app/.claude/worktrees/agent-1");
    let report = machine
        .worktrees()
        .0
        .check(&target(&machine, &claude, Policy::LocalOnly));
    assert!(report.is_safe(), "{}", report.reasons());
}

#[test]
fn a_file_changed_after_the_merge_keeps_it() {
    let machine = Machine::new();
    let path = machine.folder("app.clove/x");
    machine.folder("app.clove/x/Sources");
    let changed = |file: &Path, at: i64| {
        let file = File::options()
            .create(true)
            .append(true)
            .open(file)
            .unwrap();
        let at = UNIX_EPOCH + Duration::from_secs(at.try_into().unwrap());
        file.set_times(FileTimes::new().set_modified(at)).unwrap();
    };
    let source = path.join("Sources/Model.swift");
    changed(&source, 1_000_000);
    changed(&path.join(".DS_Store"), 3_000_000);
    let folders = [&path, &path.join("Sources")];
    let mut merged = pr(55, "feat/x", PrState::Merged, HEAD);
    merged.merged_at = Some(Timestamp::from_unix(2_000_000));
    let known = [merged];
    machine.say(|says| says.prs = on_github(&known));
    let violations = || {
        // Making the files changed the folders just now.
        for folder in folders {
            let at = UNIX_EPOCH + Duration::from_secs(1_000_000);
            let times = FileTimes::new().set_modified(at);
            File::open(folder).unwrap().set_times(times).unwrap();
        }
        let target = Target {
            known_prs: &known,
            ..target(&machine, &path, Policy::Merged)
        };
        machine.worktrees().0.check(&target).violations
    };
    assert_eq!(violations(), []);
    changed(&source, 3_000_000);
    let file = "Sources/Model.swift".to_owned();
    assert_eq!(violations(), [Violation::ChangedAfterMerge { file }]);
}

#[test]
fn a_sweep_takes_only_what_is_merged_and_still_free() {
    let machine = Machine::new();
    let merged = machine.folder("app.clove/feat-merged");
    let untracked = machine.folder("app.clove/t3-untracked");
    // Clove doesn't list this one, but it's there.
    fs::write(untracked.join(".git"), "gitdir: .").unwrap();
    let closed = machine.folder("app.worktrees/feat-closed");
    let dirty = machine.folder("app.worktrees/feat-dirty");
    let heads: Vec<String> = (1..=4).map(|n| n.to_string().repeat(40)).collect();
    let listing = listed(&machine.repo, HEAD, "main")
        + &listed(&closed, &heads[2], "feat/closed")
        + &listed(&dirty, &heads[3], "feat/dirty");
    let clones = format!(
        r#"[{{"path":"{}","branch":"feat/merged"}}]"#,
        merged.display()
    );
    machine.say(|says| (says.list, says.clones) = (listing, clones));
    let known = [
        pr(1, "feat/merged", PrState::Merged, &heads[0]),
        pr(2, "t3/untracked", PrState::Merged, &heads[1]),
        pr(3, "feat/closed", PrState::Closed, &heads[2]),
        pr(4, "feat/dirty", PrState::Merged, &heads[3]),
    ];
    machine.say(|says| says.prs = on_github(&known));

    let says = Arc::clone(&machine.says);
    let (own, both) = (heads.clone(), [merged.clone(), untracked.clone()]);
    let is_dirty = dirty.clone();
    let runner = Arc::new(FakeRunner::new(move |call| {
        let mut says = says.lock().unwrap().clone();
        let folder = call.args_text().get(1).cloned().unwrap_or_default();
        if folder == both[0].to_string_lossy() {
            (says.head, says.branch) = (own[0].clone(), "feat/merged".to_owned());
        } else if folder == both[1].to_string_lossy() {
            (says.head, says.branch) = (own[1].clone(), "t3/untracked".to_owned());
        } else if folder == is_dirty.to_string_lossy() {
            says.status = " M file.swift\n".to_owned();
        }
        Ok(says.answer(call))
    }));
    let worktrees = Worktrees::new(runner.clone(), "/Users/alice");
    let tracked = [&merged, &closed, &dirty];
    let tracked =
        tracked.map(|path| (path.to_string_lossy().into_owned(), Some("Card".to_owned())));
    let found = worktrees.discover(&machine.repo, &tracked.into(), &known);

    let summary: Vec<_> = found
        .iter()
        .map(|c| {
            (
                &c.path,
                c.kind,
                c.is_tracked,
                c.is_removable(),
                c.is_preselected(),
            )
        })
        .collect();
    let (clove, git) = (WorktreeKind::Clove, WorktreeKind::Git);
    let expected = [
        (&merged, clove, true, true, true),
        (&untracked, clove, false, true, false),
        (&closed, git, true, false, false),
        (&dirty, git, true, false, false),
    ];
    assert_eq!(summary, expected);
    let url = Some("https://github.com/o/r/pull/3".to_owned());
    assert_eq!(
        found[2].report.violations,
        [Violation::ClosedUnmerged { url }]
    );
    assert_eq!(found[0].bytes, Some(42 * 1024));
    assert_eq!(changes(&runner), Vec::<Vec<String>>::new());

    // Somebody went in after the list was made.
    machine.say(|says| says.lsof = Some(open(999, "zsh", &merged)));
    let sweep = || {
        let picked = vec![Confirmed::by_user(&merged)];
        worktrees.sweep(&machine.repo, &found, picked, false, &known)
    };
    let result = sweep();
    assert!(result.removed.is_empty());
    assert_eq!(result.skipped[0].reason, "Occupied by zsh (pid 999)");
    assert_eq!(changes(&runner), Vec::<Vec<String>>::new());

    machine.say(|says| says.lsof = Some(String::new()));
    let result = sweep();
    assert_eq!(
        (result.removed, result.freed_bytes),
        (vec![merged.clone()], 42 * 1024)
    );
    assert_eq!(changes(&runner).len(), 1);
}

#[test]
fn worktrees_are_checked_four_at_a_time_and_listed_in_order() {
    let machine = Machine::new();
    let mut listing = listed(&machine.repo, HEAD, "main");
    let mut paths = Vec::new();
    for n in 0..10 {
        let path = machine.folder(&format!("app.clove/wt-{n:02}"));
        // Two with the same name are told apart by their path.
        let branch = if n == 3 || n == 7 {
            "feat/shared".to_owned()
        } else {
            format!("feat/{n}")
        };
        listing += &listed(&path, HEAD, &branch);
        paths.push(path);
    }
    machine.say(|says| says.list = listing);
    let discover = |is_reversed: bool| {
        let says = Arc::clone(&machine.says);
        let peak = Arc::new(Mutex::new((0_usize, 0_usize)));
        let seen = Arc::clone(&peak);
        // The first four are only let go together, so there have to be four at once.
        let (four, started) = (Barrier::new(4), AtomicUsize::new(0));
        let runner = Arc::new(FakeRunner::new(move |call| {
            if call.tool == Tool::Du {
                {
                    let mut seen = seen.lock().unwrap();
                    seen.0 += 1;
                    seen.1 = seen.1.max(seen.0);
                }
                if started.fetch_add(1, Ordering::Relaxed) < 4 {
                    four.wait();
                }
                let path = &call.args_text()[1];
                let n: u64 = path[path.len() - 2..].parse().unwrap();
                let n = if is_reversed { 10 - n } else { n };
                std::thread::sleep(Duration::from_millis(5 + 3 * n));
                seen.lock().unwrap().0 -= 1;
            }
            Ok(says.lock().unwrap().answer(call))
        }));
        let tracked = paths[..4].iter();
        let tracked = tracked
            .map(|path| (path.to_string_lossy().into_owned(), None))
            .collect();
        let found = Worktrees::new(runner, "/Users/alice").discover(&machine.repo, &tracked, &[]);
        let peak = peak.lock().unwrap().1;
        assert_eq!(peak, 4, "at once");
        found.into_iter().map(|c| c.path).collect::<Vec<_>>()
    };
    let first = discover(false);
    assert_eq!(first, discover(true));
    assert_eq!(
        first.iter().collect::<BTreeSet<_>>(),
        paths.iter().collect()
    );
}
