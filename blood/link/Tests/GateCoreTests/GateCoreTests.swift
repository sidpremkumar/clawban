import ClawbanLink
import Foundation
import Testing
@testable import GateCore

@Suite struct GateCoreTests {
    @Test func onlyLooksGoOnToTheEngine() {
        func ask(_ text: String) -> Asked? { Asked(Data(text.utf8)) }
        let boards = ask(#"7 {"v":1,"call":{"Read":{"0":"Boards"}}}"#)
        #expect(boards?.number == 7 && boards.map { String(decoding: $0.line, as: UTF8.self) } == #"{"v":1,"call":{"Read":{"0":"Boards"}}}"#)
        #expect(boards.map { String(decoding: $0.answer(Data("x".utf8)), as: UTF8.self) } == "7 x")
        #expect(boards.map { String(decoding: $0.refused("No.", "Away"), as: UTF8.self) }?.contains(#""Refused":{"0":{"#) == true)
        let news = ask(#"8 {"v":1,"call":{"News":{"engine":"a/b","after":18446744073709551615,"wait_ms":25000}}}"#)
        #expect(news?.waits == 25 && String(decoding: news?.line ?? Data(), as: UTF8.self).contains("18446744073709551615") && String(decoding: news?.line ?? Data(), as: UTF8.self).contains("a/b"))
        for bad in [
            "", "7", " {}", #"0 {"v":1,"call":{"Read":{"0":"Boards"}}}"#, #"x {"v":1,"call":{"Read":{"0":"Boards"}}}"#, #"{"v":1,"call":{"Read":{"0":"Boards"}}}"#,
            #"7 {"v":1,"call":{"Quit":null}}"#, #"7 {"v":1,"call":"Quit"}"#, #"7 {"v":1,"call":{"Act":{}}}"#, #"7 {"v":1,"call":{"Gate":{"Stands":{}}}}"#,
            #"7 {"v":1,"call":{"Read":{"0":"Boards"},"Act":{}}}"#, #"7 {"v":1,"call":{"Read":{"0":"Boards"}},"more":1}"#, #"7 {"v":2,"call":{"Read":{"0":"Boards"}}}"#,
            #"7 {"v":1,"call":{"News":{"engine":"","after":0,"wait_ms":99999999}}}"#, #"7 {"v":1,"call":{"Read":{"0":"Boards"}}} {"v":1,"call":"Quit"}"#,
        ] { #expect(ask(bad) == nil, "\(bad)") }
        // Said twice, only what was looked at goes on, and on one line.
        for twice in [#"7 {"v":1,"call":{"Quit":null},"call":{"Read":{"0":"Boards"}}}"#, #"7 {"v":1,"call":{"Read":{"0":"Boards"}},"call":{"Quit":null}}"#, "7 {\"v\":1,\n\"call\":{\"Read\":{\"0\":\"Boards\"}}}"] {
            if let one = ask(twice) { #expect(String(decoding: one.line, as: UTF8.self) == #"{"v":1,"call":{"Read":{"0":"Boards"}}}"#) }
        }
    }

    @Test func thePhonesAreKeptForTheUserAlone() throws {
        let folder = NSTemporaryDirectory() + "gate-\(UUID().uuidString)"
        try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(atPath: folder) }
        var one = try Keeper(folder: folder)
        #expect(!FileManager.default.fileExists(atPath: folder + "/phones.json"))
        let phone = Phone(key: MacLink.newKey(), name: "Sid's iPhone", port: 5)
        try one.keeps([phone])
        #expect(try FileManager.default.attributesOfItem(atPath: folder + "/phones.json")[.posixPermissions] as? Int == 0o600)
        let again = try Keeper(folder: folder)
        #expect(again.key == one.key && again.phones == [phone])
        try Data("{".utf8).write(to: URL(fileURLWithPath: folder + "/phones.json"))
        #expect(throws: Keeper.Failed.self) { try Keeper(folder: folder) }
        #expect(FileManager.default.contents(atPath: folder + "/phones.json") == Data("{".utf8))
    }

    /// As `data/phones.blood` writes them.
    @Test func ordersAreReadAsTheEngineWritesThem() throws {
        let key = Data(repeating: 9, count: 32)
        let all = try JSONSerialization.jsonObject(with: Data(#"["Pair","EndPair",{"Let":{"yes":true}},{"Let":{"yes":false}},{"Remove":{"key":"\#(key.base64EncodedString())"}},"Other"]"#.utf8)) as? [Any]
        #expect(all?.compactMap(Order.init) == [.pair, .endPair, .answer(true), .answer(false), .remove(key)])
    }
}
