//! Which data folder the app takes, by running it.

use clawban_integrations::process::{Invocation, ProcessRunner, SystemRunner, Tool};

/// Runs the app without a window, in a home folder of its own. Through a shell, since the runner starts only tools it knows.
#[test]
fn an_empty_clawban_home_counts_as_none() {
    let home = tempfile::tempdir().unwrap();
    let picture = home.path().join("shell.png");
    let app = env!("CARGO_BIN_EXE_clawban");
    let run = Invocation::new(Tool::Zsh, ["-fc", r#"exec "$0" --snap "$PICTURE""#, app])
        .env("PICTURE", &picture)
        .env("HOME", home.path())
        .env("CLAWBAN_HOME", "");
    let output = SystemRunner::new().run(&run).unwrap();

    let said = output.stderr_text();
    assert!(output.is_success(), "{said}");
    assert!(picture.exists(), "{said}");
    let dev = home
        .path()
        .join("Library/Application Support/Clawban-RuneDev");
    assert!(dev.join("store.lock").exists(), "{said}");
}
