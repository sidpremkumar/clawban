use serde_json::json;

use super::*;
use crate::t3::fixture::TestHome;

fn model(provider: &str, model: &str) -> ThreadModel {
    ThreadModel {
        provider: provider.to_owned(),
        model: model.to_owned(),
    }
}

fn pick(id: &str) -> OptionValue {
    OptionValue::Choice(id.to_owned())
}

fn selection(provider: &str, slug: &str, options: &[(&str, OptionValue)]) -> ModelSelection {
    let option = |(id, value): &(&str, OptionValue)| OptionSelection {
        id: (*id).to_owned(),
        value: value.clone(),
    };
    ModelSelection {
        model: model(provider, slug),
        options: options.iter().map(option).collect(),
    }
}

#[test]
fn parses_a_model_selection() {
    let cursor = ModelSelection::from_json(r#"{"instanceId":"cursor","model":"auto-smart"}"#);
    assert_eq!(cursor, Some(selection("cursor", "auto-smart", &[])));
    for partial in ["", "null", r#"{"instanceId":"cursor"}"#, "not json"] {
        assert_eq!(ModelSelection::from_json(partial), None, "{partial}");
    }
}

#[test]
fn parses_options_as_a_list_and_as_older_versions_wrote_them() {
    let list = r#"{"instanceId":"codex","model":"gpt-6.3-astra","options":[{"id":"reasoningEffort","value":"high"},{"id":"fastMode","value":true}]}"#;
    let list = ModelSelection::from_json(list).unwrap();
    assert_eq!(list.model, model("codex", "gpt-6.3-astra"));
    assert_eq!(list.option("reasoningEffort"), Some(&pick("high")));
    assert_eq!(list.option("fastMode"), Some(&OptionValue::Switch(true)));

    let older =
        r#"{"provider":"cursor","model":"grok-4.6","options":{"effort":"xhigh","fastMode":false}}"#;
    let older = ModelSelection::from_json(older).unwrap();
    assert_eq!(older.model.provider, "cursor");
    assert_eq!(older.option("effort"), Some(&pick("xhigh")));
    assert_eq!(older.option("fastMode"), Some(&OptionValue::Switch(false)));
}

#[test]
fn the_automatic_model_is_the_projects_then_the_last_used() {
    let project = selection("d", "d", &[("effort", pick("high"))]);
    let last = model("l", "l");
    assert_eq!(choose(Some(project.clone()), Some(last.clone())), project);
    assert_eq!(choose(None, Some(last.clone())), last.into());
    assert_eq!(
        choose(None, None),
        selection("claudeAgent", "claude-opus-5-5", &[])
    );
}

#[test]
fn a_stored_model_needs_both_parts() {
    assert_eq!(parse_stored("codex"), None);
    assert_eq!(parse_stored("codex/ "), None);
    assert_eq!(parse_stored("codex/ gpt-x "), Some(model("codex", "gpt-x")));
    let nested = Some(model("opencode", "anthropic/m"));
    assert_eq!(parse_stored("opencode/anthropic/m"), nested);
}

#[test]
fn the_configured_model_is_the_boards_then_the_roles_then_the_default() {
    let default = model("codex", "gpt-x");
    let mut settings = ByRole::default();
    let role = ThreadRole::Agent;
    assert_eq!(configured(role, None, &settings, None), None);
    assert_eq!(
        configured(role, None, &settings, Some(&default)),
        Some(&default)
    );
    let for_agents = model("opencode", "anthropic/m");
    settings.agent = Some(for_agents.clone());
    assert_eq!(
        configured(role, None, &settings, Some(&default)),
        Some(&for_agents)
    );
    let captain = configured(ThreadRole::Captain, None, &settings, Some(&default));
    assert_eq!(captain, Some(&default));
    let own = ByRole {
        agent: Some(model("claudeAgent", "own")),
        ..ByRole::default()
    };
    let of_board = |role| configured(role, Some(&own), &settings, Some(&default));
    assert_eq!(of_board(role), own.agent.as_ref());
    assert_eq!(of_board(ThreadRole::Minion), Some(&default));
}

fn snapshot(id: &str, enabled: bool) -> String {
    json!({"instanceId": id, "displayName": format!("Name {id}"), "enabled": enabled, "models": [
        {"slug": "big-1", "name": "Big 1", "aliases": ["big"]}, {"slug": "old-1", "name": "Old 1"}]})
    .to_string()
}

#[test]
fn loads_the_providers_that_are_on_and_what_the_user_hid() {
    let home = TestHome::new();
    assert!(load(&home.paths()).is_empty());
    home.write("caches/a.json", &snapshot("a", true));
    home.write("caches/b.json", &snapshot("b", false));
    home.write("caches/probe.json", r#"{"version":"1"}"#);
    let settings = r#"{"providerModelPreferences":{"a":{"hiddenModels":["old-1"]}}}"#;
    home.write("userdata/settings.json", settings);
    let found = load(&home.paths());
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].id.as_str(), found[0].name.as_str()),
        ("a", "Name a")
    );
    let hidden: Vec<_> = found[0].models.iter().map(|model| model.hidden).collect();
    assert_eq!(hidden, [false, true]);
}

