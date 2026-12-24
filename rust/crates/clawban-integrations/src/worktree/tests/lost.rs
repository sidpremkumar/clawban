//! What git would delete with a worktree without a word: files it ignores, and the rest of a clone.

use std::os::unix::fs::PermissionsExt;

use super::*;

impl RealRepo {
    /// A repo that ignores what `rules` say, and a worktree of it on a pushed commit.
    pub(super) fn ignoring(rules: &str) -> (Self, PathBuf) {
        let real = Self::new();
        let repo = &real.machine.repo;
        fs::write(repo.join(".gitignore"), rules).unwrap();
        real.git(repo, &["add", ".gitignore"]);
        real.git(repo, &["commit", "-q", "-m", "rules"]);
        real.git(repo, &["push", "-q", "origin", "main"]);
        let path = real.create("feat/x").path;
        (real, path)
    }

    /// A clone with its own repository where Clove puts them, on the pushed branch `feat/x`.
    fn clone(&self) -> PathBuf {
        let folder = self.machine.folder("app.clove");
        let remote = self.machine.folder("remote.git");
        self.git(&folder, &["clone", "-q", remote.to_str().unwrap(), "x"]);
        let path = folder.join("x");
        self.git(&path, &["checkout", "-q", "-b", "feat/x", "origin/main"]);
        path
    }

    pub(super) fn violations(&self, path: &Path) -> Vec<Violation> {
        let target = target(&self.machine, path, Policy::LocalOnly);
        self.worktrees().check(&target).violations
    }

    /// The commit `folder` is at.
    pub(super) fn head(&self, folder: &Path) -> String {
        let run = Invocation::new(
            Tool::Git,
            ["-C", folder.to_str().unwrap(), "rev-parse", "HEAD"],
        );
        self.runner
            .run(&run)
            .unwrap()
            .stdout_text()
            .trim()
            .to_owned()
    }
}

