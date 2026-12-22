//! PRFetchTests: many pull requests in one query, each on its own schedule, and the pause at a low rate limit.

use std::collections::HashSet;
use std::sync::mpsc;
use std::thread;

use clawban_domain::pr::PrChecks;
use serde_json::{Map, Value, json};

use super::*;
use crate::github::cache::{FORGET_AFTER, MOST_KNOWN, PrCache};
use crate::github::pr::{Batch, FIELDS};
use crate::github::schedule::{self, Entry};
use crate::github::{GhError, RateLimit};

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_unix(1_000_000 + seconds)
}

fn urls(numbers: impl IntoIterator<Item = u64>) -> Vec<String> {
    numbers.into_iter().map(url).collect()
}

/// Answers a batch with an open pull request for everything it asks for, and this much budget left.
fn answer(run: &Invocation, remaining: u32, reset: &str) -> Output {
    let query = variable(&run.args_text(), "query").unwrap();
    let mut data = Map::new();
    let limit = json!({"remaining": remaining, "resetAt": reset});
    data.insert("rateLimit".to_owned(), limit);
    for part in query.split(" r").skip(1) {
        let Some((alias, rest)) = part.split_once(":repository(owner:\"") else {
            continue;
        };
        let (owner, rest) = rest.split_once("\",name:\"").unwrap();
        let (name, rest) = rest.split_once("\"){").unwrap();
        let fields = rest.split_once("}}").unwrap().0;
        let prs: Map<String, Value> = fields
            .split("{...F")
            .filter_map(|field| {
                let field = field.trim_start_matches(['}', ' ']);
                let (alias, number) = field.split_once(":pullRequest(number:")?;
                let number: u64 = number.trim_end_matches(')').parse().unwrap();
                let url = format!("https://github.com/{owner}/{name}/pull/{number}");
                let node = json!({"number": number, "url": url, "title": format!("T{number}")});
                Some((alias.to_owned(), node))
            })
            .collect();
        data.insert(format!("r{alias}"), Value::Object(prs));
    }
    Output::ok(json!({"data": data}).to_string())
}

fn plenty(run: &Invocation) -> Output {
    answer(run, 4000, "2030-01-01T00:00:00Z")
}

fn idle() -> HashSet<String> {
    HashSet::new()
}

fn asks_for(call: &[String], number: u64) -> bool {
    variable(call, "query")
        .unwrap()
        .contains(&format!("(number:{number})"))
}