#[test]
fn a_provider_shows_its_id_only_when_names_clash() {
    let provider = |id: &str| Provider {
        id: id.to_owned(),
        name: "Claude".to_owned(),
        models: Vec::new(),
    };
    let both = [provider("claudeAgent"), provider("work")];
    assert_eq!(both[0].label(&both[..1]), "Claude");
    assert_eq!(both[1].label(&both), "Claude (work)");
}

#[test]
fn finds_the_model_someone_names() {
    let hidden = HashMap::from([("a".to_owned(), HashSet::from(["old-1".to_owned()]))]);
    let a = Provider::from_json(&snapshot("a", true), &hidden).unwrap();
    let b = Provider::from_json(&snapshot("b", true), &HashMap::new()).unwrap();
    let only = [a.clone()];
    let both = [a, b];
    let big = Ok(model("a", "big-1"));
    for name in ["big-1", "BIG 1", "big", "a/big-1"] {
        assert_eq!(resolve(name, None, &only), big, "{name}");
    }
    assert_eq!(
        resolve("old-1", None, &only),
        Ok(model("a", "old-1")),
        "hidden"
    );
    assert_eq!(resolve("big", Some("A"), &both), big);
    let error = |result: Result<ThreadModel, ModelError>| result.unwrap_err().to_string();
    assert!(error(resolve("big", None, &both)).contains("a, b"));
    let unknown = error(resolve("nope", None, &only));
    assert!(
        unknown.contains("a: big-1."),
        "without the hidden one: {unknown}"
    );
    assert_eq!(resolve("x", None, &[]), Err(ModelError::NoProviders));
    assert_eq!(resolve("x", Some("p"), &[]), Ok(model("p", "x")));
}

fn providers() -> Vec<Provider> {
    let level = |ids: &[(&str, &str)]| {
        let choices: Vec<_> = ids
            .iter()
            .map(|(id, label)| json!({"id": id, "label": label}))
            .collect();
        json!({"optionDescriptors": [{"id": "thought_level", "label": "Thinking Level", "type": "select",
               "role": "reasoning", "currentValue": "high", "options": choices}]})
    };
    let three = [("low", "Low"), ("medium", "Medium"), ("high", "High")];
    let four = [three[0], three[1], three[2], ("xhigh", "Extra")];
    let antigravity = json!({"instanceId": "antigravity", "displayName": "Antigravity", "enabled": true, "models": [
        {"slug": "gemini-4-neon", "name": "Gemini 4 Neon", "capabilities": level(&four)},
        {"slug": "gemini-4-carbon", "name": "Gemini 4 Carbon", "capabilities": level(&three)},
        {"slug": "orchestrator", "name": "Orchestrator", "capabilities": {"optionDescriptors": []}},
    ]});
    let claude = json!({"instanceId": "claudeAgent", "displayName": "Claude", "enabled": true, "models": [
        {"slug": "claude-opus-5-5", "name": "Claude Opus 5.5", "capabilities": {"optionDescriptors": [
            {"id": "effort", "label": "Reasoning", "type": "select", "promptInjectedValues": ["ultrathink"], "options": [
                {"id": "low", "label": "Low"}, {"id": "medium", "label": "Medium", "isDefault": true},
                {"id": "high", "label": "High"}, {"id": "xhigh", "label": "Extra High"},
                {"id": "ultrathink", "label": "Ultrathink"}]},
            {"id": "fastMode", "label": "Fast Mode", "type": "boolean"}]}},
        {"slug": "claude-haiku-4-5", "name": "Claude Haiku 4.5", "capabilities": {"optionDescriptors": [
            {"id": "thinking", "label": "Thinking", "type": "boolean"}]}},
    ]});
    [antigravity, claude]
        .iter()
        .map(|json| Provider::from_json(&json.to_string(), &HashMap::new()).unwrap())
        .collect()
}

