import XCTest
@testable import Clawban

final class T3ServerTests: XCTestCase {
    func testSendNowCommandSteersTheRunningTurn() {
        let c = T3Server.sendNowCommand(threadID: "th-1", message: "Stop", commandID: "c1", messageID: "m1")
        XCTAssertEqual(c["type"] as? String, "message.dispatch")
        XCTAssertEqual(c["threadId"] as? String, "th-1")
        XCTAssertEqual(c["messageId"] as? String, "m1")
        XCTAssertEqual(c["text"] as? String, "Stop")
        XCTAssertEqual(c["deliveryIntent"] as? String, "steer")
        XCTAssertEqual(c["createdBy"] as? String, "agent")
        XCTAssertNoThrow(try T3Server.dispatchFrame(command: c, requestID: "1"))
    }

    func testSettleAndUnsettleCommands() {
        let settle = T3Server.settleCommand(threadID: "th-1", settled: true, commandID: "c1")
        XCTAssertEqual(settle["type"] as? String, "thread.settle")
        XCTAssertEqual(settle["threadId"] as? String, "th-1")
        XCTAssertEqual(settle["commandId"] as? String, "c1")
        XCTAssertNil(settle["reason"])

        let unsettle = T3Server.settleCommand(threadID: "th-1", settled: false, commandID: "c2")
        XCTAssertEqual(unsettle["type"] as? String, "thread.unsettle")
        XCTAssertEqual(unsettle["reason"] as? String, "user")
    }

