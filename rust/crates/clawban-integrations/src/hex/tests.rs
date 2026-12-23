use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::hex::mcp::{HexMcpError, HexMcpSetup, McpClient, McpStatus, json_snippet, toml_snippet};
use crate::hex::status::{Connection, from_probe, status};
use crate::hex::{HexClient, HexError, HexProbe, HexStatus, parse_version};
use crate::http::status::{Level, Service};
use crate::process::{FakeRunner, Output, ProcessError, Tool};
use crate::rex::runtime::Programs;

struct FakePrograms(HashMap<Tool, PathBuf>);

impl FakePrograms {
    fn with<'a>(entries: impl IntoIterator<Item = (Tool, &'a str)>) -> Arc<Self> {
        let map = entries
            .into_iter()
            .map(|(tool, path)| (tool, PathBuf::from(path)))
            .collect();
        Arc::new(Self(map))
    }
}

impl Programs for FakePrograms {
    fn locate(&self, tool: Tool) -> Option<PathBuf> {
        self.0.get(&tool).cloned()
    }
}

fn queued(replies: impl IntoIterator<Item = Result<Output, ProcessError>>) -> Arc<FakeRunner> {
    let queue = Mutex::new(replies.into_iter().collect::<VecDeque<_>>());
    Arc::new(FakeRunner::new(move |_| {
        queue
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected extra process call")
    }))
}

const READY_STATUS: &str = r#"{
  "version": 6,
  "status": "status",
  "app_version": "3.9.1",
  "listener": {"running": true, "status": "Listening"},
  "capture": {"state": "idle", "recording": null, "pending_jobs": 0},
  "model": {"id": "parakeet_v3", "name": "Parakeet v3", "language": "en", "installed": true},
  "features": {"meetings": true},
  "permissions": {"ready": true, "microphone": "ready", "accessibility": "ready", "transcription_model": true}
}"#;

#[test]
fn probe_parses_ready_hex_status() {
    let runner = queued([Ok(Output::ok(READY_STATUS))]);
    let programs = FakePrograms::with([(Tool::Hex, "/opt/homebrew/bin/hex")]);
    let client = HexClient::new(runner.clone(), programs);

    let probe = client.probe();
    assert_eq!(probe.binary, Some(PathBuf::from("/opt/homebrew/bin/hex")));
    assert_eq!(probe.version.as_deref(), Some("3.9.1"));
    let live = probe.status.as_ref().unwrap();
    assert!(live.is_ready());
    assert!(live.meetings_enabled);
    assert_eq!(live.model_label(), Some("Parakeet v3"));

    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].tool, Tool::Hex);
    assert_eq!(calls[0].args_text(), ["status", "--json"]);

    let svc = from_probe(&probe);
    assert_eq!(svc.service, Service::Hex);
    assert_eq!(svc.level, Level::Ok);
    assert_eq!(svc.detail, "Hex 3.9.1 · Parakeet v3");
}

#[test]
fn probe_reports_not_installed_without_running_anything() {
    let runner = Arc::new(FakeRunner::always(Ok(Output::ok(""))));
    let programs = FakePrograms::with([]);
    let client = HexClient::new(runner.clone(), programs);

    let probe = client.probe();
    assert_eq!(probe.binary, None);
    assert_eq!(probe.status, Err(HexError::NotInstalled));
    assert!(runner.calls().is_empty());

    let svc = from_probe(&probe);
    assert_eq!(svc.level, Level::NeedsSetup);
}