#[test]
fn build_groups_by_repo_with_aliases() {
    let other = "https://github.com/acme/web/pull/2";
    let (one, three) = (url(1), url(3));
    let batch = Batch::build([
        one.as_str(),
        other,
        &three,
        &one,
        "https://example.com/nope",
        "https://github.com/evil/x\"){}/pull/4",
    ]);
    let slot = |url: &str| batch.slots.get(url).map(|(r, p)| (r.as_str(), p.as_str()));
    assert_eq!(slot(&one), Some(("r0", "p0")));
    assert_eq!(slot(other), Some(("r1", "p1")));
    assert_eq!(slot(&three), Some(("r0", "p2")));
    assert_eq!(batch.slots.len(), 3, "a repeated link is asked for once");
    assert_eq!(
        batch.invalid.len(),
        2,
        "not a link, and a name that would break the query"
    );
    let query = &batch.query;
    assert!(query.starts_with("query{rateLimit{remaining resetAt} "));
    assert!(query.contains(
        r#"r0:repository(owner:"demo",name:"trailhead"){p0:pullRequest(number:1){...F} p2:pullRequest(number:3){...F}}"#
    ));
    assert!(
        query.contains(r#"r1:repository(owner:"acme",name:"web"){p1:pullRequest(number:2){...F}}"#)
    );
    assert!(query.ends_with(FIELDS));
    assert!(!query.to_lowercase().contains("mutation"));
    assert!(
        FIELDS.contains("statusCheckRollup { state }"),
        "the folded state, not every check"
    );
}

#[test]
fn parse_batch_with_missing_pr_and_repo() {
    let mut links = urls([34, 35, 36, 32, 40, 99]);
    links.push("https://github.com/demo/gone/pull/1".to_owned());
    let fake = Fake::says(include_str!("../../../fixtures/github/batch.json"));
    let batch = Batch::build(links.iter().map(String::as_str));
    let fetched = batch.fetch(&fake.client).unwrap();
    assert_eq!(fetched.details.len(), 5);
    let missing: HashSet<_> = fetched.missing.iter().collect();
    assert_eq!(missing, HashSet::from([&links[5], &links[6]]));
    assert_eq!(fake.client.paused(), None, "4812 points are left");
}

#[test]
fn intervals() {
    let now = at(0);
    let with = |change: fn(&mut PrDetails)| {
        let mut d = details(1);
        d.checks = PrChecks::Passing;
        change(&mut d);
        d
    };
    let interval = |d: &PrDetails, working, changed_ago: Option<i64>| {
        schedule::interval(Some(d), working, changed_ago.map(|s| at(-s)), now)
    };
    let hot = Some(schedule::HOT);
    assert_eq!(
        schedule::interval(None, false, None, now),
        hot,
        "never read"
    );
    let open = with(|_| {});
    assert_eq!(interval(&open, false, None), Some(schedule::OPEN));
    let pending = with(|d| d.checks = PrChecks::Pending);
    assert_eq!(interval(&pending, false, None), hot);
    assert_eq!(
        interval(&with(|d| d.in_merge_queue = true), false, None),
        hot
    );
    assert_eq!(interval(&open, true, None), hot);
    assert_eq!(interval(&open, false, Some(120)), hot);
    assert_eq!(interval(&open, false, Some(3600)), Some(schedule::OPEN));
    let draft = with(|d| d.is_draft = true);
    assert_eq!(interval(&draft, false, None), Some(schedule::DRAFT));
    let pending_draft = with(|d| {
        d.is_draft = true;
        d.checks = PrChecks::Pending;
    });
    assert_eq!(interval(&pending_draft, false, None), Some(schedule::DRAFT));
    assert_eq!(interval(&draft, true, None), hot);
    let closed = with(|d| d.state = PrState::Closed);
    assert_eq!(interval(&closed, false, None), Some(schedule::CLOSED));
    let merged = with(|d| d.state = PrState::Merged);
    assert_eq!(interval(&merged, false, None), None, "merged and done");
    assert_eq!(interval(&merged, true, None), Some(schedule::CLOSED));
}

#[test]
fn select() {
    let entry = |n, age: Option<i64>| Entry {
        url: url(n),
        fetched_at: age.map(|s| at(-s)),
        failed_at: None,
        interval: Some(schedule::OPEN),
    };
    let failed = |n| Entry {
        failed_at: Some(at(-60)),
        ..entry(n, Some(1_000_000))
    };
    let pick = |entries: &[Entry], force| schedule::select(entries, force, at(0));

    // Nothing due: nothing rides along either.
    let fresh = [entry(1, Some(100)), entry(2, Some(30))];
    assert_eq!(pick(&fresh, false), urls([]));
    // One due: those past half their interval join it.
    let one_due = [entry(1, Some(200)), entry(2, Some(100)), entry(3, Some(30))];
    assert_eq!(pick(&one_due, false), urls([1, 2]));
    assert_eq!(pick(&[entry(1, None)], false), urls([1]), "never read");
    let stopped = Entry {
        interval: None,
        ..entry(1, Some(1_000_000))
    };
    assert_eq!(pick(&[stopped], true), urls([]), "stopped stays stopped");
    assert_eq!(pick(&[failed(1)], false), urls([]), "waits after a failure");
    assert_eq!(pick(&[failed(1)], true), urls([1]));
    let just_read = [entry(1, Some(3)), entry(2, Some(10))];
    assert_eq!(pick(&just_read, true), urls([2]), "1 was read seconds ago");
}

#[test]
fn pause_after_rate_limit() {
    let (now, reset) = (at(0), at(1200));
    let left = |remaining, reset_at| {
        Some(RateLimit {
            remaining,
            reset_at,
        })
    };
    assert_eq!(schedule::pause_after(None, now), None);
    assert_eq!(schedule::pause_after(left(4000, reset), now), None);
    assert_eq!(schedule::pause_after(left(150, reset), now), Some(reset));
    assert_eq!(
        schedule::pause_after(left(0, at(-5)), now),
        Some(at(60)),
        "a reset that has passed still waits a minute"
    );
}

/// A picker asks for one while a sweep of 60 runs: it doesn't wait its turn, and the sweep doesn't read it again.
#[test]
fn picker_refresh_is_not_stuck_behind_a_sweep() {
    let (started, sweep_started) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel();
    let may_go_on = Mutex::new(may_go_on);
    let fake = Fake::new(move |run| {
        if asks_for(&run.args_text(), 1) {
            started.send(()).unwrap();
            may_go_on.lock().unwrap().recv().unwrap();
        }
        Ok(plenty(run))
    });
    let cache = PrCache::new(fake.client.clone());
    thread::scope(|scope| {
        let sweep = scope.spawn(|| cache.refresh(&urls(1..=60), &idle(), false));
        sweep_started.recv().unwrap();
        cache.refresh(&urls([55]), &idle(), false);
        assert_eq!(cache.details(&url(55)).unwrap().title, "T55");
        assert_eq!(cache.details(&url(41)), None, "the sweep isn't there yet");
        go_on.send(()).unwrap();
        assert_eq!(sweep.join().unwrap().error, None);
    });
    assert_eq!(cache.details(&url(60)).unwrap().title, "T60");
    let asked = fake.calls().iter().filter(|c| asks_for(c, 55)).count();
    assert_eq!(asked, 1);
}

#[test]
fn cache_fetches_many_prs_in_batches_of_20() {
    let fake = Fake::new(|run| Ok(plenty(run)));
    let cache = PrCache::new(fake.client.clone());
    let other = "https://github.com/acme/web/pull/7".to_owned();
    let mut all = urls(1..=25);
    all.push(other.clone());
    let refreshed = cache.refresh(&all, &idle(), false);
    assert_eq!(refreshed.changed.len(), 26);
    assert!(refreshed.changed.iter().all(|c| c.old.is_none()));
    assert_eq!(fake.calls().len(), 2);
    assert_eq!(fake.calls()[0][..2], ["api", "graphql"]);
    assert_eq!(cache.details(&url(25)).unwrap().title, "T25");
    assert_eq!(cache.details(&other).unwrap().number, 7);

    assert_eq!(cache.refresh(&all, &idle(), false), Default::default());
    assert_eq!(fake.calls().len(), 2, "all fresh");
}

#[test]
fn cache_follows_the_schedule() {
    let fake = Fake::new(|run| Ok(plenty(run)));
    let cache = PrCache::new(fake.client.clone());
    let both = urls([1, 2]);
    cache.refresh(&both, &idle(), false);
    assert_eq!(fake.calls().len(), 1);

    fake.clock.advance(Span::seconds(90));
    cache.refresh(&both, &idle(), false);
    assert_eq!(fake.calls().len(), 1, "idle ones wait three minutes");

    let working = HashSet::from([url(2)]);
    cache.refresh(&both, &working, false);
    assert_eq!(fake.calls().len(), 2, "its agent works: a minute");
    assert!(asks_for(&fake.calls()[1], 2));
    assert!(asks_for(&fake.calls()[1], 1), "half way, so it rides along");

    cache.refresh(&both, &idle(), true);
    assert_eq!(fake.calls().len(), 2, "forced, but read just now");
    fake.clock.advance(Span::seconds(6));
    cache.refresh(&both, &idle(), true);
    assert_eq!(fake.calls().len(), 3);
}

#[test]
fn cache_reports_what_changed() {
    let title = Arc::new(Mutex::new("Before"));
    let now = title.clone();
    let fake = Fake::new(move |_| {
        let node = json!({"number": 1, "url": url(1), "title": *now.lock().unwrap()});
        let data = json!({"data": {"r0": {"p0": node}}});
        Ok(Output::ok(data.to_string()))
    });
    let cache = PrCache::new(fake.client.clone());
    cache.refresh(&urls([1]), &idle(), false);
    fake.clock.advance(Span::minutes(4));
    assert_eq!(cache.refresh(&urls([1]), &idle(), false).changed, []);
    *title.lock().unwrap() = "After";
    fake.clock.advance(Span::minutes(4));
    let changed = cache.refresh(&urls([1]), &idle(), false).changed;
    assert_eq!(changed[0].old.as_ref().unwrap().title, "Before");
    assert_eq!(changed[0].new.title, "After");
}

#[test]
fn cache_pauses_when_the_rate_limit_is_low() {
    let low = Arc::new(Mutex::new(true));
    let is_low = low.clone();
    let reset = at(1800);
    let fake = Fake::new(move |run| {
        let is_low = *is_low.lock().unwrap();
        Ok(answer(
            run,
            if is_low { 120 } else { 4000 },
            &reset.to_string(),
        ))
    });
    let cache = PrCache::new(fake.client.clone());
    cache.refresh(&urls([1]), &idle(), false);
    assert_eq!(
        cache.details(&url(1)).unwrap().title,
        "T1",
        "it still counts"
    );
    let limited = GhError::RateLimited { until: reset };
    assert_eq!(fake.client.paused(), Some(limited.clone()));

    fake.clock.advance(Span::minutes(10));
    let refreshed = cache.refresh(&urls([1, 2]), &idle(), true);
    assert_eq!(refreshed.error, Some(limited));
    assert_eq!(fake.calls().len(), 1, "paused, even when forced");

    *low.lock().unwrap() = false;
    fake.clock.advance(Span::minutes(20));
    cache.refresh(&urls([1, 2]), &idle(), false);
    assert_eq!(fake.calls().len(), 2);
    assert_eq!(fake.client.paused(), None);
}

#[test]
fn cache_pauses_on_a_rate_limit_error() {
    let limited = Arc::new(Mutex::new(true));
    let is_limited = limited.clone();
    let fake = Fake::new(move |run| {
        Ok(if *is_limited.lock().unwrap() {
            Output::failed(
                1,
                "gh: You have exceeded a secondary rate limit. (HTTP 403)",
            )
        } else {
            plenty(run)
        })
    });
    let cache = PrCache::new(fake.client.clone());
    let refreshed = cache.refresh(&urls(1..=45), &idle(), false);
    assert_eq!(fake.calls().len(), 1, "stops at the first batch");
    let until = at(0) + schedule::AFTER_RATE_LIMIT;
    assert_eq!(refreshed.error, Some(GhError::RateLimited { until }));

    fake.clock.advance(schedule::AFTER_RATE_LIMIT);
    *limited.lock().unwrap() = false;
    cache.refresh(&urls(1..=45), &idle(), false);
    assert_eq!(fake.calls().len(), 4, "the limit isn't their failure");
}

#[test]
fn cache_backs_off_missing_prs() {
    let fake = Fake::new(|_| {
        Ok(Output {
            status: Some(1),
            stdout: br#"{"data":{"r0":null}}"#.to_vec(),
            stderr: b"gh: Could not resolve to a Repository".to_vec(),
        })
    });
    let cache = PrCache::new(fake.client.clone());
    cache.refresh(&urls([1]), &idle(), false);
    assert_eq!(cache.details(&url(1)), None);
    assert_eq!(fake.client.paused(), None);
    fake.clock.advance(Span::minutes(2));
    cache.refresh(&urls([1]), &idle(), false);
    assert_eq!(fake.calls().len(), 1);
    fake.clock.advance(schedule::AFTER_FAILURE);
    cache.refresh(&urls([1]), &idle(), false);
    assert_eq!(fake.calls().len(), 2);
}

/// One request reads the description and the head commit; only its Proof section is kept.
#[test]
fn cache_keeps_the_proof_section_of_the_body() {
    let fake = Fake::says(
        r###"{"data":{"r0":{"p0":{"number":1,"url":"https://github.com/demo/trailhead/pull/1","title":"T1",
        "headRefOid":"a1b2c3d4e5f60718293a4b5c6d7e8f9012345678",
        "body":"## Summary\nWrites GPX.\n\n## Proof\n1. Exported Trail 4.\n2. It opened.\n"}}}}"###,
    );
    let cache = PrCache::new(fake.client.clone());
    cache.refresh(&urls([1]), &idle(), false);
    assert_eq!(fake.calls().len(), 1);
    let pr = cache.details(&url(1)).unwrap();
    assert_eq!(
        pr.proof_text.as_deref(),
        Some("1. Exported Trail 4.\n2. It opened.")
    );
    assert_eq!(
        pr.head_sha.as_deref(),
        Some("a1b2c3d4e5f60718293a4b5c6d7e8f9012345678")
    );
    assert_eq!(pr.title, "T1");
}

