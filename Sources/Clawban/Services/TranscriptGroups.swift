import Foundation

/// What the chat draws: a message (or request, notice, drawn page) on its own, or the work between two of them
/// (thinking, tool calls, Clawban's own notes) folded into one line.
enum TranscriptBlock: Identifiable, Equatable {
    case item(TranscriptItem)
    case activity([TranscriptItem])

    /// The first item's id, so a block keeps its identity (and stays unfolded) while work is added to it.
    var id: String {
        switch self {
        case .item(let item): item.id
        case .activity(let items): items.first?.id ?? ""
        }
    }

    func contains(_ itemID: String) -> Bool {
        switch self {
        case .item(let item): item.id == itemID
        case .activity(let items): items.contains { $0.id == itemID }
        }
    }

    /// `standalone` are the items that draw something under them (a canvas), which must not be folded away.
    static func group(_ items: some Sequence<TranscriptItem>, standalone: Set<String> = []) -> [TranscriptBlock] {
        var blocks: [TranscriptBlock] = []
        var run: [TranscriptItem] = []
        func flush() {
            if !run.isEmpty { blocks.append(.activity(run)) }
            run = []
        }
        for item in items {
            if isActivity(item), !standalone.contains(item.id) {
                run.append(item)
            } else {
                flush()
                blocks.append(.item(item))
            }
        }
        flush()
        return blocks
    }

    static func isActivity(_ item: TranscriptItem) -> Bool {
        switch item.kind {
        case .reasoning: return true
        case .tool(let tool): return tool.page == nil
        case .message(let isUser, let text, let images, let fromAgent):
            // What the captain and minion tell each other, and items the user brought up, are part of the conversation.
            guard isUser, images.isEmpty, let kind = ChatNote.kind(of: text, fromAgent: fromAgent) else { return false }
            return kind == .clawban || kind == .instructions
        case .request, .notice: return false
        }
    }
}

/// The folded line for a run of work: "Inbox triage: 1 new item from the minion · 2 steps".
struct ActivitySummary: Equatable {
    var text: String
    /// How much more is inside, when `text` is a note's.
    var detail: String?
    var failed = 0
    /// Set while a step is running: `text` is that step.
    var live = false
    /// `text` comes from a message by Clawban.
    var fromClawban = false

    init(_ items: [TranscriptItem]) {
        // Check live status first (O(1) fast path while streaming); only count failed tools if live.
        if let last = items.last, last.status.isLive || last.streaming {
            var liveText: String?
            switch last.kind {
            case .reasoning: liveText = "Thinking…"
            case .tool(let tool): liveText = tool.summary
            default: break
            }
            if let liveText {
                for item in items {
                    if case .tool = item.kind, item.status == .failed { failed += 1 }
                }
                live = true
                text = liveText
                return
            }
        }
        var lastNoteInput: (text: String, fromAgent: Bool)?
        var notes = 0, thoughts = 0
        var counts: [TranscriptTool.Kind: Int] = [:]
        for item in items {
            switch item.kind {
            case .message(_, let text, _, let fromAgent):
                if ChatNote.kind(of: text, fromAgent: fromAgent) != nil {
                    lastNoteInput = (text, fromAgent)
                    notes += 1
                }
            case .reasoning: thoughts += 1
            case .tool(let tool):
                counts[tool.kind, default: 0] += 1
                if item.status == .failed { failed += 1 }
            default: break
            }
        }
        let steps = thoughts + counts.values.reduce(0, +)
        if let input = lastNoteInput, let note = ChatNote.classify(input.text, fromAgent: input.fromAgent) {
            fromClawban = true
            text = note.kind == .instructions ? note.kind.label
                : notes > 1 ? "\(notes) updates from Clawban"
                : MateNotifications.oneLine(Self.firstLine(note.body), limit: 120)
            detail = steps > 0 ? Self.count(steps, "step") : nil
        } else {
            let parts = Self.phrases.compactMap { kind, phrase in counts[kind].map(phrase) }
            text = parts.isEmpty ? "Thought" : Self.sentence(parts)
        }
    }

    private static let phrases: [(TranscriptTool.Kind, (Int) -> String)] = [
        (.edit, { "edited " + count($0, "file") }),
        (.command, { "ran " + count($0, "command") }),
        (.search, { $0 == 1 ? "searched files" : "searched files \($0) times" }),
        (.web, { $0 == 1 ? "searched the web" : "searched the web \($0) times" }),
        (.subagent, { "used " + count($0, "subagent") }),
        (.mcp, { "called " + count($0, "tool") }),
        (.other, { "took " + count($0, "other step") }),
    ]

    private static func count(_ n: Int, _ noun: String) -> String { "\(n) \(noun)\(n == 1 ? "" : "s")" }

    private static func sentence(_ parts: [String]) -> String {
        let s = parts.joined(separator: ", ")
        return s.prefix(1).uppercased() + s.dropFirst()
    }

    private static func firstLine(_ body: String) -> String {
        let line = body.split(separator: "\n").first.map(String.init) ?? body
        let clean = line.replacingOccurrences(of: "**", with: "").trimmingCharacters(in: .whitespaces)
        return clean.hasSuffix(".") ? String(clean.dropLast()) : clean
    }
}
