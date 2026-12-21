import Foundation

/// Field-level untrusted-prose fencing for MCP `result.text` outputs and coordinator messages.
///
/// Built on `PromptFraming` (`CLIModelCatalog.swift`): each message/tool output gets a fresh 16-hex random nonce
/// (`<untrusted-data-<nonce>>`), wraps ONLY untrusted external prose fields (card `notes`, Linear descriptions,
/// PR `proof`/body excerpts, inbox prose, agent replies/failure text), keeps Clawban's own directives OUTSIDE
/// untrusted tags, and leaves structured lookup keys (`id`, `title`, `url`, `identifier`, `branch`, `state`)
/// unfenced so `resolveCard` and structured consumers stay intact.
enum MCPFencing {
    /// Nonce extraction regex matching `<untrusted-data-<16-hex>>`.
    private static let nonceTagRegex = try! NSRegularExpression(
        pattern: #"<untrusted-data-([0-9a-f]{16})>"#,
        options: .caseInsensitive
    )

    static func randomNonce() -> String {
        PromptFraming.randomNonce()
    }

    static func instruction(nonce: String) -> String {
        PromptFraming.instruction(nonce: nonce)
    }

    /// Escapes both case-insensitive nonce-matching closing tags (`</untrusted-data-<nonce>>`) and literal
    /// generic closing tags (`</untrusted-data>`) so untrusted prose cannot break out of the data boundary.
    static func sanitize(_ text: String, nonce: String) -> String {
        var sanitized = text.replacingOccurrences(
            of: "</untrusted-data-\(nonce)>",
            with: "</untrusted-data-escaped>",
            options: .caseInsensitive
        )
        sanitized = sanitized.replacingOccurrences(
            of: "</untrusted-data>",
            with: "</untrusted-data-escaped>",
            options: .caseInsensitive
        )
        return sanitized
    }

    /// Wraps multi-line untrusted prose in `<untrusted-data-<nonce>>\n...\n</untrusted-data-<nonce>>`.
    static func wrap(_ text: String, nonce: String) -> String {
        let sanitized = sanitize(text, nonce: nonce)
        return "<untrusted-data-\(nonce)>\n\(sanitized)\n</untrusted-data-\(nonce)>"
    }

    /// Wraps single-line untrusted prose inline (`<untrusted-data-<nonce>>...</untrusted-data-<nonce>>`)
    /// so one-line `[Clawban]` event/status lines keep their line count and prefixes intact.
    static func wrapInline(_ text: String, nonce: String) -> String {
        let sanitized = sanitize(text, nonce: nonce)
        return "<untrusted-data-\(nonce)>\(sanitized)</untrusted-data-\(nonce)>"
    }

    /// Extracts unique 16-hex nonces present in `texts` in first-seen order.
    static func extractNonces(in texts: [String]) -> [String] {
        var seen: Set<String> = []
        var ordered: [String] = []
        for text in texts {
            guard text.contains("<untrusted-data-") else { continue }
            let range = NSRange(text.startIndex..., in: text)
            for match in nonceTagRegex.matches(in: text, range: range) {
                guard let r = Range(match.range(at: 1), in: text) else { continue }
                let nonce = String(text[r]).lowercased()
                if seen.insert(nonce).inserted { ordered.append(nonce) }
            }
        }
        return ordered
    }

    /// Builds a coordinator message whose untrusted prose body is fenced with a fresh random nonce while
    /// Clawban's `prefix`, framing `instruction`, and trailing `suffix` directives remain OUTSIDE the tags.
    static func coordinatorMessage(
        prefix: String,
        untrustedBody: String,
        suffix: String = "",
        inline: Bool = false
    ) -> String {
        let nonce = randomNonce()
        let wrapped = inline ? wrapInline(untrustedBody, nonce: nonce) : wrap(untrustedBody, nonce: nonce)
        let notice = instruction(nonce: nonce)
        if inline {
            let head = prefix + wrapped
            if suffix.isEmpty {
                return head + "\n" + notice
            }
            return head + suffix + "\n" + notice
        }
        var parts = [prefix + notice + "\n" + wrapped]
        if !suffix.isEmpty { parts.append(suffix) }
        return parts.joined(separator: "\n\n")
    }

