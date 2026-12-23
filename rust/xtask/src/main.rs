//! Workspace automation CLI (`clawban-xtask`).
//!
//! Replaces all Python tooling in this repository: layout checks, Swift test-map validation,
//! beta release notes, macOS signing identity checks, App Store Connect iOS signing and
//! TestFlight status, release manifest validation/promotion, update-lab server/tamper,
//! simulator lookup, and mission fixture extraction.

mod asc;
mod beta_notes;
mod extract_fixtures;
mod ios_signing;
mod layout;
mod manifests;
mod signing_identity;
mod sys;
mod test_map;
mod testflight_status;
mod time_parse;

use std::path::PathBuf;
use std::process::ExitCode;

fn rust_dir() -> PathBuf {
    // CARGO_MANIFEST_DIR is `<repo>/rust/xtask`; fallback to current dir if moved.
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(parent) = manifest_dir.parent()
        && parent.join("Cargo.toml").exists()
    {
        return parent.to_path_buf();
    }
    PathBuf::from(".")
}

fn repo_root() -> PathBuf {
    let rust = rust_dir();
    rust.parent().map_or(rust.clone(), PathBuf::from)
}

fn dispatch(args: &[String]) -> Result<i32, String> {
    let Some((cmd, rest)) = args.split_first() else {
        return Err(
            "usage: clawban-xtask <check-layout|gen-test-map|beta-notes|signing-identity|ios-signing|testflight-status|manifest-check|manifest-promote|ios-sim|lab-serve|lab-tamper|extract-mission-fixtures> [args...]"
                .to_owned(),
        );
    };
    match cmd.as_str() {
        "check-layout" => {
            let dir = rest.first().map_or_else(rust_dir, PathBuf::from);
            layout::run(&dir)
        }
        "gen-test-map" => test_map::run(&repo_root(), rest),
        "beta-notes" => beta_notes::run(rest),
        "signing-identity" => signing_identity::run(rest),
        "ios-signing" => ios_signing::run(rest),
        "testflight-status" => testflight_status::run(rest),
        "manifest-check" => manifests::run_manifest_check(rest),
        "manifest-promote" => manifests::run_manifest_promote(rest),
        "ios-sim" => manifests::run_ios_sim(rest),
        "lab-serve" => manifests::run_lab_serve(rest),
        "lab-tamper" => manifests::run_lab_tamper(rest),
        "extract-mission-fixtures" => extract_fixtures::run(&repo_root(), rest),
        other => Err(format!("clawban-xtask: unknown command '{other}'")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&args) {
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
