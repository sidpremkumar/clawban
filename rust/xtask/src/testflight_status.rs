//! App Store Connect TestFlight version & status helper (replaces `scripts/testflight-status.py`).
//!
//! Exit codes: 0 ready, 1 rejected / error, 2 still processing after 20 minutes.

use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::asc::AscClient;
use crate::sys;

const BUNDLE_ID: &str = "com.sidpremkumar.clawban.ios";

fn next_version(client: &AscClient, base: &str) -> Result<String, String> {
    let apps = client.request(
        "GET",
        "apps",
        &[("filter[bundleId]", BUNDLE_ID)],
        None,
        "TestFlight",
    )?;
    let app_id = apps
        .pointer("/data/0/id")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("TestFlight: no App Store Connect app for {BUNDLE_ID}"))?;
    let versions = client.request(
        "GET",
        "preReleaseVersions",
        &[("filter[app]", app_id), ("limit", "200")],
        None,
        "TestFlight",
    )?;
    let mut max_patch: Option<u64> = None;
    if let Some(items) = versions.get("data").and_then(Value::as_array) {
        for item in items {
            if let Some(ver) = item.pointer("/attributes/version").and_then(Value::as_str) {
                let parts: Vec<&str> = ver.split('.').collect();
                if parts.len() >= 2
                    && parts.len() <= 3
                    && format!("{}.{}", parts[0], parts[1]) == base
                {
                    let patch = if parts.len() == 3 {
                        parts[2].parse::<u64>().map_err(|e| {
                            format!("TestFlight: invalid patch in version {ver}: {e}")
                        })?
                    } else {
                        0
                    };
                    max_patch = Some(max_patch.map_or(patch, |m| m.max(patch)));
                }
            }
        }
    }
    Ok(match max_patch {
        Some(n) => format!("{base}.{}", n + 1),
        None => format!("{base}.0"),
    })
}

fn wait_for_build(client: &AscClient, build: &str) -> Result<i32, String> {
    let apps = client.request(
        "GET",
        "apps",
        &[("filter[bundleId]", BUNDLE_ID)],
        None,
        "TestFlight",
    )?;
    let Some(app_id) = apps.pointer("/data/0/id").and_then(Value::as_str) else {
        eprintln!("TestFlight: no App Store Connect app for {BUNDLE_ID}");
        return Ok(1);
    };
    let deadline = sys::now_unix_secs() + 20 * 60;
    loop {
        let state = match client.request(
            "GET",
            "builds",
            &[("filter[app]", app_id), ("filter[version]", build)],
            None,
            "TestFlight",
        ) {
            Ok(resp) => {
                let found = resp.pointer("/data/0");
                let proc_state = found
                    .and_then(|b| b.pointer("/attributes/processingState"))
                    .and_then(Value::as_str)
                    .unwrap_or("not listed yet");
                if proc_state == "VALID"
                    && let Some(build_id) = found.and_then(|b| b.get("id")).and_then(Value::as_str)
                {
                    match (
                        client.request(
                            "GET",
                            &format!("builds/{build_id}/buildBetaDetail"),
                            &[],
                            None,
                            "TestFlight",
                        ),
                        client.request(
                            "GET",
                            &format!("builds/{build_id}/preReleaseVersion"),
                            &[],
                            None,
                            "TestFlight",
                        ),
                    ) {
                        (Ok(detail), Ok(prv)) => {
                            let beta_state = detail
                                .pointer("/data/attributes/internalBuildState")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown");
                            let version = prv
                                .pointer("/data/attributes/version")
                                .and_then(Value::as_str)
                                .unwrap_or("?");
                            if matches!(beta_state, "IN_BETA_TESTING" | "READY_FOR_BETA_TESTING") {
                                println!("TestFlight: {version} ({build}) {beta_state}");
                                return Ok(0);
                            }
                            beta_state.to_owned()
                        }
                        (Err(e), _) | (_, Err(e)) => format!("check failed: {e}"),
                    }
                } else {
                    proc_state.to_owned()
                }
            }
            Err(e) => format!("check failed: {e}"),
        };

        if matches!(
            state.as_str(),
            "FAILED" | "INVALID" | "MISSING_EXPORT_COMPLIANCE" | "PROCESSING_EXCEPTION"
        ) {
            eprintln!("TestFlight: build {build} {state}");
            return Ok(1);
        }
        if sys::now_unix_secs() > deadline {
            eprintln!("TestFlight: build {build} still not ready after 20 minutes ({state})");
            return Ok(2);
        }
        thread::sleep(Duration::from_secs(20));
    }
}

pub fn run(args: &[String]) -> Result<i32, String> {
    let client = AscClient::from_env(Duration::from_secs(30))?;
    match args {
        [flag, base] if flag == "--next-version" => {
            println!("{}", next_version(&client, base)?);
            Ok(0)
        }
        [build] => wait_for_build(&client, build),
        _ => Err(
            "usage: testflight-status [--next-version <major.minor> | <build-number>]".to_owned(),
        ),
    }
}