#[test]
fn probe_falls_back_to_version_when_hex_is_not_running() {
    let runner = queued([
        Ok(Output {
            status: Some(3),
            stdout: br#"{"version": 6, "status": "error", "code": "not-running", "message": "Hex is not running"}"#.to_vec(),
            stderr: Vec::new(),
        }),
        Ok(Output::ok("hex 3.9.1\n")),
    ]);
    let programs = FakePrograms::with([(Tool::Hex, "/Applications/Hex.app/Contents/MacOS/hex")]);
    let client = HexClient::new(runner, programs);

    let probe = client.probe();
    assert_eq!(probe.version.as_deref(), Some("3.9.1"));
    assert_eq!(probe.status, Err(HexError::NotRunning));

    let svc = from_probe(&probe);
    assert_eq!(svc.level, Level::NeedsSetup);
    assert!(svc.detail.contains("3.9.1"));
    assert!(svc.detail.contains("not running"));
}

#[test]
fn dictation_start_stop_and_cancel_parse_wire_replies() {
    let runner = queued([
        Ok(Output::ok(
            r#"{"version": 6, "status": "done", "message": "Recording", "changed": true}"#,
        )),
        Ok(Output::ok(
            r#"{"version": 6, "status": "transcript", "text": "Ship it."}"#,
        )),
        Ok(Output::ok(
            r#"{"version": 6, "status": "done", "changed": true}"#,
        )),
    ]);
    let programs = FakePrograms::with([(Tool::Hex, "/opt/homebrew/bin/hex")]);
    let client = HexClient::new(runner.clone(), programs);

    client.start_dictation().unwrap();
    assert_eq!(client.stop_dictation_and_transcribe().unwrap(), "Ship it.");
    client.cancel_dictation().unwrap();

    let calls = runner.calls();
    assert_eq!(calls[0].args_text(), ["dictation", "start", "--json"]);
    assert_eq!(
        calls[1].args_text(),
        ["dictation", "stop", "--print", "--json"]
    );
    assert_eq!(calls[2].args_text(), ["dictation", "cancel", "--json"]);
}

#[test]
fn dictation_maps_no_speech_busy_and_not_ready() {
    let runner = queued([
        Ok(Output {
            status: Some(4),
            stdout: br#"{"version": 6, "status": "error", "code": "no-speech", "message": "No speech detected"}"#.to_vec(),
            stderr: Vec::new(),
        }),
        Ok(Output {
            status: Some(1),
            stdout: br#"{"version": 6, "status": "error", "code": "not-ready", "message": "Microphone permission required"}"#.to_vec(),
            stderr: Vec::new(),
        }),
        Ok(Output {
            status: Some(1),
            stdout: br#"{"version": 6, "status": "error", "code": "busy", "message": "Already recording"}"#.to_vec(),
            stderr: Vec::new(),
        }),
    ]);
    let programs = FakePrograms::with([(Tool::Hex, "/opt/homebrew/bin/hex")]);
    let client = HexClient::new(runner, programs);

    assert_eq!(
        client.stop_dictation_and_transcribe(),
        Err(HexError::NoSpeech)
    );
    assert_eq!(
        client.start_dictation(),
        Err(HexError::NotReady(
            "Microphone permission required".to_owned()
        ))
    );
    assert_eq!(
        client.start_dictation(),
        Err(HexError::Busy("Already recording".to_owned()))
    );
}

#[test]
fn missing_binary_error_from_runner_becomes_not_installed() {
    let runner = Arc::new(FakeRunner::always(Err(ProcessError::NotInstalled(
        Tool::Hex,
    ))));
    let programs = FakePrograms::with([(Tool::Hex, "/opt/homebrew/bin/hex")]);
    let client = HexClient::new(runner, programs);
    assert_eq!(client.start_dictation(), Err(HexError::NotInstalled));
}

#[test]
fn version_and_status_helpers_cover_edge_cases() {
    assert_eq!(parse_version("hex 3.9.1\n").as_deref(), Some("3.9.1"));
    assert_eq!(parse_version("Hex 3.9.1").as_deref(), Some("3.9.1"));
    assert_eq!(parse_version("   \n"), None);

    assert_eq!(status(Connection::Off).level, Level::Off);
    assert_eq!(status(Connection::Checking).level, Level::Busy);

    let needs_model = HexProbe {
        binary: Some(PathBuf::from("/opt/homebrew/bin/hex")),
        version: Some("3.9.1".to_owned()),
        status: Ok(HexStatus {
            permissions_ready: true,
            model_installed: false,
            listener_running: true,
            ..HexStatus::default()
        }),
    };
    let svc = from_probe(&needs_model);
    assert_eq!(svc.level, Level::NeedsSetup);
    assert!(svc.detail.contains("speech model"));
}