#[test]
fn how_hard_a_model_thinks() {
    let providers = providers();
    let reasoning = |provider, slug| {
        let found = find_model(&model(provider, slug), &providers).unwrap();
        found.reasoning()
    };
    let ids = |option: &ModelOption| -> Vec<String> {
        option
            .choices()
            .iter()
            .map(|choice| choice.id.clone())
            .collect()
    };
    let neon = reasoning("antigravity", "gemini-4-neon").unwrap();
    assert_eq!(neon.id, "thought_level");
    assert_eq!(ids(neon), ["low", "medium", "high", "xhigh"]);
    let unset = selection("antigravity", "gemini-4-neon", &[]);
    assert_eq!(neon.effective(Some(&unset), None), Some(pick("high")));
    assert_eq!(neon.value_label(Some(&pick("xhigh"))), "Extra");
    assert_eq!(reasoning("antigravity", "orchestrator"), None);

    let opus = reasoning("claudeAgent", "claude-opus-5-5").unwrap();
    assert_eq!(opus.id, "effort");
    assert_eq!(ids(opus), ["low", "medium", "high", "xhigh"]);
    let with = |options: &[_]| selection("claudeAgent", "claude-opus-5-5", options);
    let unset = with(&[]);
    assert_eq!(opus.effective(Some(&unset), None), Some(pick("medium")));
    let reported = with(&[("effort", pick("high"))]);
    assert_eq!(
        opus.effective(Some(&unset), Some(&reported)),
        Some(pick("high"))
    );
    let in_prompt = with(&[("effort", pick("ultrathink"))]);
    assert_eq!(opus.effective(Some(&in_prompt), None), Some(pick("medium")));

    let haiku = reasoning("claudeAgent", "claude-haiku-4-5").unwrap();
    assert_eq!(haiku.kind, OptionKind::Switch);
    let unset = selection("claudeAgent", "claude-haiku-4-5", &[]);
    let off = OptionValue::Switch(false);
    assert_eq!(haiku.effective(Some(&unset), None), Some(off.clone()));
    assert_eq!(haiku.value_label(Some(&off)), "No thinking");
    assert_eq!(
        haiku.value_label(Some(&OptionValue::Switch(true))),
        "Thinking"
    );
}

#[test]
fn switching_models_keeps_the_options_that_fit() {
    let providers = providers();
    let neon = |level| {
        selection(
            "antigravity",
            "gemini-4-neon",
            &[("thought_level", pick(level))],
        )
    };
    let to_carbon = |from: ModelSelection| {
        from.switched_to(model("antigravity", "gemini-4-carbon"), &providers)
            .options
    };
    assert!(to_carbon(neon("xhigh")).is_empty(), "Carbon has no xhigh");
    assert_eq!(to_carbon(neon("medium")), neon("medium").options);
    let claude = model("claudeAgent", "claude-opus-5-5");
    let claude = neon("medium").switched_to(claude, &providers);
    assert_eq!(claude, selection("claudeAgent", "claude-opus-5-5", &[]));

    let on = OptionValue::Switch(true);
    let mut fast = selection(
        "claudeAgent",
        "claude-opus-5-5",
        &[("fastMode", on.clone())],
    );
    fast.set_option("effort", pick("high"));
    fast.set_option("effort", pick("low"));
    assert_eq!(fast.option("fastMode"), Some(&on));
    assert_eq!(fast.option("effort"), Some(&pick("low")));
    assert_eq!(fast.options.len(), 2);
}
