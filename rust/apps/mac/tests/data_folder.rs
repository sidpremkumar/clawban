//! Which data folder the app takes, by running it.

use std::process::Command;

/// Runs the app without a window, in a home folder of its own.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the environment of the app itself is what is tested"
)]
fn an_empty_clawban_home_counts_as_none() {
    let home = tempfile::tempdir().unwrap();
    let picture = home.path().join("shell.png");
    let output = Command::new(env!("CARGO_BIN_EXE_clawban"))
        .args(["--snap".as_ref(), picture.as_os_str()])
        .env("HOME", home.path())
        .env("CLAWBAN_HOME", "")
        .output()
        .unwrap();

    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(picture.exists(), "{said}");
    let dev = home
        .path()
        .join("Library/Application Support/Clawban-RuneDev");
    assert!(dev.join("store.lock").exists(), "{said}");
}