#[test]
fn hex_mcp_codex_and_agy_register_preserve_other_entries_and_unregister() {
    let home = tempfile::tempdir().unwrap();
    let codex_dir = home.path().join(".codex");
    fs::create_dir_all(&codex_dir).unwrap();
    fs::write(
        codex_dir.join("config.toml"),
        "# keep me\n[mcp_servers.clawban]\ncommand = \"/Applications/Clawban.app/Contents/MacOS/clawban-mcp-bridge\"\n",
    )
    .unwrap();

    let agy_dir = home.path().join(".gemini/config");
    fs::create_dir_all(&agy_dir).unwrap();
    fs::write(
        agy_dir.join("mcp_config.json"),
        "{\n  \"mcpServers\": {\n    \"clawban\": {\n      \"command\": \"/usr/local/bin/clawban\"\n    }\n  }\n}\n",
    )
    .unwrap();

    let hex_bin = "/opt/homebrew/bin/hex";
    let programs = FakePrograms::with([
        (Tool::Hex, hex_bin),
        (Tool::Codex, "/opt/homebrew/bin/codex"),
        (Tool::Agy, "/opt/homebrew/bin/agy"),
    ]);
    let runner = Arc::new(FakeRunner::always(Ok(Output::ok(""))));
    let setup = HexMcpSetup::new(home.path(), runner, programs);

    assert_eq!(
        setup.status(McpClient::Claude).unwrap(),
        McpStatus::NotInstalled
    );
    assert_eq!(
        setup.status(McpClient::Codex).unwrap(),
        McpStatus::NotRegistered
    );
    assert_eq!(
        setup.status(McpClient::Agy).unwrap(),
        McpStatus::NotRegistered
    );

    setup.register(McpClient::Codex).unwrap();
    setup.register(McpClient::Agy).unwrap();
    assert_eq!(
        setup.status(McpClient::Codex).unwrap(),
        McpStatus::Registered
    );
    assert_eq!(setup.status(McpClient::Agy).unwrap(), McpStatus::Registered);

    let codex_text = fs::read_to_string(codex_dir.join("config.toml")).unwrap();
    assert!(codex_text.contains("# keep me"));
    assert!(codex_text.contains("[mcp_servers.clawban]"));
    assert!(codex_text.contains("[mcp_servers.hex]"));
    assert!(codex_text.contains(hex_bin));

    let agy_text = fs::read_to_string(agy_dir.join("mcp_config.json")).unwrap();
    let agy_json: serde_json::Value = serde_json::from_str(&agy_text).unwrap();
    assert_eq!(agy_json["mcpServers"]["hex"]["command"], hex_bin);
    assert_eq!(
        agy_json["mcpServers"]["hex"]["args"],
        serde_json::json!(["mcp"])
    );
    assert_eq!(
        agy_json["mcpServers"]["clawban"]["command"],
        "/usr/local/bin/clawban"
    );

    // Idempotent second register keeps file identical.
    setup.register(McpClient::Codex).unwrap();
    setup.register(McpClient::Agy).unwrap();
    assert_eq!(
        fs::read_to_string(codex_dir.join("config.toml")).unwrap(),
        codex_text
    );
    assert_eq!(
        fs::read_to_string(agy_dir.join("mcp_config.json")).unwrap(),
        agy_text
    );

    // Unregister removes only hex.
    setup.unregister(McpClient::Codex).unwrap();
    setup.unregister(McpClient::Agy).unwrap();
    assert_eq!(
        setup.status(McpClient::Codex).unwrap(),
        McpStatus::NotRegistered
    );
    assert_eq!(
        setup.status(McpClient::Agy).unwrap(),
        McpStatus::NotRegistered
    );
    assert!(
        fs::read_to_string(codex_dir.join("config.toml"))
            .unwrap()
            .contains("[mcp_servers.clawban]")
    );
    assert!(
        fs::read_to_string(agy_dir.join("mcp_config.json"))
            .unwrap()
            .contains("clawban")
    );
}

