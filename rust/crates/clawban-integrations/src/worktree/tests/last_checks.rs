//! Work half done, hidden files, repositories inside, forks' pull requests, folders that change places, and what of a clone
//! the project has too.

use super::*;

fn first_word(call: &Invocation, word: &str) -> bool {
    call.args_text().get(2).is_some_and(|first| first == word)
}

impl RealRepo {
    /// Runs git and doesn't mind when it stops halfway.
    fn try_git(&self, folder: &Path, args: &[&str]) -> Output {
        let who = [
            "-c",
            "user.name=Alice",
            "-c",
            "user.email=alice@example.com",
        ];
        let args = who
            .into_iter()
            .chain(["-C", folder.to_str().unwrap()])
            .chain(args.iter().copied());
        self.runner.run(&Invocation::new(Tool::Git, args)).unwrap()
    }

    fn before(&self, before: impl FnMut(&Invocation) -> Option<Output> + Send + 'static) {
        *self.runner.before.lock().unwrap() = Some(Box::new(before));
    }

    /// A file with other text on the branch `other` than on `feat/x`, both pushed. The worktree is on `feat/x`.
    fn in_conflict(&self) -> PathBuf {
        let path = self.create("feat/x").path;
        self.git(&path, &["checkout", "-q", "-b", "other"]);
        self.commit(&path, "a.txt");
        self.git(&path, &["checkout", "-q", "feat/x"]);
        fs::write(path.join("a.txt"), "different\n").unwrap();
        self.git(&path, &["add", "a.txt"]);
        self.git(&path, &["commit", "-q", "-m", "a"]);
        self.git(&path, &["push", "-q", "origin", "feat/x", "other"]);
        path
    }
}

/// Git's answer to `args` in `folder`, for a hook, which can't ask the runner it sits in.
fn git_aside(folder: &Path, args: &[&str]) {
    let args = ["-C", folder.to_str().unwrap()]
        .into_iter()
        .chain(args.iter().copied());
    let run = Invocation::new(Tool::Git, args).timeout(PATIENT);
    assert!(SystemRunner::new().run(&run).unwrap().is_success());
}

#[test]
fn an_operation_under_way_keeps_it() {
    let real = RealRepo::new();
    let path = real.in_conflict();
    assert_eq!(real.violations(&path), []);
    let stops = [
        (&["rebase", "other"][..], "A rebase", "rebase"),
        (&["merge", "other"], "A merge", "merge"),
        (&["cherry-pick", "other"], "A cherry-pick", "cherry-pick"),
    ];
    for (start, what, tool) in stops {
        assert!(!real.try_git(&path, start).is_success(), "{what} conflicts");
        let found = real.violations(&path);
        assert!(found.contains(&Violation::UnderWay(what)), "{found:?}");
        real.git(&path, &[tool, "--abort"]);
        assert_eq!(real.violations(&path), [], "{what} is over");
    }

    // Nothing is changed by these, so nothing else would keep it.
    let git_dir = real.try_git(&path, &["rev-parse", "--absolute-git-dir"]);
    let git_dir = PathBuf::from(git_dir.stdout_text().trim());
    assert!(git_dir.ends_with(".git/worktrees/feat-x"), "its own");
    fs::write(git_dir.join("REVERT_HEAD"), real.head(&path)).unwrap();
    assert_eq!(real.violations(&path), [Violation::UnderWay("A revert")]);
    fs::remove_file(git_dir.join("REVERT_HEAD")).unwrap();

    real.git(&path, &["bisect", "start"]);
    let error = real.remove(&path).unwrap_err().to_string();
    assert!(error.ends_with(": A bisect is under way"), "{error}");
    real.git(&path, &["bisect", "reset"]);

    // Under way in the project, not here.
    real.git(&real.machine.repo, &["bisect", "start"]);
    real.remove(&path).unwrap();
    assert!(!path.exists());
}

#[test]
fn not_knowing_what_is_under_way_keeps_it() {
    let real = RealRepo::new();
    let path = real.create("feat/x").path;
    for answer in [
        Output::failed(128, "fatal: broken"),
        Output::ok("/nowhere/at/all\n"),
        Output::ok(""),
    ] {
        real.before(move |call| {
            let is_asked = call.args_text().iter().any(|arg| arg == "--git-dir");
            is_asked.then(|| answer.clone())
        });
        let found = unsafe_because(real.remove(&path));
        assert!(
            matches!(&found[..], [Violation::UnderWayUnknown(_)]),
            "{found:?}"
        );
    }
    assert!(path.exists());
}