    // MARK: - MCP serialized result.text fencing

    /// Untrusted prose keys that are always fenced in serialized MCP `result.text` payloads.
    /// Structured lookup keys (`id`, `title`, `url`, `identifier`, `branch`, `state`, `column`, `link`,
    /// `card_link`, `thread_id`, `status`, `kind`, `board`, `name`, `priority`, `number`, etc.) are NEVER fenced.
    private static let alwaysUntrustedProseKeys: Set<String> = [
        "notes",
        "description",
        "body",
        "detail",
        "failure",
        "text",
        "question",
        "answer",
        "sync_error",
    ]

    /// Parent keys under which `"summary"` is untrusted prose (NOT `"subtasks"`, whose `"summary"` is Clawban's
    /// structured `"2/3 done"` rollup).
    private static let untrustedSummaryParents: Set<String> = [
        "open",
        "resolved",
        "inbox",
        "checks",
        "review",
        "loop_state",
    ]

    /// Formats `summary` + serialized JSON `data` for MCP `result.text`, fencing ONLY untrusted external prose
    /// fields in the serialized JSON copy while keeping `summary` (Clawban's directives) and structured lookup
    /// keys completely unfenced. When any field was fenced, prepends `PromptFraming.instruction(nonce:)` OUTSIDE
    /// the untrusted tags.
    static func fencedToolText(
        summary: String,
        data: Any,
        jsonSerializer: (Any) -> String,
        rootContextKey: String? = nil
    ) -> String {
        let nonce = randomNonce()
        var didFence = false
        let fenced = fenceValue(data, parentKey: rootContextKey, nonce: nonce, didFence: &didFence)
        let body = summary + "\n\n" + jsonSerializer(fenced)
        guard didFence else { return body }
        return instruction(nonce: nonce) + "\n" + body
    }

    /// Recursively walks a JSON-compatible value and wraps untrusted prose strings with `nonce`.
    /// Sets `didFence = true` when at least one string is wrapped.
    static func fenceValue(
        _ value: Any,
        parentKey: String? = nil,
        nonce: String,
        didFence: inout Bool
    ) -> Any {
        if let dict = value as? [String: Any] {
            var out: [String: Any] = Dictionary(minimumCapacity: dict.count)
            for (key, child) in dict {
                if let str = child as? String, shouldFence(key: key, parentKey: parentKey, value: str) {
                    out[key] = wrap(str, nonce: nonce)
                    didFence = true
                } else if let arr = child as? [String], key == "findings" {
                    out[key] = arr.map { item -> String in
                        guard !item.isEmpty else { return item }
                        didFence = true
                        return wrap(item, nonce: nonce)
                    }
                } else {
                    out[key] = fenceValue(child, parentKey: key, nonce: nonce, didFence: &didFence)
                }
            }
            return out
        }
        if let array = value as? [Any] {
            return array.map { fenceValue($0, parentKey: parentKey, nonce: nonce, didFence: &didFence) }
        }
        return value
    }

    private static func shouldFence(key: String, parentKey: String?, value: String) -> Bool {
        guard !value.isEmpty else { return false }
        if alwaysUntrustedProseKeys.contains(key) {
            return true
        }
        if key == "proof" {
            // Skip Clawban's own "missing" sentinel on unrecorded stage proofs.
            return value != "missing"
        }
        if key == "summary" {
            // Fence inbox item summaries (both nested under open/resolved/inbox and top-level inbox item responses)
            // as well as check/review summaries, but never Clawban's subtask rollup summary.
            if parentKey == "subtasks" { return false }
            if let parentKey { return untrustedSummaryParents.contains(parentKey) }
            return false
        }
        if key == "label", parentKey == "options" {
            return true
        }
        if key == "title", parentKey == "other_requests" {
            return true
        }
        return false
    }
}
