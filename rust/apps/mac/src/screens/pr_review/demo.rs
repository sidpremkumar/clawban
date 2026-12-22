//! The demo's queue, which is nobody's: `demo/trailhead` isn't on GitHub.

use clawban_domain::agent_runtime::ThreadMessage;
use clawban_domain::color::HexColor;
use clawban_domain::pr::ids::{PrId, RepoId};
use clawban_domain::pr::labels::Label;
use clawban_domain::pr::{PrChecks, PrMergeable, PrReview, PrState};
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::github::GhError;
use clawban_integrations::github::diff::Side;
use clawban_integrations::github::pr::Listed;
use clawban_integrations::github::review::linear::LinearReview;
use clawban_integrations::github::review::queue::Queue;
use clawban_integrations::github::review::{
    ChangedFile, Check, CheckOutcome, FileStatus, MergeState, Person, PrDetail, PrSummary,
    ReviewState, Reviewer, ReviewerName, Thread, ThreadComment, TimelineItem,
};

use super::github::Reads;

pub struct Demo;

impl Reads for Demo {
    fn queue(&self, _: &[String], _: &[PrId]) -> Result<Queue, GhError> {
        Ok(Queue {
            viewer: VIEWER.to_owned(),
            prs: all(),
            error: None,
        })
    }

    fn detail(&self, pr: &PrId) -> Result<PrDetail, GhError> {
        let found = all().into_iter().find(|summary| summary.id == *pr);
        found.map(detail_of).ok_or(GhError::NotFound)
    }

    fn files(&self, _: &PrId) -> Result<Listed<ChangedFile>, GhError> {
        Ok(Listed {
            items: files(),
            is_cut: false,
        })
    }

    fn people(&self, _: &RepoId) -> Result<Vec<Person>, GhError> {
        Ok(["ada", "grace", "linus", "margaret", VIEWER]
            .map(person)
            .into())
    }

    fn linear_pull(&self, _: &LinearReview) -> Result<PrId, GhError> {
        id("trailhead", 37).ok_or(GhError::NotFound)
    }
}

const VIEWER: &str = "robin";

pub fn person(login: &str) -> Person {
    Person {
        login: login.to_owned(),
        avatar_url: None,
    }
}

pub fn id(repo: &str, number: u64) -> Option<PrId> {
    PrId::parse(&format!("demo/{repo}#{number}"))
}

fn at(text: &str) -> Option<Timestamp> {
    text.parse().ok()
}

fn label(name: &str, color: &str) -> Label {
    Label {
        name: name.to_owned(),
        color: HexColor::parse(color),
        description: String::new(),
    }
}

/// Whose it is, what it is called, and when it last changed.
fn pull(
    (repo, number): (&str, u64),
    title: &str,
    (author, at_): (&str, &str),
    (additions, deletions, changed_files): (u64, u64, u64),
) -> Option<PrSummary> {
    Some(PrSummary {
        id: id(repo, number)?,
        title: title.to_owned(),
        author: Some(person(author)),
        state: PrState::Open,
        is_draft: false,
        review: PrReview::ReviewRequired,
        checks: PrChecks::Passing,
        additions,
        deletions,
        changed_files,
        comments: 0,
        updated_at: at(at_),
        labels: Vec::new(),
        is_reviewed_by_viewer: false,
        open_threads: std::collections::BTreeMap::new(),
    })
}

fn all() -> Vec<PrSummary> {
    let undo = pull(
        ("trailhead", 37),
        "Undo deleting a trip",
        ("ada", "2026-03-01T16:20:00Z"),
        (27, 3, 5),
    )
    .map(|pr| PrSummary {
        comments: 3,
        labels: vec![label("enhancement", "#a2eeef"), label("trips", "#5319e7")],
        open_threads: [("cursor".to_owned(), 1)].into(),
        ..pr
    });
    let saved = pull(
        ("trailhead", 36),
        "Save a search and run it again",
        ("grace", "2026-03-01T12:05:00Z"),
        (312, 41, 9),
    )
    .map(|pr| PrSummary {
        checks: PrChecks::Failing,
        comments: 1,
        labels: vec![label("search", "#fbca04")],
        ..pr
    });
    let trips = pull(
        ("trailhead", 38),
        "Ask before deleting a trip",
        ("linus", "2026-02-28T09:30:00Z"),
        (84, 12, 4),
    )
    .map(|pr| PrSummary {
        review: PrReview::Approved,
        is_reviewed_by_viewer: true,
        ..pr
    });
    let tiles = pull(
        ("trailhead", 43),
        "Update the map tiles library",
        ("margaret", "2026-02-27T18:00:00Z"),
        (18, 18, 2),
    )
    .map(|pr| PrSummary {
        checks: PrChecks::Pending,
        is_draft: true,
        ..pr
    });
    let docs = pull(
        ("trailhead-docs", 12),
        "Explain how grades are worked out",
        ("grace", "2026-02-28T15:10:00Z"),
        (57, 9, 3),
    );
    [undo, saved, trips, tiles, docs]
        .into_iter()
        .flatten()
        .collect()
}