fn write(folder: &Path, file: &str, text: &str) {
    let path = folder.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn only_here(files: &[&str], count: usize) -> Violation {
    Violation::IgnoredOnlyHere {
        files: files.iter().map(|file| (*file).to_owned()).collect(),
        count,
    }
}

#[test]
fn an_ignored_file_keeps_it_unless_the_project_has_the_same() {
    let (real, path) = RealRepo::ignoring(".env\n");
    let repo = real.machine.repo.clone();
    write(&path, ".env", "KEY=1\n");
    let error = real.remove(&path).unwrap_err();
    let words = "Ignored file not saved anywhere else: .env";
    assert!(error.to_string().ends_with(words), "{error}");
    assert_eq!(unsafe_because(Err(error)), [only_here(&[".env"], 1)]);

    // As long as the other, and something else in it.
    write(&repo, ".env", "KEY=2\n");
    assert_eq!(real.violations(&path), [only_here(&[".env"], 1)]);
    // The project's is a link to the one that would go.
    fs::remove_file(repo.join(".env")).unwrap();
    symlink(path.join(".env"), repo.join(".env")).unwrap();
    assert_eq!(real.violations(&path), [only_here(&[".env"], 1)]);
    fs::remove_file(repo.join(".env")).unwrap();

    // Changed files don't hide it.
    write(&path, "notes.txt", "work\n");
    let error = real.remove(&path).unwrap_err().to_string();
    let words = "1 uncommitted change; Ignored file not saved anywhere else: .env";
    assert!(error.ends_with(words), "{error}");
    fs::remove_file(path.join("notes.txt")).unwrap();

    write(&repo, ".env", "KEY=1\n");
    real.remove(&path).unwrap();
    assert!(!path.exists());
    assert!(repo.join(".env").exists());
}

#[test]
fn ignored_folders_are_looked_into() {
    let (real, path) = RealRepo::ignoring("data/\n*.log\n");
    write(&path, "data/a b", "1");
    write(&path, "data/deep/é.db", "2");
    write(&path, "data/same", "3");
    write(&path, "data/node_modules/x/index.js", "4");
    write(&path, "data/.DS_Store", "5");
    write(&path, "x.log", "6");
    write(&path, "y.log", "7");
    write(&real.machine.repo, "data/same", "3");
    let found = real.violations(&path);
    assert_eq!(
        found,
        [only_here(&["data/a b", "data/deep/é.db", "x.log"], 4)]
    );
    assert_eq!(
        found[0].summary(),
        "Ignored files not saved anywhere else: data/a b, data/deep/é.db, x.log and 1 more"
    );
    // One that can't be read may hold anything.
    let closed = path.join("data/deep");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let found = real.violations(&path);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    let unknown = "data/deep: Permission denied (os error 13).".to_owned();
    assert_eq!(
        found,
        [
            only_here(&["data/a b", "data/deep", "x.log"], 4),
            Violation::ContentUnknown(unknown)
        ]
    );
}

#[test]
fn what_can_be_made_again_keeps_nothing() {
    let folders = [
        "build",
        "target",
        "node_modules",
        ".build",
        "DerivedData",
        "dist",
        ".next",
        ".venv",
        "__pycache__",
    ];
    let rules = folders.join("/\n") + "/\n.DS_Store\n";
    let (real, path) = RealRepo::ignoring(&rules);
    for folder in folders {
        write(&path, &format!("{folder}/deep/made"), "1");
        write(&path, &format!("packages/{folder}/made"), "2");
    }
    write(&path, ".DS_Store", "3");
    assert_eq!(real.violations(&path), []);
    real.remove(&path).unwrap();
    assert!(!path.exists());
}

#[test]
fn a_build_folder_counts_when_it_is_tracked_or_not_ignored() {
    let (real, path) = RealRepo::ignoring("build/\n*.key\n");
    write(&path, "build/keep.txt", "tracked");
    real.git(&path, &["add", "-f", "build/keep.txt"]);
    real.git(&path, &["commit", "-q", "-m", "keep"]);
    real.git(&path, &["push", "-q", "origin", "HEAD"]);
    assert_eq!(real.violations(&path), []);
    write(&path, "build/own.txt", "1");
    write(&path, "dist/a.key", "2");
    let files = ["build/own.txt", "dist/a.key"];
    assert_eq!(real.violations(&path), [only_here(&files, 2)]);
    // A file with such a name is no folder.
    write(&path, "sub/build", "3");
    let count = Violation::Uncommitted { count: 1 };
    assert_eq!(real.violations(&path), [count, only_here(&files, 2)]);
}

#[test]
fn a_link_to_what_the_project_has_keeps_nothing() {
    let (real, path) = RealRepo::ignoring(".env\nnode_modules\nown\n");
    let repo = &real.machine.repo;
    write(repo, ".env", "KEY=1\n");
    write(repo, "node_modules/x", "1");
    symlink(repo.join(".env"), path.join(".env")).unwrap();
    symlink(repo.join("node_modules"), path.join("node_modules")).unwrap();
    assert_eq!(real.violations(&path), []);
    symlink("/nowhere", path.join("own")).unwrap();
    assert_eq!(real.violations(&path), [only_here(&["own"], 1)]);
    symlink("/nowhere", repo.join("own")).unwrap();
    assert_eq!(real.violations(&path), []);
}

#[test]
fn a_warning_of_git_keeps_it() {
    let (real, path) = RealRepo::ignoring("");
    let closed = path.join("closed");
    fs::create_dir(&closed).unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let found = real.violations(&path);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        matches!(&found[..], [Violation::UncommittedUnknown(why), Violation::ContentUnknown(_)] if why.contains("closed")),
        "{found:?}"
    );
    assert_eq!(real.violations(&path), []);
}

#[test]
fn a_clone_stays_for_a_stash() {
    let real = RealRepo::new();
    let path = real.clone();
    assert_eq!(real.violations(&path), []);
    write(&path, "README.md", "changed\n");
    real.git(&path, &["stash", "push", "-q"]);
    let found = real.violations(&path);
    assert_eq!(found, [Violation::Stashed { count: 1 }]);
    assert_eq!(found[0].summary(), "1 stash in this clone");

    // A worktree of git's has its stashes in the project's folder, where they stay.
    let worktree = real.create("feat/y").path;
    write(&worktree, "README.md", "changed\n");
    real.git(&worktree, &["stash", "push", "-q"]);
    real.git(&worktree, &["branch", "spike"]);
    real.remove(&worktree).unwrap();
    assert!(!worktree.exists());
}

