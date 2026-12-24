//! Hex integration tests: Settings card, search, dry-run gating, and composer dictation.

use clawban_engine::command::SettingsCommand;
use clawban_engine::ports::AgentCli;
use clawban_integrations::hex::mcp::McpStatus;
use clawban_store::settings::HexSettings;

use super::catalog::{Category, Section};
use super::outside::{Outside, Refused};
use super::testing::rig_at;
use super::{Window, show};
use crate::shell::command::Command;
use crate::shell::dictation::State as DictationState;
use crate::testing::Rig;

fn is_built(rig: &Rig, key: &str) -> bool {
    rig.rt
        .elements()
        .iter()
        .any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn press(rig: &mut Rig, key: &'static str) {
    rig.update(move |_, tx| {
        tx.instant();
        tx.scroll_center(key);
    });
    rig.click(key);
}

#[test]
fn settings_search_finds_hex_by_voice_and_dictation_keywords() {
    for query in ["hex", "voice", "dictation", "microphone"] {
        assert_eq!(
            Section::search(query).first().copied(),
            Some(Section::Hex),
            "query `{query}`"
        );
    }
}

#[test]
fn enabling_hex_in_settings_persists_probes_and_reveals_mcp_controls() {
    let mut rig = Rig::new();
    rig.run(Command::Settings(None));
    rig.update(|app, tx| show(app, Category::Integrations, tx));

    assert!(!rig.app().settings().hex.enabled);
    assert!(is_built(&rig, "hex-enabled"));
    assert!(is_built(&rig, "hex-open-site"));
    assert!(!is_built(&rig, "hex-mcp-claude"));

    press(&mut rig, "hex-enabled");
    assert!(rig.app().settings().hex.enabled);
    assert!(is_built(&rig, "hex-status-ok"));
    assert!(is_built(&rig, "hex-binary-path"));
    assert!(is_built(&rig, "hex-mcp-claude"));
    assert!(is_built(&rig, "hex-mcp-codex"));
    assert!(is_built(&rig, "hex-mcp-agy"));

    // Expanding manual MCP snippets shows both Codex and JSON copy buttons.
    assert!(!is_built(&rig, "copy-hex-codex"));
    press(&mut rig, "hex-snippets");
    assert!(is_built(&rig, "copy-hex-codex"));
    assert!(is_built(&rig, "copy-hex-json"));

    // Dry-run / demo refuses writing external CLI configs cleanly.
    press(&mut rig, "hex-mcp-claude");
    let window: &Window = rig.app().screens.get().unwrap();
    assert!(matches!(window.hex.result, Some(Err(Refused::DryRun(_)))));
}

#[test]
fn hex_mcp_registration_is_gated_by_live_mode_on_this_mac() {
    let demo = Rig::new();
    let engine = demo.app().engine().unwrap();
    let mac = Outside::Mac {
        lookups: None,
        secrets: engine.ports().secrets.clone(),
        live: false,
        clock: demo.app().place.clock.clone(),
    };
    let refused = mac.set_hex_mcp(engine, AgentCli::Claude, true);
    assert!(matches!(refused, Err(Refused::DryRun(_))), "{refused:?}");
}

#[test]
fn hex_scene_shows_status_and_cli_rows() {
    let rig = rig_at("settings/hex");
    assert!(rig.app().settings().hex.enabled);
    assert!(is_built(&rig, "hex-status-ok"));
    assert!(is_built(&rig, "hex-mcp-claude"));
    let window: &Window = rig.app().screens.get().unwrap();
    let facts = window.hex.facts.as_ref().unwrap();
    assert_eq!(
        facts.clis[0],
        (AgentCli::Claude, Ok(McpStatus::NotRegistered))
    );
    assert_eq!(facts.clis[1], (AgentCli::Codex, Ok(McpStatus::Registered)));
}

#[test]
fn quick_task_dictation_button_is_opt_in_and_inserts_transcript() {
    let mut rig = Rig::new();
    rig.run(Command::NewTask);
    assert!(!is_built(&rig, "composer-dictate"));

    rig.update(|app, tx| {
        app.apply(
            SettingsCommand::Hex(Box::new(HexSettings { enabled: true })),
            tx,
        );
    });
    assert!(is_built(&rig, "composer-dictate"));

    // Click mic to start recording (demo completes synchronously in Rig).
    rig.click("composer-dictate");
    assert!(matches!(
        rig.app().dictation.state,
        DictationState::Recording { .. }
    ));
    assert!(is_built(&rig, "composer-dictate-cancel"));

    // Click stop to transcribe and insert into the New Session draft.
    rig.click("composer-dictate");
    assert_eq!(rig.app().dictation.state, DictationState::Idle);
    assert!(rig.says("Add a regression test for the retry loop."));
}

#[test]
fn captain_composer_dictation_button_is_opt_in_and_inserts_transcript() {
    let mut rig = rig_at("captain/chat");
    assert!(!is_built(&rig, "composer-dictate"));

    rig.update(|app, tx| {
        app.apply(
            SettingsCommand::Hex(Box::new(HexSettings { enabled: true })),
            tx,
        );
    });
    assert!(is_built(&rig, "composer-dictate"));

    rig.click("composer-dictate");
    assert!(matches!(
        rig.app().dictation.state,
        DictationState::Recording { .. }
    ));

    rig.click("composer-dictate");
    assert_eq!(rig.app().dictation.state, DictationState::Idle);
    assert!(rig.says("Add a regression test for the retry loop."));
}