#[test]
fn cache_never_holds_more_than_its_cap() {
    let fake = Fake::new(|run| Ok(plenty(run)));
    let cache = PrCache::new(fake.client.clone());
    let all = urls(1..=10_000);
    cache.refresh(&all[..1], &idle(), false);
    for some in all.chunks(500) {
        cache.refresh(some, &idle(), false);
        assert!(cache.len() <= MOST_KNOWN, "{}", cache.len());
        assert_eq!(
            cache.details(&url(1)).unwrap().title,
            "T1",
            "asked for lately"
        );
    }
    println!("{} pull requests kept of 10000", cache.len());
    assert_eq!(cache.len(), MOST_KNOWN);
    assert!(cache.details(&url(10_000)).is_some());
    assert_eq!(cache.details(&url(2)), None, "the oldest went first");
}

#[test]
fn cache_forgets_what_nobody_asks_about() {
    let fake = Fake::new(|run| Ok(plenty(run)));
    let cache = PrCache::new(fake.client.clone());
    cache.refresh(&urls([1, 2, 3]), &idle(), false);
    fake.clock.advance(Span::hours(20));
    cache.details(&url(2));
    fake.clock.advance(Span::hours(4));
    let changed = cache.refresh(&urls([1]), &idle(), false).changed;
    assert_eq!(changed, [], "still wanted, so it kept what it was");
    assert_eq!(cache.len(), 2);
    assert!(cache.details(&url(2)).is_some());
    assert_eq!(cache.details(&url(3)), None);
}

/// While one is read, more than the cache holds come in, and a day passes.
#[test]
fn cache_keeps_what_is_being_read() {
    let (started, reading) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel();
    let may_go_on = Mutex::new(may_go_on);
    let fake = Fake::new(move |run| {
        if asks_for(&run.args_text(), 1) {
            started.send(()).unwrap();
            may_go_on.lock().unwrap().recv().unwrap();
        }
        Ok(plenty(run))
    });
    let cache = PrCache::new(fake.client.clone());
    thread::scope(|scope| {
        let read = scope.spawn(|| cache.refresh(&urls([1]), &idle(), false));
        reading.recv().unwrap();
        cache.seed((2..=MOST_KNOWN as u64 + 100).map(details));
        assert_eq!(cache.len(), MOST_KNOWN);
        fake.clock.advance(FORGET_AFTER);
        cache.refresh(&urls([1]), &idle(), false);
        assert_eq!(cache.len(), 1, "only the one in flight");
        assert_eq!(fake.calls().len(), 1, "and nobody else reads it");
        go_on.send(()).unwrap();
        assert_eq!(read.join().unwrap().changed.len(), 1);
    });
    assert_eq!(cache.details(&url(1)).unwrap().title, "T1");
}
