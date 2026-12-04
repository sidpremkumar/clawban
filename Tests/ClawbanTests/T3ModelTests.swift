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
        let s = T3ModelChoice(provider: "s", model: "s"), d = T3ModelChoice(provider: "d", model: "d")
        let l = T3ModelChoice(provider: "l", model: "l")
        XCTAssertEqual(T3Client.chooseModel(projectDefault: d, lastUsed: l, userSetting: nil), d)
        XCTAssertEqual(T3Client.chooseModel(projectDefault: nil, lastUsed: l, userSetting: nil), l)
        XCTAssertEqual(T3Client.chooseModel(projectDefault: d, lastUsed: l, userSetting: s), s)
        XCTAssertEqual(T3Client.chooseModel(projectDefault: nil, lastUsed: nil, userSetting: nil), T3Client.fallbackModel)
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
}