const BODY: &str = "Deleting a trip can't be taken back today. This keeps the trip for ten seconds and offers **Undo**.\n\n\
- `TripStore` marks a trip as going instead of removing it\n\
- A toast has the button, and says how long is left\n\
- Closing the app counts as letting it go\n\n\
```swift\nstore.delete(trip, after: .seconds(10))\n```\n";

fn check(name: &str, outcome: CheckOutcome, seconds: Option<i64>) -> Check {
    Check {
        name: name.to_owned(),
        note: None,
        outcome,
        url: Some("https://github.com/demo/trailhead/actions/runs/1201/job/88".to_owned()),
        is_required: name == "Build and test",
        took: seconds.map(Span::seconds),
    }
}

fn said(id: &str, author: &str, at_: &str, body: &str) -> ThreadComment {
    ThreadComment {
        id: id.to_owned(),
        author: Some(person(author)),
        body: body.to_owned(),
        at: at(at_),
        url: None,
    }
}

fn thread(id: &str, path: &str, line: Option<u32>, comments: Vec<ThreadComment>) -> Thread {
    Thread {
        id: id.to_owned(),
        path: path.to_owned(),
        line,
        start_line: None,
        side: Side::Right,
        is_resolved: false,
        is_outdated: false,
        comments,
    }
}

fn detail_of(summary: PrSummary) -> PrDetail {
    let is_failing = summary.checks == PrChecks::Failing;
    let is_approved = summary.review == PrReview::Approved;
    let lint = if is_failing {
        CheckOutcome::Failed
    } else {
        CheckOutcome::Passed
    };
    let ada = Reviewer {
        who: ReviewerName::Person(person("linus")),
        review: Some(if is_approved {
            ReviewState::Approved
        } else {
            ReviewState::Commented
        }),
    };
    let asked = Reviewer {
        who: ReviewerName::Person(person(VIEWER)),
        review: None,
    };
    PrDetail {
        body: BODY.to_owned(),
        body_html: String::new(),
        base: "main".to_owned(),
        head: "clawban/undo-delete".to_owned(),
        head_sha: "9f2c41d07b3a5e6688d1c0a4f7e2b9d35c8a1e60".to_owned(),
        mergeable: PrMergeable::Mergeable,
        merge_state: if is_approved {
            MergeState::Clean
        } else {
            MergeState::Blocked
        },
        can_merge_as_admin: false,
        reviewers: vec![asked, ada],
        timeline: timeline(),
        threads: threads(),
        checks: vec![
            check("Build and test", CheckOutcome::Passed, Some(312)),
            check("Lint", lint, Some(41)),
            check("Preview", CheckOutcome::Pending, None),
        ],
        viewer: VIEWER.to_owned(),
        summary,
    }
}

fn timeline() -> Vec<TimelineItem> {
    let item = |id: &str, author: &str, review, at_: &str, body: &str| TimelineItem {
        id: id.to_owned(),
        review,
        author: Some(person(author)),
        body: body.to_owned(),
        body_html: String::new(),
        at: at(at_),
        url: Some("https://github.com/demo/trailhead/pull/37#issuecomment-1".to_owned()),
    };
    vec![
        item(
            "c1",
            "grace",
            None,
            "2026-03-01T10:12:00Z",
            "Does this also bring back the trip's photos?",
        ),
        item(
            "r1",
            "linus",
            Some(ReviewState::Commented),
            "2026-03-01T14:40:00Z",
            "Works well here. One question on the timer in `TripStore.swift`.",
        ),
    ]
}