#[test]
fn hex_mcp_recognizes_bare_hex_command_and_flags_outdated_entries() {
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join(".claude.json"),
        r#"{"mcpServers": {"hex": {"command": "hex", "args": ["mcp"]}}}"#,
    )
    .unwrap();
    let codex_dir = home.path().join(".codex");
    fs::create_dir_all(&codex_dir).unwrap();
    fs::write(
        codex_dir.join("config.toml"),
        "[mcp_servers.hex]\ncommand = \"/old/path/hex\"\nargs = [\"mcp\"]\n",
    )
    .unwrap();

    let programs = FakePrograms::with([
        (Tool::Hex, "/opt/homebrew/bin/hex"),
        (Tool::Claude, "/opt/homebrew/bin/claude"),
        (Tool::Codex, "/opt/homebrew/bin/codex"),
    ]);
    let runner = Arc::new(FakeRunner::always(Ok(Output::ok(""))));
    let setup = HexMcpSetup::new(home.path(), runner, programs);

    assert_eq!(
        setup.status(McpClient::Claude).unwrap(),
        McpStatus::Registered
    );
    assert_eq!(setup.status(McpClient::Codex).unwrap(), McpStatus::Outdated);

    // Repair updates the outdated Codex entry.
    setup.register(McpClient::Codex).unwrap();
    assert_eq!(
        setup.status(McpClient::Codex).unwrap(),
        McpStatus::Registered
    );
}

#[test]
fn hex_mcp_claude_runs_remove_and_add_via_cli() {
    let home = tempfile::tempdir().unwrap();
    let runner = queued([Ok(Output::failed(1, "not found")), Ok(Output::ok("added"))]);
    let programs = FakePrograms::with([
        (Tool::Hex, "/opt/homebrew/bin/hex"),
        (Tool::Claude, "/opt/homebrew/bin/claude"),
    ]);
    let setup = HexMcpSetup::new(home.path(), runner.clone(), programs);

    setup.register(McpClient::Claude).unwrap();
    let calls = runner.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(
        calls[0].args_text(),
        ["mcp", "remove", "--scope", "user", "hex"]
    );
    assert_eq!(
        calls[1].args_text(),
        [
            "mcp",
            "add",
            "--scope",
            "user",
            "hex",
            "--",
            "/opt/homebrew/bin/hex",
            "mcp"
        ]
    );
}

#[test]
fn hex_mcp_reports_hex_not_installed_and_formats_snippets() {
    let home = tempfile::tempdir().unwrap();
    let runner = Arc::new(FakeRunner::always(Ok(Output::ok(""))));
    let setup = HexMcpSetup::new(home.path(), runner, FakePrograms::with([]));
    assert!(matches!(
        setup.status(McpClient::Claude),
        Err(HexMcpError::HexNotInstalled)
    ));

    let bin = "/Applications/Hex.app/Contents/MacOS/hex";
    assert_eq!(
        toml_snippet(bin),
        "[mcp_servers.hex]\ncommand = \"/Applications/Hex.app/Contents/MacOS/hex\"\nargs = [\"mcp\"]"
    );
    let parsed: serde_json::Value = serde_json::from_str(&json_snippet(bin)).unwrap();
    assert_eq!(parsed["mcpServers"]["hex"]["command"], bin);
    assert_eq!(
        parsed["mcpServers"]["hex"]["args"],
        serde_json::json!(["mcp"])
    );
}