#[test]
fn a_file_git_does_not_look_at_keeps_it() {
    let real = RealRepo::new();
    let path = real.create("feat/x").path;
    for (hide, show) in [
        ("--assume-unchanged", "--no-assume-unchanged"),
        ("--skip-worktree", "--no-skip-worktree"),
    ] {
        real.git(&path, &["update-index", hide, "README.md"]);
        fs::write(path.join("README.md"), "work\n").unwrap();
        let hidden = Violation::Hidden {
            files: vec!["README.md".to_owned()],
            count: 1,
        };
        let error = real.remove(&path).unwrap_err();
        assert!(
            error
                .to_string()
                .ends_with(": Git was told not to look at README.md"),
            "{error}"
        );
        assert_eq!(unsafe_because(Err(error)), [hidden]);
        real.git(&path, &["update-index", show, "README.md"]);
        real.git(&path, &["checkout", "-q", "README.md"]);
        assert_eq!(real.violations(&path), []);
    }

    real.before(|call| first_word(call, "ls-files").then(|| Output::failed(128, "broken")));
    let unknown = Violation::ContentUnknown("broken".to_owned());
    assert_eq!(real.violations(&path), [unknown]);
    real.before(|call| first_word(call, "ls-files").then(|| Output::ok("nonsense\0")));
    let found = real.violations(&path);
    assert!(matches!(&found[..], [Violation::ContentUnknown(_)]));
}

#[test]
fn a_submodule_keeps_it() {
    let real = RealRepo::new();
    let path = real.create("feat/x").path;
    let remote = real.machine.folder("remote.git");
    let add = ["submodule", "add", "-q", remote.to_str().unwrap(), "libs/x"];
    let add = [&["-c", "protocol.file.allow=always"], &add[..]].concat();
    real.git(&path, &add);
    real.git(&path, &["commit", "-q", "-m", "lib"]);
    real.git(&path, &["push", "-q", "origin", "HEAD"]);
    let submodule = Violation::Submodules {
        folders: vec!["libs/x".to_owned()],
        count: 1,
    };
    let found = unsafe_because(real.remove(&path));
    assert_eq!(found, [submodule]);
    assert_eq!(found[0].summary(), "Submodule inside it: libs/x");
}

#[test]
fn a_repository_or_worktree_inside_keeps_it() {
    let (real, path) = RealRepo::ignoring("build/\nnotes/\n");
    // Where nothing else is looked for, since a build makes it again.
    let inner = path.join("build/deep/own");
    fs::create_dir_all(&inner).unwrap();
    real.git(&inner, &["init", "-q"]);
    let nested = |folders: &[&str]| Violation::Nested {
        folders: folders.iter().map(|folder| (*folder).to_owned()).collect(),
        count: folders.len(),
    };
    let found = unsafe_because(real.remove(&path));
    assert_eq!(found, [nested(&["build/deep/own"])]);
    assert_eq!(
        found[0].summary(),
        "Another repository inside it: build/deep/own"
    );

    // A worktree has a file called `.git`.
    let other = path.join("build/other");
    let add = ["worktree", "add", "-q", "--detach", other.to_str().unwrap()];
    real.git(&real.machine.repo, &add);
    assert!(other.join(".git").is_file());
    let both = nested(&["build/deep/own", "build/other"]);
    assert_eq!(real.violations(&path), [both]);

    fs::remove_dir_all(path.join("build")).unwrap();
    // A link leads elsewhere, and what is there stays.
    symlink(&real.machine.repo, path.join("build")).unwrap();
    let found = real.violations(&path);
    assert!(!found.iter().any(|v| matches!(v, Violation::Nested { .. })));
    fs::remove_file(path.join("build")).unwrap();
    real.remove(&path).unwrap();
    assert!(!path.exists());
}

