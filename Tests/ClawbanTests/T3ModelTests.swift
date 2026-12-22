import SQLite3
import XCTest
@testable import Clawban

final class T3ModelTests: XCTestCase {
    func testParseModelSelection() {
        XCTAssertEqual(T3Client.parseModelSelection(#"{"instanceId":"cursor","model":"auto-smart"}"#),
                       T3ModelChoice(provider: "cursor", model: "auto-smart"))
        XCTAssertNil(T3Client.parseModelSelection(nil))
        XCTAssertNil(T3Client.parseModelSelection("null"))
        XCTAssertNil(T3Client.parseModelSelection(#"{"instanceId":"cursor"}"#))
        XCTAssertNil(T3Client.parseModelSelection("not json"))
    }

    func testParseLastUsedModelTakesNewestThreadWithAModel() {
        let json = #"[{"threadId":"a"},{"threadId":"b","providerInstanceId":"codex","model":"gpt-x"},{"threadId":"c","providerInstanceId":"claudeAgent","model":"m"}]"#
        XCTAssertEqual(T3Client.parseLastUsedModel(threadListJSON: json), T3ModelChoice(provider: "codex", model: "gpt-x"))
        XCTAssertNil(T3Client.parseLastUsedModel(threadListJSON: "[]"))
        XCTAssertNil(T3Client.parseLastUsedModel(threadListJSON: "garbage"))
    }

    func testChooseModelFallbackOrder() {
        let d = T3ModelChoice(provider: "d", model: "d")
        let l = T3ModelChoice(provider: "l", model: "l")
        XCTAssertEqual(T3Client.chooseModel(projectDefault: d, lastUsed: l), d)
        XCTAssertEqual(T3Client.chooseModel(projectDefault: nil, lastUsed: l), l)
        XCTAssertEqual(T3Client.chooseModel(projectDefault: nil, lastUsed: nil), T3Client.fallbackModel)
        XCTAssertEqual(T3Client.fallbackModel, T3ModelChoice(provider: "claudeAgent", model: "claude-opus-5-5"))
    }

    func testUserSettingNeedsBothFields() {
        let d = UserDefaults(suiteName: "t3model-\(UUID())")!
        XCTAssertNil(T3Client.userModelSetting(d))
        d.set("codex", forKey: "t3Provider")
        XCTAssertNil(T3Client.userModelSetting(d))
        d.set(" gpt-x ", forKey: "t3Model")
        XCTAssertEqual(T3Client.userModelSetting(d), T3ModelChoice(provider: "codex", model: "gpt-x"))
    }

    func testConfiguredModelOrderIsBoardThenRoleThenDefault() {
        let d = UserDefaults(suiteName: "t3model-\(UUID())")!
        var board = Board(name: "B", columns: [])
        XCTAssertNil(T3Client.configuredModel(for: .agent, board: board, defaults: d))
        d.set("codex", forKey: "t3Provider")
        d.set("gpt-x", forKey: "t3Model")
        XCTAssertEqual(T3Client.configuredModel(for: .agent, board: board, defaults: d), T3ModelChoice(provider: "codex", model: "gpt-x"))
        d.set("opencode/anthropic/m", forKey: T3ThreadRole.agent.defaultsKey)
        XCTAssertEqual(T3Client.configuredModel(for: .agent, board: board, defaults: d),
                       T3ModelChoice(provider: "opencode", model: "anthropic/m"))
        XCTAssertEqual(T3Client.configuredModel(for: .mate, board: board, defaults: d)?.model, "gpt-x")
        let own = T3ModelChoice(provider: "claudeAgent", model: "own")
        board.models = BoardModels(agent: own)
        XCTAssertEqual(T3Client.configuredModel(for: .agent, board: board, defaults: d), own)
        XCTAssertEqual(T3Client.configuredModel(for: .minion, board: board, defaults: d)?.model, "gpt-x")
    }

    func testBoardModelsSurviveEncodingAndOlderBoardsDecode() throws {
        var board = Board(name: "B", columns: [])
        let old = try JSONDecoder().decode(Board.self, from: JSONEncoder().encode(board))
        XCTAssertNil(old.models)
        board.models = BoardModels(minion: T3ModelChoice(provider: "codex", model: "x"))
        XCTAssertEqual(try JSONDecoder().decode(Board.self, from: JSONEncoder().encode(board)).models, board.models)
    }

    // MARK: T3's model list

    private func snapshot(_ id: String, enabled: Bool = true) -> Data {
        Data(#"{"instanceId":"\#(id)","displayName":"Name \#(id)","enabled":\#(enabled),"models":[{"slug":"big-1","name":"Big 1","aliases":["big"]},{"slug":"old-1","name":"Old 1"}]}"#.utf8)
    }

    func testLoadReadsEnabledProvidersAndHiddenModels() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("t3caches-\(UUID())")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        try snapshot("a").write(to: dir.appendingPathComponent("a.json"))
        try snapshot("b", enabled: false).write(to: dir.appendingPathComponent("b.json"))
        try Data(#"{"version":"1"}"#.utf8).write(to: dir.appendingPathComponent("probe.json"))
        let settings = dir.appendingPathComponent("settings")
        try Data(#"{"providerModelPreferences":{"a":{"hiddenModels":["old-1"]}}}"#.utf8).write(to: settings)
        let found = T3Models.load(caches: dir, settings: settings)
        XCTAssertEqual(found.map(\.id), ["a"])
        XCTAssertEqual(found.first?.name, "Name a")
        XCTAssertEqual(found.first?.models.map(\.hidden), [false, true])
        XCTAssertTrue(T3Models.load(caches: dir.appendingPathComponent("none"), settings: settings).isEmpty)
    }

    func testProviderLabelAddsTheIDOnlyWhenNamesClash() {
        let a = T3Provider(id: "claudeAgent", name: "Claude", models: []), b = T3Provider(id: "work", name: "Claude", models: [])
        XCTAssertEqual(T3Models.label(of: a, in: [a]), "Claude")
        XCTAssertEqual(T3Models.label(of: b, in: [a, b]), "Claude (work)")
    }

    func testResolveModel() throws {
        let a = try XCTUnwrap(T3Models.provider(snapshotJSON: snapshot("a"), hidden: ["a": ["old-1"]]))
        let b = try XCTUnwrap(T3Models.provider(snapshotJSON: snapshot("b")))
        let big = T3ModelChoice(provider: "a", model: "big-1")
        for name in ["big-1", "BIG 1", "big", "a/big-1"] {
            XCTAssertEqual(try T3Models.resolve(model: name, provider: nil, in: [a]), big)
        }
        XCTAssertEqual(try T3Models.resolve(model: "old-1", provider: nil, in: [a]).model, "old-1", "Hidden ones work by name")
        XCTAssertEqual(try T3Models.resolve(model: "big", provider: "A", in: [a, b]), big)
        XCTAssertThrowsError(try T3Models.resolve(model: "big", provider: nil, in: [a, b])) {
            XCTAssertTrue($0.localizedDescription.contains("a, b"))
        }
        XCTAssertThrowsError(try T3Models.resolve(model: "nope", provider: nil, in: [a])) {
            XCTAssertTrue($0.localizedDescription.contains("a: big-1."), "Lists what's available, without hidden models")
        }
        XCTAssertThrowsError(try T3Models.resolve(model: "x", provider: nil, in: []))
        XCTAssertEqual(try T3Models.resolve(model: "x", provider: "p", in: []), T3ModelChoice(provider: "p", model: "x"))
    }

    @MainActor func testAgentModelArguments() throws {
        XCTAssertNil(try ToolRouter.agentModel([:], providers: []))
        XCTAssertNil(try ToolRouter.agentModel(["model": " "], providers: []))
        XCTAssertThrowsError(try ToolRouter.agentModel(["provider": "p"], providers: []))
        XCTAssertEqual(try ToolRouter.agentModel(["provider": "p", "model": "x"], providers: []), T3ModelChoice(provider: "p", model: "x"))
    }

    func testStartedThreadIDKeepsPrefix() {
        XCTAssertEqual(T3Client.parseStartedThread(#"{"threadId":"mcp:60b60ac5-964a-4c5a-90be-0ecce3431b63","link":"https://x/y"}"#)?.id,
                       "mcp:60b60ac5-964a-4c5a-90be-0ecce3431b63")
        XCTAssertEqual(T3Client.parseStartedThread("Started thread mcp:60b60ac5-964a-4c5a-90be-0ecce3431b63 ok")?.id,
                       "mcp:60b60ac5-964a-4c5a-90be-0ecce3431b63")
        XCTAssertEqual(T3Client.parseStartedThread("id 60b60ac5-964a-4c5a-90be-0ecce3431b63")?.id,
                       "60b60ac5-964a-4c5a-90be-0ecce3431b63")
        XCTAssertNil(T3Client.parseStartedThread("nothing"))
    }

    /// Reads real T3 data (no thread is started); skipped when T3 isn't installed.
    func testResolveInternalAppsAgainstRealData() async throws {
        try XCTSkipUnless(T3Client.isInstalled)
        let id = "644a018d-3126-461d-ab8b-8f1dab61d297"
        let choice = await T3Client.resolveModel(projectID: id)
        print("RESOLVED internal-apps: projectDefault=\(String(describing: T3Client.projectDefaultModel(projectID: id))) -> \(choice)")
        XCTAssertFalse(choice.provider.isEmpty); XCTAssertFalse(choice.model.isEmpty)
    }

    // MARK: Model options & thinking level

    func testParseOptionDescriptorsAndReasoningSelection() throws {
        let agyJSON = Data("""
        {
          "instanceId": "antigravity",
          "displayName": "Antigravity",
          "enabled": true,
          "models": [
            {
              "slug": "gemini-4-neon",
              "name": "Gemini 4 Neon",
              "capabilities": {
                "optionDescriptors": [
                  {
                    "id": "thought_level",
                    "label": "Thinking Level",
                    "type": "select",
                    "role": "reasoning",
                    "currentValue": "high",
                    "options": [
                      {"id": "low", "label": "Low"},
                      {"id": "medium", "label": "Medium"},
                      {"id": "high", "label": "High"},
                      {"id": "xhigh", "label": "Extra"}
                    ]
                  }
                ]
              }
            },
            {
              "slug": "gemini-4-carbon",
              "name": "Gemini 4 Carbon",
              "capabilities": {
                "optionDescriptors": [
                  {
                    "id": "thought_level",
                    "label": "Thinking Level",
                    "type": "select",
                    "role": "reasoning",
                    "currentValue": "high",
                    "options": [
                      {"id": "low", "label": "Low"},
                      {"id": "medium", "label": "Medium"},
                      {"id": "high", "label": "High"}
                    ]
                  }
                ]
              }
            },
            {
              "slug": "orchestrator",
              "name": "Orchestrator",
              "capabilities": {"optionDescriptors": []}
            }
          ]
        }
        """.utf8)
        let claudeJSON = Data("""
        {
          "instanceId": "claudeAgent",
          "displayName": "Claude",
          "enabled": true,
          "models": [
            {
              "slug": "claude-opus-5-5",
              "name": "Claude Opus 5.5",
              "capabilities": {
                "optionDescriptors": [
                  {
                    "id": "effort",
                    "label": "Reasoning",
                    "type": "select",
                    "promptInjectedValues": ["ultrathink"],
                    "options": [
                      {"id": "low", "label": "Low"},
                      {"id": "medium", "label": "Medium", "isDefault": true},
                      {"id": "high", "label": "High"},
                      {"id": "xhigh", "label": "Extra High"},
                      {"id": "ultrathink", "label": "Ultrathink"}
                    ]
                  },
                  {"id": "fastMode", "label": "Fast Mode", "type": "boolean"}
                ]
              }
            },
            {
              "slug": "claude-haiku-4-5",
              "name": "Claude Haiku 4.5",
              "capabilities": {
                "optionDescriptors": [
                  {"id": "thinking", "label": "Thinking", "type": "boolean"}
                ]
              }
            }
          ]
        }
        """.utf8)

        let agy = try XCTUnwrap(T3Models.provider(snapshotJSON: agyJSON))
        let claude = try XCTUnwrap(T3Models.provider(snapshotJSON: claudeJSON))
        let providers = [agy, claude]

        let neon = try XCTUnwrap(T3Models.model(for: .init(provider: "antigravity", model: "gemini-4-neon"), in: providers))
        let neonReasoning = try XCTUnwrap(T3Models.reasoningDescriptor(for: neon))
        XCTAssertEqual(neonReasoning.id, "thought_level")
        XCTAssertEqual(neonReasoning.selectableOptions.map(\.id), ["low", "medium", "high", "xhigh"])

        // Default from descriptor currentValue when thread has no explicit options.
        let neonSel = T3ThreadModelSelection(provider: "antigravity", model: "gemini-4-neon")
        XCTAssertEqual(T3Models.effectiveOptionValue(for: neonReasoning, selection: neonSel), .string("high"))
        XCTAssertEqual(T3Models.reasoningLabel(for: neonReasoning, value: .string("xhigh")), "Extra")

        // Model with no reasoning descriptor returns nil.
        let orch = try XCTUnwrap(T3Models.model(for: .init(provider: "antigravity", model: "orchestrator"), in: providers))
        XCTAssertNil(T3Models.reasoningDescriptor(for: orch))

        // Claude effort filters out promptInjectedValues and falls back to isDefault.
        let opus = try XCTUnwrap(T3Models.model(for: .init(provider: "claudeAgent", model: "claude-opus-5-5"), in: providers))
        let opusReasoning = try XCTUnwrap(T3Models.reasoningDescriptor(for: opus))
        XCTAssertEqual(opusReasoning.id, "effort")
        XCTAssertEqual(opusReasoning.selectableOptions.map(\.id), ["low", "medium", "high", "xhigh"])
        let opusUnset = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-opus-5-5")
        XCTAssertEqual(T3Models.effectiveOptionValue(for: opusReasoning, selection: opusUnset), .string("medium"))
        let opusReported = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-opus-5-5",
                                                  options: [.init(id: "effort", value: .string("high"))])
        XCTAssertEqual(T3Models.effectiveOptionValue(for: opusReasoning, selection: opusUnset, reported: opusReported), .string("high"))
        let opusUltra = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-opus-5-5",
                                               options: [.init(id: "effort", value: .string("ultrathink"))])
        XCTAssertEqual(T3Models.effectiveOptionValue(for: opusReasoning, selection: opusUltra), .string("medium"))

        // Boolean thinking fallback (e.g. Claude Haiku 4.5).
        let haiku = try XCTUnwrap(T3Models.model(for: .init(provider: "claudeAgent", model: "claude-haiku-4-5"), in: providers))
        let haikuReasoning = try XCTUnwrap(T3Models.reasoningDescriptor(for: haiku))
        XCTAssertEqual(haikuReasoning.kind, .boolean)
        let haikuSel = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-haiku-4-5")
        XCTAssertEqual(T3Models.effectiveOptionValue(for: haikuReasoning, selection: haikuSel), .bool(false))
        XCTAssertEqual(T3Models.reasoningLabel(for: haikuReasoning, value: .bool(false)), "No thinking")
        XCTAssertEqual(T3Models.reasoningLabel(for: haikuReasoning, value: .bool(true)), "Thinking")

        // Switching models keeps compatible options and drops incompatible ones.
        let neonXHigh = T3ThreadModelSelection(provider: "antigravity", model: "gemini-4-neon",
                                               options: [.init(id: "thought_level", value: .string("xhigh"))])
        let switchedCarbon = T3Models.switchingModel(from: neonXHigh, to: .init(provider: "antigravity", model: "gemini-4-carbon"), in: providers)
        XCTAssertEqual(switchedCarbon.options, [], "Carbon does not support xhigh, so it resets to Carbon's default")

        let neonMed = T3ThreadModelSelection(provider: "antigravity", model: "gemini-4-neon",
                                             options: [.init(id: "thought_level", value: .string("medium"))])
        let switchedCarbonMed = T3Models.switchingModel(from: neonMed, to: .init(provider: "antigravity", model: "gemini-4-carbon"), in: providers)
        XCTAssertEqual(switchedCarbonMed.options, [.init(id: "thought_level", value: .string("medium"))], "Compatible option value is kept")

        let switchedClaude = T3Models.switchingModel(from: neonMed, to: .init(provider: "claudeAgent", model: "claude-opus-5-5"), in: providers)
        XCTAssertEqual(switchedClaude.provider, "claudeAgent")
        XCTAssertEqual(switchedClaude.options, [], "Cross-provider switch drops options from the previous provider")

        // settingOption preserves unrelated options.
        let withFast = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-opus-5-5",
                                              options: [.init(id: "fastMode", value: .bool(true))])
        let updated = T3Models.settingOption("effort", value: .string("high"), on: withFast)
        XCTAssertEqual(updated.optionValue(for: "fastMode"), .bool(true))
        XCTAssertEqual(updated.optionValue(for: "effort"), .string("high"))
        let updatedAgain = T3Models.settingOption("effort", value: .string("low"), on: updated)
        XCTAssertEqual(updatedAgain.options.count, 2)
        XCTAssertEqual(updatedAgain.optionValue(for: "effort"), .string("low"))
    }

    func testParseThreadModelSelectionArrayAndLegacyObject() throws {
        let arrayJSON = #"{"instanceId":"codex","model":"gpt-6.3-astra","options":[{"id":"reasoningEffort","value":"high"},{"id":"fastMode","value":true}]}"#
        let parsed = try XCTUnwrap(T3Models.parseThreadModelSelection(json: arrayJSON))
        XCTAssertEqual(parsed.provider, "codex")
        XCTAssertEqual(parsed.model, "gpt-6.3-astra")
        XCTAssertEqual(parsed.optionValue(for: "reasoningEffort"), .string("high"))
        XCTAssertEqual(parsed.optionValue(for: "fastMode"), .bool(true))

        let legacyJSON = #"{"provider":"cursor","model":"grok-4.6","options":{"effort":"xhigh","fastMode":false}}"#
        let legacy = try XCTUnwrap(T3Models.parseThreadModelSelection(json: legacyJSON))
        XCTAssertEqual(legacy.provider, "cursor")
        XCTAssertEqual(legacy.optionValue(for: "effort"), .string("xhigh"))
        XCTAssertEqual(legacy.optionValue(for: "fastMode"), .bool(false))
    }

    @MainActor func testMateChatSetModelSelectionUpdatesAndRevertsOnFailure() async {
        let initial = T3ThreadModelSelection(provider: "antigravity", model: "gemini-4-neon",
                                             options: [.init(id: "thought_level", value: .string("high"))])
        let next = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-opus-5-5")
        let chat = MateChat(threadID: "th-model-test")
        chat.loadModelSelection(initial)

        final class Box: @unchecked Sendable {
            var calls: [(T3ThreadModelSelection, String?, String)] = []
            var shouldFail = false
        }
        let box = Box()
        chat.modelSelectionUpdater = { sel, prev, tid in
            box.calls.append((sel, prev, tid))
            if box.shouldFail { throw T3Error(message: "rejected by server") }
        }

        // Same selection is a no-op.
        await chat.setModelSelection(initial)
        XCTAssertTrue(box.calls.isEmpty)

        // Successful switch updates selection and passes previous provider.
        await chat.setModelSelection(next)
        XCTAssertEqual(chat.modelSelection, next)
        XCTAssertNil(chat.error)
        XCTAssertEqual(box.calls.count, 1)
        XCTAssertEqual(box.calls[0].0, next)
        XCTAssertEqual(box.calls[0].1, "antigravity")
        XCTAssertEqual(box.calls[0].2, "th-model-test")

        // Failed update reverts selection and surfaces error.
        box.shouldFail = true
        let failedTarget = T3ThreadModelSelection(provider: "codex", model: "gpt-6.3-astra")
        await chat.setModelSelection(failedTarget)
        XCTAssertEqual(chat.modelSelection, next)
        XCTAssertTrue(chat.error?.contains("rejected by server") == true)
    }

    func testStartThreadArgumentsIncludeModelAndOptions() {
        let model = T3ModelChoice(provider: "antigravity", model: "gemini-4-neon")
        let plain = T3Client.startThreadArguments(
            projectID: "proj-1",
            title: "[🦞 App] Fix bug",
            baseBranch: "main",
            branch: "clawban/fix-bug",
            model: model
        )
        XCTAssertEqual(plain, [
            "thread", "start", "--json",
            "--title", "[🦞 App] Fix bug",
            "--worktree", "main",
            "--branch", "clawban/fix-bug",
            "--provider", "antigravity",
            "--model", "gemini-4-neon",
            "proj-1", "-",
        ])

        let withOptions = T3Client.startThreadArguments(
            projectID: "proj-1",
            title: nil,
            baseBranch: nil,
            branch: nil,
            model: model,
            modelOptions: [
                .init(id: "thought_level", value: .string("xhigh")),
                .init(id: "fastMode", value: .bool(true)),
                .init(id: "thinking", value: .bool(false)),
            ]
        )
        XCTAssertEqual(withOptions, [
            "thread", "start", "--json",
            "--provider", "antigravity",
            "--model", "gemini-4-neon",
            "--option", "thought_level=xhigh",
            "--option", "fastMode=true",
            "--option", "thinking=false",
            "proj-1", "-",
        ])
    }

    func testProjectDefaultModelSelectionPreservesOptionsFromSQLite() throws {
        let path = FileManager.default.temporaryDirectory.appendingPathComponent("claw-proj-default-\(UUID()).sqlite").path
        defer { try? FileManager.default.removeItem(atPath: path) }
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(path, &db), SQLITE_OK)
        defer { sqlite3_close(db) }
        let sql = """
            CREATE TABLE projection_projects (project_id TEXT PRIMARY KEY, default_model_selection_json TEXT);
            INSERT INTO projection_projects VALUES ('p-1', '{"instanceId":"claudeAgent","model":"claude-opus-5-5","options":[{"id":"effort","value":"high"}]}');
            INSERT INTO projection_projects VALUES ('p-empty', NULL);
            """
        XCTAssertEqual(sqlite3_exec(db, sql, nil, nil, nil), SQLITE_OK)

        let sel = try XCTUnwrap(T3Client.projectDefaultModelSelection(projectID: "p-1", dbPath: path))
        XCTAssertEqual(sel.provider, "claudeAgent")
        XCTAssertEqual(sel.model, "claude-opus-5-5")
        XCTAssertEqual(sel.options, [.init(id: "effort", value: .string("high"))])
        XCTAssertNil(T3Client.projectDefaultModelSelection(projectID: "p-empty", dbPath: path))
        XCTAssertNil(T3Client.projectDefaultModelSelection(projectID: "p-missing", dbPath: path))
    }
}