const STORE: &str = "Sources/Trips/TripStore.swift";

fn threads() -> Vec<Thread> {
    let open = thread(
        "t1",
        STORE,
        Some(15),
        vec![
            said(
                "t1a",
                "linus",
                "2026-03-01T14:38:00Z",
                "What happens when the app is closed before the ten seconds are over?",
            ),
            said(
                "t1b",
                "ada",
                "2026-03-01T15:02:00Z",
                "`commit()` runs on quit, so the trip is gone. I'll add a test for it.",
            ),
        ],
    );
    let done = Thread {
        is_resolved: true,
        ..thread(
            "t2",
            STORE,
            Some(24),
            vec![said(
                "t2a",
                "cursor",
                "2026-03-01T13:00:00Z",
                "The task isn't cancelled when the trip comes back.",
            )],
        )
    };
    vec![open, done]
}

fn file(
    path: &str,
    status: FileStatus,
    (additions, deletions): (u64, u64),
    patch: &str,
) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        previous_path: None,
        status,
        additions,
        deletions,
        patch: (!patch.is_empty()).then(|| patch.to_owned()),
    }
}

const STORE_PATCH: &str = "@@ -8,9 +8,19 @@ final class TripStore {
     private(set) var trips: [Trip] = []
+    private var going: [Trip.ID: Task<Void, Never>] = [:]
 
-    func delete(_ trip: Trip) {
-        trips.removeAll { $0.id == trip.id }
-        save()
+    /// Takes the trip off the list now, and out of the file once nobody asked for it back.
+    func delete(_ trip: Trip, after wait: Duration = .seconds(10)) {
+        going[trip.id] = Task {
+            try? await Task.sleep(for: wait)
+            guard !Task.isCancelled else { return }
+            commit(trip)
+        }
+    }
+
+    func undo(_ trip: Trip) {
+        going.removeValue(forKey: trip.id)?.cancel()
     }
 
     func save() {
@@ -31,4 +41,5 @@ final class TripStore {
         try? data.write(to: file)
     }
+    var shown: [Trip] { trips.filter { going[$0.id] == nil } }
 }";

const TOAST_PATCH: &str = "@@ -0,0 +1,8 @@
+import SwiftUI
+
+struct UndoToast: View {
+    var trip: Trip
+    var undo: () -> Void
+
+    var body: some View { Label(\"Deleted \\(trip.name)\", systemImage: \"trash\") }
+}";

const TEST_PATCH: &str = "@@ -20,4 +20,8 @@ final class TripStoreTests: XCTestCase {
     func testDeleteRemovesTheTrip() {
+        let trip = store.add(\"Ridge walk\")
+        store.delete(trip)
+        store.undo(trip)
+        XCTAssertEqual(store.shown, [trip])
     }
 }";

pub fn files() -> Vec<ChangedFile> {
    let old = ChangedFile {
        previous_path: Some("Sources/Trips/Trip Row.swift".to_owned()),
        ..file(
            "Sources/Trips/TripRow.swift",
            FileStatus::Renamed,
            (0, 0),
            "",
        )
    };
    vec![
        file("Assets/undo.png", FileStatus::Added, (1, 0), ""),
        file(
            "Sources/Toasts/UndoToast.swift",
            FileStatus::Added,
            (8, 0),
            TOAST_PATCH,
        ),
        old,
        file(STORE, FileStatus::Modified, (14, 3), STORE_PATCH),
        file(
            "Tests/TripStoreTests.swift",
            FileStatus::Modified,
            (4, 0),
            TEST_PATCH,
        ),
    ]
}

/// The review chat of the demo.
pub fn chat() -> Vec<ThreadMessage> {
    let message = |by_agent, text: &str| ThreadMessage {
        by_agent,
        text: text.to_owned(),
        at: None,
    };
    vec![
        message(false, "What should I look at first?"),
        message(
            true,
            "Start with `Sources/Trips/TripStore.swift:12`: the delete is now a task that sleeps.\n\n\
             1. **Quit in between.** Nothing calls `commit` when the app closes, so the trip comes back.\n\
             2. **Undo twice.** The second one does nothing, which is fine.\n\n\
             The toast and the test only follow from that.",
        ),
    ]
}