#[test]
fn only_a_pull_request_of_the_project_itself_counts() {
    let real = RealRepo::new();
    let path = real.create("feat/x").path;
    real.commit(&path, "a.txt");
    let known = real.merged(&path);
    let own = on_github(&known);
    let violations = |prs: &str, known: &[PrDetails]| {
        *real.runner.prs.lock().unwrap() = Some(prs.to_owned());
        let target = Target {
            known_prs: known,
            ..target(&real.machine, &path, Policy::Merged)
        };
        real.worktrees().check(&target).violations
    };
    let foreign = |from: Option<&str>| Violation::ForeignPr {
        branch: "feat/x".to_owned(),
        from: from.map(str::to_owned),
    };
    let unpushed = Violation::Unpushed { count: 1 };
    let owner = r#""headRepositoryOwner":{"login":"o"}"#;
    let name = r#""headRepository":{"name":"r"}"#;
    let mallorys = own.replace(owner, r#""headRepositoryOwner":{"login":"mallory"}"#);
    let renamed = own.replace(name, r#""headRepository":{"name":"r2"}"#);
    let deleted = own.replace(name, r#""headRepository":null"#);
    let unsaid = own.replace(&format!(",{owner}"), "");
    let no_address = own.replace("https://github.com/o/r/pull/1", "");
    // Whether a card knows it or GitHub is asked for the first time.
    for known in [&known[..], &[]] {
        assert_eq!(violations(&own, known), []);
        for (prs, from) in [
            (&mallorys, Some("mallory/r")),
            (&renamed, Some("o/r2")),
            (&deleted, None),
            (&unsaid, None),
        ] {
            let found = violations(prs, known);
            assert_eq!(found, [foreign(from), unpushed.clone()], "{prs}");
        }
    }
    let found = violations(&no_address, &[]);
    assert_eq!(found, [foreign(Some("o/r")), unpushed.clone()]);
    assert_eq!(
        foreign(Some("mallory/r")).summary(),
        "PR for feat/x is from another repository (mallory/r)"
    );

    // A fork's next to the project's own doesn't matter, and is never taken for it.
    let mallorys = mallorys.replace("/pull/1", "/pull/2");
    let two = |one: &str, other: &str| {
        format!(
            "[{},{}]",
            &one[1..one.len() - 1],
            &other[1..other.len() - 1]
        )
    };
    assert_eq!(violations(&two(&mallorys, &own), &[]), []);
    let open = own.replace("MERGED", "OPEN");
    let state = "OPEN".to_owned();
    let found = violations(&two(&mallorys, &open), &[]);
    assert_eq!(found, [Violation::NotMerged { state }, unpushed.clone()]);

    // One of another repository than the project's that a card knows.
    let elsewhere = own.replace("o/r/pull/1", "o/r/pull/7");
    let none = Violation::NoPr {
        branch: "feat/x".to_owned(),
    };
    assert_eq!(violations(&elsewhere, &known), [none, unpushed.clone()]);

    // GitHub can't be asked, although a card knows of the merge.
    *real.runner.prs.lock().unwrap() = None;
    let target = Target {
        known_prs: &known,
        ..target(&real.machine, &path, Policy::Merged)
    };
    let options = RemoveOptions::default();
    let result = real
        .worktrees()
        .remove(&target, options, Confirmed::by_user(&path));
    let unknown = Violation::PrUnknown("not signed in".to_owned());
    assert_eq!(unsafe_because(result), [unknown, unpushed]);
    assert!(path.exists());
}

/// Swaps the link `folder` for one to `to` once the checks are under way.
fn swaps(real: &RealRepo, folder: PathBuf, to: PathBuf) {
    let mut is_done = false;
    real.before(move |call| {
        if call.tool == Tool::Lsof && !std::mem::replace(&mut is_done, true) {
            fs::remove_file(&folder).unwrap();
            symlink(&to, &folder).unwrap();
        }
        None
    });
}

#[test]
fn a_folder_that_changes_places_during_the_checks_stays() {
    let real = RealRepo::new();
    let made = real.create("feat/x").path;
    let worktrees = made.parent().unwrap().to_owned();
    // Folders are where they were, by way of links. Git is told, or it would miss the worktree.
    let (kept, other) = (real.machine.folder("disk"), real.machine.folder("other"));
    let path = kept.join("feat-x");
    let repo = real.machine.repo.clone();
    let to = path.to_str().unwrap();
    real.git(&repo, &["worktree", "move", made.to_str().unwrap(), to]);
    fs::remove_dir(&worktrees).unwrap();
    symlink(&kept, &worktrees).unwrap();
    fs::create_dir(other.join("feat-x")).unwrap();
    assert_eq!(real.violations(&made), []);

    swaps(&real, worktrees.clone(), other.clone());
    let error = real.remove(&made).unwrap_err();
    let words = "Another folder took its place meanwhile";
    assert!(error.to_string().contains(words), "{error}");
    assert_eq!(unsafe_because(Err(error)), [Violation::Moved(made.clone())]);
    assert!(path.exists() && other.join("feat-x").exists());

    // The project, by a link next to it that is another project a moment later.
    fs::remove_file(&worktrees).unwrap();
    symlink(&kept, &worktrees).unwrap();
    let link = repo.with_file_name("link");
    symlink(&repo, &link).unwrap();
    swaps(&real, link.clone(), other);
    let through_link = Target {
        repo: &link,
        ..target(&real.machine, &made, Policy::LocalOnly)
    };
    let remove = || {
        let options = RemoveOptions::default();
        real.worktrees()
            .remove(&through_link, options, Confirmed::by_user(&made))
    };
    assert_eq!(unsafe_because(remove()), [Violation::Moved(link.clone())]);
    assert!(path.exists());

    // Gone altogether.
    fs::remove_file(&link).unwrap();
    symlink(&repo, &link).unwrap();
    swaps(&real, link.clone(), repo.with_file_name("nowhere"));
    assert_eq!(unsafe_because(remove()), [Violation::Moved(link)]);
    assert!(path.exists());
}

impl RealRepo {
    /// A clone that has whatever the project does, as Clove makes them, on the pushed branch `feat/x`.
    fn copy(&self) -> PathBuf {
        let path = self.machine.folder("app.clove").join("x");
        copy_folder(&self.machine.repo, &path);
        self.git(&path, &["checkout", "-q", "-b", "feat/x", "origin/main"]);
        path
    }

    fn stash(&self, folder: &Path, text: &str) {
        fs::write(folder.join("README.md"), text).unwrap();
        self.git(folder, &["stash", "push", "-q"]);
    }

    fn remove_clone(&self, path: &Path) -> Result<(), WorktreeError> {
        let target = Target {
            kind: WorktreeKind::Clove,
            ..target(&self.machine, path, Policy::LocalOnly)
        };
        let options = RemoveOptions::default();
        self.worktrees()
            .remove(&target, options, Confirmed::by_user(path))
    }
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy_folder(&entry.path(), &to),
            false => _ = fs::copy(entry.path(), to).unwrap(),
        }
    }
}

#[test]
fn a_stash_the_project_has_too_keeps_no_clone() {
    let real = RealRepo::new();
    let repo = real.machine.repo.clone();
    real.stash(&repo, "one\n");
    let path = real.copy();
    assert_eq!(real.violations(&path), []);
    real.stash(&path, "two\n");
    assert_eq!(real.violations(&path), [Violation::Stashed { count: 1 }]);
    real.git(&path, &["stash", "drop", "-q"]);
    assert_eq!(real.violations(&path), []);

    // Git still has the commit, and nothing leads to it.
    real.git(&repo, &["stash", "drop", "-q"]);
    assert_eq!(real.violations(&path), [Violation::Stashed { count: 1 }]);
}

#[test]
fn a_commit_the_project_can_reach_keeps_no_clone() {
    let real = RealRepo::new();
    let repo = real.machine.repo.clone();
    real.git(&repo, &["checkout", "-q", "-b", "spike"]);
    real.commit(&repo, "a.txt");
    real.commit(&repo, "b.txt");
    real.git(&repo, &["checkout", "-q", "main"]);
    let path = real.copy();
    assert_eq!(real.violations(&path), []);

    // One more on top is the only one that is lost, on that branch and also when it is checked out.
    real.git(&path, &["checkout", "-q", "spike"]);
    assert_eq!(real.violations(&path), []);
    real.commit(&path, "c.txt");
    assert_eq!(real.violations(&path), [Violation::Unpushed { count: 1 }]);
    real.git(&path, &["checkout", "-q", "feat/x"]);
    let lost = |count| Violation::UnpushedElsewhere {
        count,
        branches: vec!["spike".to_owned()],
        of: 1,
    };
    assert_eq!(real.violations(&path), [lost(1)]);
    real.git(&path, &["branch", "-q", "-f", "spike", "spike~1"]);
    assert_eq!(real.violations(&path), []);

    // A tag leads there as well. With no name left it doesn't count that git has them.
    real.git(&repo, &["tag", "kept", "spike"]);
    real.git(&repo, &["branch", "-q", "-D", "spike"]);
    assert_eq!(real.violations(&path), []);
    real.git(&repo, &["tag", "-d", "kept"]);
    assert_eq!(real.violations(&path), [lost(2)]);
}

#[test]
fn a_project_that_cannot_be_asked_keeps_the_clone() {
    let real = RealRepo::new();
    let repo = real.machine.repo.clone();
    real.stash(&repo, "one\n");
    real.git(&repo, &["branch", "spike"]);
    let path = real.copy();
    real.git(&path, &["checkout", "-q", "spike"]);
    real.commit(&path, "a.txt");
    real.git(&path, &["checkout", "-q", "feat/x"]);
    let from = path.to_str().unwrap();
    real.git(&repo, &["fetch", "-q", from, "+spike:spike"]);
    assert_eq!(real.violations(&path), []);

    for asked in ["rev-parse", "stash", "cat-file", "rev-list"] {
        for answer in [
            Output::failed(128, "fatal: broken"),
            Output {
                stderr: b"warning: broken\n".to_vec(),
                ..Output::ok("")
            },
        ] {
            let project = repo.to_string_lossy().into_owned();
            real.before(move |call| {
                let is_project = call.args_text().get(1) == Some(&project);
                (is_project && first_word(call, asked)).then(|| answer.clone())
            });
            let found = unsafe_because(real.remove_clone(&path));
            assert!(
                matches!(&found[..], [Violation::CloneUnknown(why)] if why.contains("broken")),
                "{asked}: {found:?}"
            );
        }
    }
    assert!(path.exists());

    // Its repository is in the clone, so it would go too.
    *real.runner.before.lock().unwrap() = None;
    fs::rename(repo.join(".git"), repo.with_file_name("kept.git")).unwrap();
    symlink(path.join(".git"), repo.join(".git")).unwrap();
    let found = real.violations(&path);
    assert!(
        matches!(&found[..], [Violation::CloneUnknown(why)] if why.contains("inside it")),
        "{found:?}"
    );
}

/// Lets `change` happen in the project when it is asked `word` for the second time, which is right before the removal.
fn changes_at_last(
    real: &RealRepo,
    word: &'static str,
    change: impl Fn(&Path) -> Option<Output> + Send + 'static,
) {
    let repo = real.machine.repo.clone();
    let mut asked = 0;
    real.before(move |call| {
        assert!(!first_word(call, "rm"), "nothing is removed");
        let is_project = call.args_text().get(1).map(PathBuf::from) == Some(repo.clone());
        asked += usize::from(is_project && first_word(call, word));
        match is_project && first_word(call, word) && asked == 2 {
            true => change(&repo),
            false => None,
        }
    });
}

#[test]
fn the_project_is_asked_again_right_before_a_clone_goes() {
    let real = RealRepo::new();
    let repo = real.machine.repo.clone();
    real.stash(&repo, "one\n");
    real.git(&repo, &["checkout", "-q", "-b", "spike"]);
    real.commit(&repo, "a.txt");
    real.git(&repo, &["checkout", "-q", "main"]);
    let path = real.copy();

    let gone = [Violation::GoneFromProject];
    changes_at_last(&real, "cat-file", |repo| {
        git_aside(repo, &["branch", "-q", "-m", "spike", "renamed"]);
        git_aside(repo, &["branch", "-q", "-D", "renamed"]);
        None
    });
    let error = real.remove_clone(&path).unwrap_err();
    let words = ": The project no longer has this clone's stashes or commits";
    assert!(error.to_string().ends_with(words), "{error}");
    assert_eq!(unsafe_because(Err(error)), gone);
    *real.runner.before.lock().unwrap() = None;
    real.git(&path, &["push", "-q", repo.to_str().unwrap(), "spike"]);

    changes_at_last(&real, "stash", |_| Some(Output::failed(128, "broken")));
    let unknown = Violation::CloneUnknown("broken".to_owned());
    assert_eq!(unsafe_because(real.remove_clone(&path)), [unknown]);
    changes_at_last(&real, "stash", |repo| {
        git_aside(repo, &["stash", "clear"]);
        None
    });
    assert_eq!(unsafe_because(real.remove_clone(&path)), gone);
    assert!(path.exists());
}

#[test]
fn a_clone_with_nothing_of_its_own_goes_without_force() {
    let real = RealRepo::new();
    real.stash(&real.machine.repo, "one\n");
    let path = real.copy();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&calls);
    real.before(move |call| {
        let is_removal = call.tool == Tool::Clove;
        is_removal.then(|| {
            seen.lock().unwrap().push(call.args_text());
            Output::ok("{}")
        })
    });
    real.remove_clone(&path).unwrap();
    let (repo, path) = (real.machine.repo.to_str().unwrap(), path.to_str().unwrap());
    let rm = ["-C", repo, "rm", "--no-teardown", "--", path];
    assert_eq!(*calls.lock().unwrap(), [rm]);
}

/// Git refuses to remove a worktree that something was written to after the checks. Clawban leaves it at that.
#[test]
fn when_git_refuses_the_worktree_stays() {
    let real = RealRepo::new();
    let path = real.create("feat/x").path;
    let late = path.join("late.txt");
    let seen = late.clone();
    real.before(move |call| {
        if first_word(call, "worktree") && call.args_text()[3] == "remove" {
            assert!(!call.args_text().iter().any(|arg| arg.contains("force")));
            fs::write(&seen, "work\n").unwrap();
        }
        None
    });
    let result = real.remove(&path);
    assert!(
        matches!(result, Err(WorktreeError::Failed(_))),
        "{result:?}"
    );
    assert!(late.exists());
}