    func testTitleCommands() throws {
        let set = T3Server.titleCommand(threadID: "th-1", title: "[🦞 Work] Fix it", commandID: "c1")
        XCTAssertEqual(set["type"] as? String, "thread.metadata.update")
        XCTAssertEqual(set["threadId"] as? String, "th-1")
        XCTAssertEqual(set["commandId"] as? String, "c1")
        XCTAssertEqual(set["title"] as? String, "[🦞 Work] Fix it")
        XCTAssertNil(set["regenerateTitle"])
        XCTAssertEqual(Set(set.keys), ["type", "commandId", "threadId", "title"])

        let regen = T3Server.titleCommand(threadID: "th-1", title: nil, regenerate: true, commandID: "c2")
        XCTAssertEqual(regen["type"] as? String, "thread.metadata.update")
        XCTAssertEqual(regen["regenerateTitle"] as? Bool, true)
        XCTAssertNil(regen["title"])

        // It survives the trip through a dispatch frame as JSON.
        let frame = try T3Server.dispatchFrame(command: regen, requestID: "9")
        let obj = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(frame.utf8)) as? [String: Any])
        let payload = try XCTUnwrap(obj["payload"] as? [String: Any])
        XCTAssertEqual(payload["regenerateTitle"] as? Bool, true)
        XCTAssertEqual(payload["threadId"] as? String, "th-1")
    }

    func testModelSelectionCommandRoutesSameProviderAndProviderSwitch() throws {
        let sameSel = T3ThreadModelSelection(
            provider: "antigravity",
            model: "gemini-4-neon",
            options: [.init(id: "thought_level", value: .string("xhigh"))]
        )
        let same = T3Server.modelSelectionCommand(threadID: "th-1", selection: sameSel, currentProvider: "antigravity", commandID: "c1")
        XCTAssertEqual(same["type"] as? String, "thread.model-selection.set")
        XCTAssertEqual(same["threadId"] as? String, "th-1")
        XCTAssertEqual(same["commandId"] as? String, "c1")
        let sameFrame = try T3Server.dispatchFrame(command: same, requestID: "7")
        let sameObj = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(sameFrame.utf8)) as? [String: Any])
        let samePayload = try XCTUnwrap(sameObj["payload"] as? [String: Any])
        let ms = try XCTUnwrap(samePayload["modelSelection"] as? [String: Any])
        XCTAssertEqual(ms["instanceId"] as? String, "antigravity")
        XCTAssertEqual(ms["model"] as? String, "gemini-4-neon")
        let opts = try XCTUnwrap(ms["options"] as? [[String: Any]])
        XCTAssertEqual(opts.count, 1)
        XCTAssertEqual(opts[0]["id"] as? String, "thought_level")
        XCTAssertEqual(opts[0]["value"] as? String, "xhigh")

        let crossSel = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-opus-5-5")
        let cross = T3Server.modelSelectionCommand(threadID: "th-1", selection: crossSel, currentProvider: "antigravity", commandID: "c2")
        XCTAssertEqual(cross["type"] as? String, "provider.switch")
        let crossMS = try XCTUnwrap(cross["modelSelection"] as? [String: Any])
        XCTAssertNil(crossMS["options"], "Empty options are omitted")
        XCTAssertNoThrow(try T3Server.dispatchFrame(command: cross, requestID: "8"))
    }

    func testDispatchFrame() throws {
        let frame = try T3Server.dispatchFrame(command: ["type": "thread.settle", "threadId": "a"], requestID: "1")
        let obj = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(frame.utf8)) as? [String: Any])
        XCTAssertEqual(obj["_tag"] as? String, "Request")
        XCTAssertEqual(obj["id"] as? String, "1")
        XCTAssertEqual(obj["tag"] as? String, "orchestration.dispatchCommand")
        XCTAssertEqual((obj["payload"] as? [String: Any])?["threadId"] as? String, "a")
        XCTAssertEqual((obj["headers"] as? [Any])?.count, 0)
    }

    func testParseReply() {
        XCTAssertEqual(T3Server.parseReply(#"{"_tag":"Exit","requestId":"1","exit":{"_tag":"Success","value":{"sequence":42}}}"#,
                                           requestID: "1"), .success)
        XCTAssertEqual(T3Server.parseReply(#"[{"_tag":"Chunk"},{"_tag":"Exit","requestId":"1","exit":{"_tag":"Success"}}]"#,
                                           requestID: "1"), .success, "Batched frames")
        let failure = #"{"_tag":"Exit","requestId":"1","exit":{"_tag":"Failure","cause":[{"_tag":"Fail","error":{"message":"No orchestration projection exists for thread x"}}]}}"#
        XCTAssertEqual(T3Server.parseReply(failure, requestID: "1"), .failure("No orchestration projection exists for thread x"))
        XCTAssertNil(T3Server.parseReply(#"{"_tag":"Exit","requestId":"2","exit":{"_tag":"Success"}}"#, requestID: "1"),
                     "Another request's reply")
        XCTAssertNil(T3Server.parseReply(#"{"_tag":"Pong"}"#, requestID: "1"))
        XCTAssertNil(T3Server.parseReply("not json", requestID: "1"))
        if case .failure = T3Server.parseReply(#"{"_tag":"Defect","defect":"boom"}"#, requestID: "1") {} else {
            XCTFail("Defect is a failure")
        }
    }

    func testOriginIsAlwaysLoopback() {
        let json = Data(#"{"host":"0.0.0.0","port":3773,"origin":"http://192.168.1.5:3773"}"#.utf8)
        XCTAssertEqual(T3Server.origin(runtimeJSON: json)?.absoluteString, "http://127.0.0.1:3773")
        XCTAssertEqual(T3Server.origin(runtimeJSON: Data(#"{"origin":"http://127.0.0.1:4000"}"#.utf8))?.absoluteString,
                       "http://127.0.0.1:4000")
        XCTAssertNil(T3Server.origin(runtimeJSON: nil))
        XCTAssertNil(T3Server.origin(runtimeJSON: Data("{}".utf8)))
    }

    func testConnectionFromSession() {
        XCTAssertEqual(T3Server.connection(sessionJSON: Data(#"{"authenticated":true,"scopes":["orchestration:read","orchestration:operate"]}"#.utf8)),
                       .connected)
        if case .rejected = T3Server.connection(sessionJSON: Data(#"{"authenticated":false}"#.utf8)) {} else { XCTFail() }
        if case .rejected = T3Server.connection(sessionJSON: Data(#"{"authenticated":true,"scopes":["orchestration:read"]}"#.utf8)) {} else { XCTFail() }
    }
}
