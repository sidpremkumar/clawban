//! From `MissionPlanValidatorTests`. A list of paths stands in for the tracked files of a real repository.

use super::super::dag;
use super::super::plan::{MissionStage, StageDraft, StageSize};
use super::super::scope;
use super::super::strings::refusals::{PlanError, PlanIssue};
use super::super::validator::{NoRepo, RepoFiles, validate};
use super::world::{has, strings};
use crate::board::fixtures::unique;
use crate::ids::StageId;

fn stage(deps: Option<&[&str]>, scopes: Option<&[&str]>, size: Option<&str>) -> StageDraft {
    StageDraft {
        title: "S".to_owned(),
        brief: "brief".to_owned(),
        deps: deps.map(strings),
        write_scopes: scopes.map(strings),
        size: size.map(str::to_owned),
    }
}

fn on(deps: &[&str]) -> StageDraft {
    stage(Some(deps), None, None)
}

/// A stage on `deps` that writes `scopes`.
fn writes(deps: &[&str], scopes: &[&str]) -> StageDraft {
    stage(Some(deps), Some(scopes), None)
}

fn issues(drafts: &[StageDraft], repo: &dyn RepoFiles) -> Vec<PlanIssue> {
    match validate(drafts, repo, |_| StageId::random_from(unique())) {
        Ok(_) => Vec::new(),
        Err(PlanError::Invalid(issues)) => issues,
        Err(other) => panic!("{other}"),
    }
}

/// The texts of the issues with `code`.
fn coded(code: &str, drafts: &[StageDraft], repo: &dyn RepoFiles) -> Vec<String> {
    let all = issues(drafts, repo).into_iter().map(|i| i.to_string());
    all.filter(|t| t.starts_with(&format!("{code}: ")))
        .collect()
}

#[track_caller]
fn valid(drafts: &[StageDraft], repo: &dyn RepoFiles) -> Vec<MissionStage> {
    validate(drafts, repo, |_| StageId::random_from(unique())).unwrap()
}

#[test]
fn a_linear_plan_keeps_no_deps_and_goes_one_wave_after_another() {
    let plain = || stage(None, None, None);
    let stages = valid(&[plain(), plain(), plain()], &NoRepo);
    assert!(stages.iter().all(|s| s.deps.is_none()));
    assert_eq!(dag::wave_numbers(&stages), [1, 2, 3]);
}

#[test]
fn stage_tags_resolve_to_stable_ids_and_unknown_ones_are_rejected() {
    let stages = valid(
        &[
            stage(Some(&[]), Some(&["Sources/A.swift"]), Some("s")),
            stage(Some(&["s1"]), Some(&["Sources/B.swift"]), Some("M")),
        ],
        &NoRepo,
    );
    assert_eq!(stages[0].deps, Some(vec![]));
    assert_eq!(stages[1].deps, Some(vec![stages[0].id]));
    assert_eq!(stages[0].size, Some(StageSize::Small));
    assert_eq!(stages[1].size, Some(StageSize::Medium));

    let unknown = coded("PKT-GRAPH-001", &[on(&[]), on(&["S9", "nope"])], &NoRepo);
    assert_eq!(unknown.len(), 2);
    has(&unknown[0], &["S9"]);
    has(&unknown[1], &["nope"]);
}

#[test]
fn cycles_are_found_and_the_exact_path_is_named() {
    let two = [on(&["S2"]), on(&["S1"])];
    let three = [on(&["S2"]), on(&["S3"]), on(&["S1"])];
    let itself = [on(&["S1"])];
    for (drafts, path) in [
        (&two[..], "S1 -> S2 -> S1"),
        (&three[..], "S1 -> S2 -> S3 -> S1"),
        (&itself[..], "S1 -> S1"),
    ] {
        has(&coded("PKT-GRAPH-002", drafts, &NoRepo)[0], &[path]);
    }
}

#[test]
fn invalid_paths_lengths_and_nested_new_paths_are_rejected() {
    let too_long = "a".repeat(scope::MAX_LENGTH + 1);
    for bad in [
        "",
        &too_long,
        "/etc/passwd",
        "~/code/foo.swift",
        "./Sources/Foo.swift",
        "Sources/../Secrets.swift",
        "Sources//Foo.swift",
        "Sources/Foo/",
        "Sources/[unclosed.swift",
        "new: ",
        "new: Sources/*.swift",
        "new: /abs/path.swift",
        "new: Sources/../escape.swift",
    ] {
        let found = coded("PKT-SCOPE-001", &[stage(None, Some(&[bad]), None)], &NoRepo);
        assert!(!found.is_empty(), "{bad:.40?} is a scope");
    }
    let nested = stage(
        None,
        Some(&["new: Sources/Foo", "new: Sources/Foo/bar.swift"]),
        None,
    );
    has(
        &coded("PKT-SCOPE-001", &[nested], &NoRepo)[0],
        &["Sources/Foo"],
    );
    let huge = stage(None, None, Some("XXL"));
    has(&coded("PKT-SCOPE-001", &[huge], &NoRepo)[0], &["XXL"]);
}

