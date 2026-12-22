//! Adds `linearSync`, what each board and Linear agreed on last, and gives the review settings of a board, which
//! schema 2 kept without reading, ISO 8601 dates.
//!
//! It is a major step because an older build would keep the agreed fields without updating them. Read again later, a
//! stale one makes an old value look like an edit.

use serde_json::{Map, Value};

use super::Context;
use super::v1_to_v2::{dates_in, fill_dates, objects};

/// Dates the review settings can't be without, by where they are.
const REVIEW_NEEDS: &[(&str, &str)] = &[("buddies", "createdAt")];
const THREAD_NEEDS: &[(&str, &str)] = &[("", "startedAt")];

pub fn run(file: &mut Map<String, Value>, context: &mut Context) {
    file.insert("linearSync".into(), Value::Object(Map::new()));
    for board in objects(file.get_mut("boards")) {
        let Some(review) = board.get_mut("review") else {
            continue;
        };
        dates_in(review);
        let Some(review) = review.as_object_mut() else {
            continue;
        };
        // Its keys are pull requests, so they aren't in the list of names.
        if let Some(seen) = review.get_mut("seen").and_then(Value::as_object_mut) {
            seen.values_mut().for_each(super::v1_to_v2::date);
        }
        fill_dates(review, "board.review", REVIEW_NEEDS, context);
        for buddy in objects(review.get_mut("buddies")) {
            if let Some(thread) = buddy.get_mut("thread").and_then(Value::as_object_mut) {
                fill_dates(thread, "board.review.buddies.thread", THREAD_NEEDS, context);
            }
        }
        if let Some(threads) = review.get_mut("threads").and_then(Value::as_object_mut) {
            for thread in threads.values_mut().filter_map(Value::as_object_mut) {
                fill_dates(thread, "board.review.threads", THREAD_NEEDS, context);
            }
        }
    }
}