#[test]
fn a_clone_stays_for_commits_that_are_on_no_remote() {
    let real = RealRepo::new();
    let path = real.clone();
    real.git(&path, &["checkout", "-q", "-b", "spike"]);
    real.commit(&path, "a.txt");
    real.commit(&path, "b.txt");
    real.git(&path, &["checkout", "-q", "feat/x"]);
    let elsewhere = |count, branch: &str| Violation::UnpushedElsewhere {
        count,
        branches: vec![branch.to_owned()],
        of: 1,
    };
    let found = real.violations(&path);
    assert_eq!(found, [elsewhere(2, "spike")]);
    assert_eq!(found[0].summary(), "2 unpushed commits on spike");
    real.git(&path, &["push", "-q", "origin", "spike"]);
    assert_eq!(real.violations(&path), []);

    // Nothing is ahead of a branch that is itself only here.
    real.git(&path, &["checkout", "-q", "-b", "base", "origin/main"]);
    real.commit(&path, "c.txt");
    real.git(&path, &["checkout", "-q", "--track", "-b", "top", "base"]);
    assert_eq!(real.violations(&path), [elsewhere(1, "base")]);
    real.git(&path, &["push", "-q", "origin", "base"]);

    // On no branch at all. It's said once.
    real.git(&path, &["checkout", "-q", "--detach"]);
    assert_eq!(real.violations(&path), []);
    real.commit(&path, "d.txt");
    assert_eq!(real.violations(&path), [Violation::Unpushed { count: 1 }]);
}

#[test]
fn a_merged_pull_request_covers_its_own_branch_of_a_clone_only() {
    let real = RealRepo::new();
    let path = real.clone();
    real.commit(&path, "a.txt");
    let known = real.merged(&path);
    let violations = || {
        let target = Target {
            known_prs: &known,
            ..target(&real.machine, &path, Policy::Merged)
        };
        real.worktrees().check(&target).violations
    };
    assert_eq!(violations(), []);
    real.git(&path, &["checkout", "-q", "-b", "spike"]);
    real.commit(&path, "b.txt");
    real.git(&path, &["checkout", "-q", "feat/x"]);
    let expected = Violation::UnpushedElsewhere {
        count: 1,
        branches: vec!["spike".to_owned()],
        of: 1,
    };
    assert_eq!(violations(), [expected]);
}

#[test]
fn a_clone_that_cannot_be_looked_through_stays() {
    let machine = Machine::new();
    let path = machine.folder("app.clove/x");
    let common = path.join(".git");
    fs::create_dir(&common).unwrap();
    for failing in ["--git-common-dir", "stash", "--branches", "none"] {
        for warns in [false, true] {
            let says = Arc::clone(&machine.says);
            let common = common.clone();
            let runner = Arc::new(FakeRunner::new(move |call| {
                let has = |word: &str| call.args_text().iter().any(|arg| arg == word);
                Ok(match (has(failing), warns) {
                    (true, false) => Output::failed(128, "fatal: broken"),
                    (true, true) => Output {
                        stderr: b"warning: broken\n".to_vec(),
                        ..Output::ok("")
                    },
                    _ if has("--git-common-dir") => Output::ok(format!("{}\n", common.display())),
                    _ if has("stash") || has("--branches") => Output::ok(""),
                    _ => says.lock().unwrap().answer(call),
                })
            }));
            let worktrees = Worktrees::new(runner, "/Users/alice");
            let target = target(&machine, &path, Policy::LocalOnly);
            let found = worktrees.check(&target).violations;
            match failing {
                "none" => assert_eq!(found, []),
                _ => assert!(
                    matches!(&found[..], [Violation::CloneUnknown(why)] if why.contains("broken")),
                    "{failing}: {found:?}"
                ),
            }
        }
    }
}

#[test]
fn a_clone_without_a_commit_is_looked_through_too() {
    let real = RealRepo::new();
    let path = real.clone();
    real.commit(&path, "a.txt");
    real.git(&path, &["checkout", "-q", "--orphan", "new"]);
    real.git(&path, &["rm", "-r", "-q", "-f", "."]);
    let found = real.violations(&path);
    let expected = Violation::UnpushedElsewhere {
        count: 1,
        branches: vec!["feat/x".to_owned()],
        of: 1,
    };
    assert_eq!(found, [expected]);
}

#[test]
fn a_merged_worktree_with_nothing_else_in_it_goes() {
    let (real, path) = RealRepo::ignoring(".env\nbuild/\n");
    real.commit(&path, "a.txt");
    write(&path, ".env", "KEY=1\n");
    write(&path, "build/made", "1");
    let known = real.merged(&path);
    let worktrees = real.worktrees();
    let sweep = || {
        let tracked = [(path.to_string_lossy().into_owned(), None)];
        let found = worktrees.discover(&real.machine.repo, &tracked.into(), &known);
        let picked = vec![Confirmed::by_user(&path)];
        worktrees.sweep(&real.machine.repo, &found, picked, false, &known)
    };
    let result = sweep();
    assert_eq!(
        result.skipped[0].reason,
        "Ignored file not saved anywhere else: .env"
    );
    assert!(path.exists());
    write(&real.machine.repo, ".env", "KEY=1\n");
    assert_eq!(sweep().removed, std::slice::from_ref(&path));
    assert!(!path.exists());
}
