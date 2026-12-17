import Foundation

/// Spots an agent that lost its Clawban MCP server. Claude Code never retries a server that failed at startup (30 s
/// connect timeout), so the agent's `clawban_*` tools stay gone until its session restarts.
enum ClawbanConnection {
    /// What the agent is told after Clawban restarted its session.
    static let restartMessage = "[Clawban] Your Clawban tools failed to load in your last session, so Clawban restarted it. "
        + "The clawban_* tools are back; pick up where you left off."

    /// Whether `text` reports Clawban's MCP server as failed: `MCP server "clawban"` with `timed out` or `failed`, or
    /// a `failed_mcp_servers` list that names `clawban`. Quotes may be JSON-escaped. Another server's failure, or
    /// ordinary talk of clawban, doesn't match.
    static func isLost(_ text: String) -> Bool {
        let t = text.replacingOccurrences(of: "\\\"", with: "\"").lowercased()
        var from = t.startIndex
        while let r = t.range(of: "mcp server \"clawban\"", range: from..<t.endIndex) {
            let tail = t[r.upperBound...].prefix(160)
            if tail.contains("timed out") || tail.contains("failed") { return true }
            from = r.upperBound
        }
        if let r = t.range(of: "failed_mcp_servers") {
            let list = t[r.upperBound...].prefix { $0 != "]" }
            if list.contains("\"clawban\"") { return true }
        }
        return false
    }

    /// Whether the transcript shows the failure in a tool result, an error notice or something the agent said, among
    /// items newer than `since` (items whose time can't be read are ignored when `since` is set).
    static func lostIn(_ items: [TranscriptItem], since: Date? = nil) -> Bool {
        for item in items {
            if let since {
                guard let at = parse(item.updatedAt), at > since else { continue }
            }
            switch item.kind {
            case .tool(let t):
                if [t.output, t.input, Optional(t.summary)].contains(where: { $0.map(isLost) ?? false }) { return true }
            case .message(let isUser, let text, _, _):
                if !isUser, isLost(text) { return true }
            case .notice(let text, _):
                if isLost(text) { return true }
            case .reasoning, .request:
                continue
            }
        }
        return false
    }

    nonisolated(unsafe) private static let fractional: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f
    }()
    nonisolated(unsafe) private static let plain = ISO8601DateFormatter()

    static func parse(_ s: String) -> Date? { fractional.date(from: s) ?? plain.date(from: s) }
}
