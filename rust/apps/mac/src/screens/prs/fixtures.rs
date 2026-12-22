//! The demo's pull requests, which are nobody's: `demo/trailhead` isn't on GitHub.

use std::collections::HashMap;

use clawban_domain::color::HexColor;
use clawban_domain::pr::ids::RepoId;
use clawban_domain::pr::labels::Label;
use clawban_domain::pr::{PrChecks, PrDetails, PrMergeable, PrReview, PrState};

use super::github::{Ask, Pulls, Reading, RepoPulls};

pub struct Demo;

impl Pulls for Demo {
    fn read(&self, _: &Ask) -> Reading {
        demo()
    }
}

fn pull(number: u64, title: &str, branch: &str, size: (u64, u64)) -> PrDetails {
    let url = format!("https://github.com/demo/trailhead/pull/{number}");
    PrDetails {
        head_ref_name: Some(format!("clawban/{branch}")),
        additions: Some(size.0),
        deletions: Some(size.1),
        mergeable: PrMergeable::Mergeable,
        ..PrDetails::open(number, url, title)
    }
}

fn label(name: &str, color: &str) -> Label {
    Label {
        name: name.to_owned(),
        color: HexColor::parse(color),
        description: String::new(),
    }
}

fn merged(number: u64, title: &str, branch: &str, size: (u64, u64)) -> PrDetails {
    PrDetails {
        state: PrState::Merged,
        checks: PrChecks::Passing,
        review: PrReview::Approved,
        merged_at: "2026-02-27T16:00:00Z".parse().ok(),
        ..pull(number, title, branch, size)
    }
}

pub fn demo() -> Reading {
    use {PrChecks as Checks, PrReview as Review};
    let with = |pr: PrDetails, checks, review| PrDetails {
        checks,
        review,
        ..pr
    };
    let export = pull(
        42,
        "Add an Export button to the trail page",
        "export",
        (96, 4),
    );
    let trips = pull(38, "Ask before deleting a trip", "delete-trip", (84, 12));
    let undo = pull(37, "Undo deleting a trip", "undo-delete", (143, 20));
    let saved = pull(
        36,
        "Save a search and run it again",
        "saved-search",
        (312, 41),
    );
    let filters = pull(
        35,
        "Filter trails by length and grade",
        "filters",
        (268, 57),
    );
    let index = pull(34, "Index trail names for search", "search-index", (190, 8));
    let chart = pull(
        31,
        "Draw the elevation chart on the trail page",
        "chart",
        (421, 36),
    );
    let tiles = pull(43, "Update the map tiles library", "tiles", (18, 18));
    let pulls = vec![
        PrDetails {
            is_draft: true,
            ..with(tiles, Checks::Pending, Review::None)
        },
        with(export, Checks::Pending, Review::ReviewRequired),
        with(trips, Checks::Passing, Review::Approved),
        PrDetails {
            mergeable: PrMergeable::Conflicting,
            ..with(undo, Checks::Passing, Review::ChangesRequested)
        },
        with(saved, Checks::Failing, Review::ReviewRequired),
        PrDetails {
            in_merge_queue: true,
            queue_position: Some(2),
            ..with(filters, Checks::Passing, Review::Approved)
        },
        PrDetails {
            auto_merge: true,
            ..with(index, Checks::Pending, Review::Approved)
        },
        with(chart, Checks::Passing, Review::ReviewRequired),
    ];
    let labels = HashMap::from([
        (43, vec![label("dependencies", "#0366d6")]),
        (42, vec![label("enhancement", "#a2eeef")]),
        (
            36,
            vec![label("enhancement", "#a2eeef"), label("search", "#5319e7")],
        ),
        (
            31,
            vec![label("enhancement", "#a2eeef"), label("design", "#fbca04")],
        ),
    ]);
    let repo = RepoId::new("demo", "trailhead");
    Reading {
        repos: repo
            .into_iter()
            .map(|repo| RepoPulls {
                repo,
                pulls: pulls.clone(),
                labels: labels.clone(),
                is_cut: false,
            })
            .collect(),
        linked: vec![
            merged(41, "Write a trail as GPX", "gpx", (154, 0)),
            merged(32, "Search trails by name", "search", (205, 11)),
            merged(
                27,
                "Stop the map tiles flickering on zoom",
                "flicker",
                (22, 31),
            ),
            merged(25, "Sign in with an email link", "email-links", (330, 74)),
        ],
        trouble: None,
    }
}
