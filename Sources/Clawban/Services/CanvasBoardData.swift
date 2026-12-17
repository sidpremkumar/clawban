import Foundation

/// The live board a canvas page reads as `clawban.board`: columns, cards, agents and PRs, as plain JSON. Pushed to
/// the page whenever the board changes, so a status page stays current without being republished.
enum CanvasBoardData {
    @MainActor
    static func snapshot(board: Board, cards: [Card], pr: (String) -> PRDetails?) -> [String: Any] {
        func cardJSON(_ c: Card) -> [String: Any] {
            var d: [String: Any] = ["id": c.id.uuidString, "title": c.title, "link": DeepLink.card(c.id).string,
                                    "priority": c.priority == .none ? "none" : c.priority.label.lowercased()]
            if let l = c.linearIssue { d["identifier"] = l.identifier; d["url"] = l.url }
            if let due = LinearDates.day(c.dueDate) { d["due"] = due }
            if !c.labels.isEmpty { d["labels"] = c.labels }
            if c.isHandsOff {
                d["handsOff"] = true
            } else if let a = c.agent {
                var ad: [String: Any] = ["status": a.status.rawValue, "state": a.displayState, "needsInput": a.needsInput,
                                         "working": a.isWorking]
                if let branch = a.branch { ad["branch"] = branch }
                if let f = a.failure { ad["failure"] = f }
                ad["prs"] = a.pullRequests.map { ref -> [String: Any] in
                    var p: [String: Any] = ["number": ref.number, "url": ref.url, "state": ref.state ?? "unknown"]
                    if let x = pr(ref.url) {
                        p["title"] = x.title; p["checks"] = x.checks.rawValue; p["review"] = x.review.rawValue
                        p["draft"] = x.isDraft; p["state"] = x.state
                    }
                    return p
                }
                d["agent"] = ad
            }
            return d
        }
        let columns = board.columns.filter { !$0.hidden }.map { col -> [String: Any] in
            let inCol = cards.filter { $0.columnID == col.id }
            return ["name": col.name, "role": col.role.rawValue, "count": inCol.count, "cards": inCol.map(cardJSON)]
        }
        let all = cards.filter { !$0.pendingArchive }
        let working = all.filter { $0.agent?.isWorking == true }.count
        let waiting = all.filter { $0.agent?.needsInput == true }.count
        return ["id": board.id.uuidString, "name": board.name, "link": DeepLink.board(board.id).string,
                "columns": columns,
                "counts": ["cards": all.count, "agentsWorking": working, "waitingOnUser": waiting],
                "updatedAt": Date().timeIntervalSince1970 * 1000]
    }

    static func jsonString(_ value: Any) -> String {
        let ok = value is String || value is NSNumber || JSONSerialization.isValidJSONObject(value)
        guard ok,
              let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys, .fragmentsAllowed]),
              let s = String(data: data, encoding: .utf8) else { return "null" }
        return s
    }
}

/// Answers the queries a canvas page asks for with `clawban.query(name)`: only the ones it declared when it was
/// published, run through Grafana. Shared by the live view and the PNG renderer.
enum CanvasQueries {
    /// `json` is ready to hand to the page's `__clawbanReply`: the result, or the error text as a JSON string.
    static func run(_ queries: [String: CanvasQuery]?, name: String, range: String, client: GrafanaClient) async -> (ok: Bool, json: String) {
        guard let q = queries?[name] else {
            let names = (queries ?? [:]).keys.sorted().joined(separator: ", ")
            return (false, CanvasBoardData.jsonString(
                "No query \"\(name)\" was declared when this canvas was published." + (names.isEmpty ? "" : " Declared: \(names).")))
        }
        do {
            return (true, CanvasBoardData.jsonString(try await client.run(q, range: range).json))
        } catch {
            return (false, CanvasBoardData.jsonString(error.localizedDescription))
        }
    }
}