#[test]
fn an_overlap_names_the_tracked_file_both_stages_would_write() {
    let repo = strings(&[
        "Sources/Clawban/Models/Missions.swift",
        "Sources/Clawban/Views/MissionViews.swift",
        "Sources/Clawban/Services/MCPTools.swift",
        "Tests/ClawbanTests/MissionTests.swift",
    ]);
    let root = || writes(&[], &["Sources/Clawban/Services/MCPTools.swift"]);
    let models = || writes(&["S1"], &["Sources/Clawban/Models/*.swift"]);
    let overlap = [
        root(),
        models(),
        writes(&["S1"], &["Sources/Clawban/**/*.swift"]),
    ];
    let found = coded("PKT-SCOPE-002", &overlap, &repo);
    has(&found[0], &["Sources/Clawban/Models/Missions.swift"]);

    valid(
        &[
            root(),
            models(),
            writes(&["S1"], &["Sources/Clawban/Views/*.swift"]),
        ],
        &repo,
    );
    // One after the other, two stages may write the same file.
    let same = &["Sources/Clawban/Models/Missions.swift"];
    valid(&[writes(&[], same), writes(&["S1"], same)], &repo);
    // Globs that share no tracked file don't meet.
    let nowhere = writes(&[], &["Sources/Clawban/**/NonexistentDir/*.swift"]);
    valid(
        &[writes(&[], &["Sources/Clawban/**/*.swift"]), nowhere],
        &repo,
    );
}

#[test]
fn overlapping_globs_over_a_new_folder_are_rejected_too() {
    let repo = strings(&[
        "Sources/Clawban/Models/Missions.swift",
        "Sources/Clawban/Services/MCPTools.swift",
    ]);
    let (all, models) = ("Sources/NewFeature/**", "Sources/NewFeature/Models/*.swift");
    let found = coded(
        "PKT-SCOPE-002",
        &[writes(&[], &[all]), writes(&[], &[models])],
        &repo,
    );
    has(&found[0], &[all, models]);
    let (a, b) = ("Sources/NewFeatureA/**", "Sources/NewFeatureB/**");
    valid(&[writes(&[], &[a]), writes(&[], &[b])], &repo);
}

#[test]
fn new_paths_conflict_with_what_is_under_them_and_globs_that_match_them() {
    let repo = strings(&["Sources/Existing.swift"]);
    let foo = || writes(&[], &["new: Sources/Foo"]);
    let child = [foo(), writes(&[], &["new: Sources/Foo/bar.swift"])];
    has(&coded("PKT-SCOPE-002", &child, &repo)[0], &["Sources/Foo"]);
    // Whole segments count: Sources/FooBar isn't inside Sources/Foo.
    valid(
        &[foo(), writes(&[], &["new: Sources/FooBar/bar.swift"])],
        &repo,
    );

    let repo = strings(&["Sources/Export/GPXWriter.swift"]);
    let zip = [
        writes(&[], &["new: Sources/Export/ZipArchive.swift"]),
        writes(&[], &["Sources/Export/*.swift"]),
    ];
    has(
        &coded("PKT-SCOPE-002", &zip, &repo)[0],
        &["Sources/Export/ZipArchive.swift"],
    );

    let under = [foo(), writes(&[], &["Sources/Foo/*.swift"])];
    assert!(!coded("PKT-SCOPE-002", &under, &Vec::new()).is_empty());
}

#[test]
fn without_a_repository_globs_are_compared_segment_by_segment() {
    let meet = |a: &str, b: &str| {
        !coded(
            "PKT-SCOPE-002",
            &[writes(&[], &[a]), writes(&[], &[b])],
            &NoRepo,
        )
        .is_empty()
    };
    assert!(meet("Sources/Models/*.swift", "Sources/**/Missions.swift"));
    assert!(
        meet("Sources/Foo*.swift", "Sources/*Bar.swift"),
        "FooBar.swift is both"
    );
    assert!(!meet("Sources/Foo*.swift", "Sources/Bar*.swift"));
    assert!(!meet("Sources/[a-c]*.swift", "Sources/[d-f]*.swift"));
    assert!(meet("Sources/[a-d]*.swift", "Sources/[d-f]*.swift"));
}

#[test]
fn waves_of_a_diamond_several_roots_and_a_corrupted_cycle() {
    /// Stages that depend on the ones at these places.
    fn stages(before: &[&[usize]]) -> Vec<MissionStage> {
        let id = |i: usize| StageId::random_from([u8::try_from(i).unwrap() + 1; 16]);
        let one = |(i, deps): (usize, &&[usize])| {
            let mut s = MissionStage::new(id(i), "S", "b");
            s.deps = Some(deps.iter().map(|d| id(*d)).collect());
            s
        };
        before.iter().enumerate().map(one).collect()
    }
    let waves = |before: &[&[usize]]| dag::wave_numbers(&stages(before));
    assert_eq!(waves(&[&[], &[0], &[0], &[1, 2]]), [1, 2, 2, 3]);
    assert_eq!(waves(&[&[], &[], &[0], &[1, 2]]), [1, 1, 2, 3]);
    assert_eq!(
        waves(&[&[1], &[0]]).len(),
        2,
        "a cycle in saved data ends too"
    );
}
