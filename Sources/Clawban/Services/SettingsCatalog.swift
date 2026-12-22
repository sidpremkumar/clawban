import Foundation

/// Every section of Settings, in the order they appear: what the search and "Ask Claude" bar jumps to. Pure, so
/// it's testable without a window.
enum SettingsSection: String, CaseIterable, Identifiable, Hashable {
    case appearance, linear, grafana, links, mateInstructions, missions, dueToday, rex, t3, models, updates, notifications,
         gettingStarted, mcp, diagnostics

    var id: String { rawValue }

    var title: String {
        switch self {
        case .appearance: "Appearance"
        case .linear: "Linear"
        case .grafana: "Grafana"
        case .links: "Links"
        case .mateInstructions: "Captain instructions"
        case .missions: "Missions"
        case .dueToday: "Due Today board"
        case .rex: "Rex Runtime"
        case .t3: "T3 Code"
        case .models: "Models"
        case .updates: "Updates"
        case .notifications: "Notifications"
        case .gettingStarted: "Getting Started"
        case .mcp: "MCP"
        case .diagnostics: "Diagnostics"
        }
    }

    var symbol: String {
        switch self {
        case .appearance: "paintpalette"
        case .linear: "checklist"
        case .grafana: "chart.xyaxis.line"
        case .links: "link"
        case .mateInstructions: "text.bubble"
        case .missions: "flag"
        case .dueToday: "calendar.badge.clock"
        case .rex: "bolt.horizontal"
        case .t3: "terminal"
        case .models: "cpu"
        case .updates: "arrow.down.circle"
        case .notifications: "bell.badge"
        case .gettingStarted: "sparkles"
        case .mcp: "point.3.connected.trianglepath.dotted"
        case .diagnostics: "stethoscope"
        }
    }

    /// One line of what's in the section: shown on the result chips and given to Claude.
    var blurb: String {
        switch self {
        case .appearance: "Theme, status colors, animated working border, light or dark"
        case .linear: "Sign in with Linear or an API key"
        case .grafana: "Grafana URL and token so the captain and mates can chart live queries on canvases"
        case .links: "Where Linear tickets, pull requests and pasted PR links open: Clawban's chat, T3 Code, Rex, the browser, Donzo"
        case .mateInstructions: "Standing instructions every board's captain follows"
        case .missions: "How many of a mission's stages build in parallel"
        case .dueToday: "A daily board of Linear tickets due today, with a captain"
        case .rex: "Turn on the Rex runtime, its CLI, hooks and workspace"
        case .t3: "T3 Code connection, projects and thread control"
        case .models: "Default model and one per kind of thread (captain, minion, agent)"
        case .updates: "Check for updates, beta updates"
        case .notifications: "Alerts when agents finish, ask or fail; test notification"
        case .gettingStarted: "Replay the first-run tour"
        case .mcp: "Register Clawban's MCP tools with Claude, Codex and other clients"
        case .diagnostics: "Performance timing log"
        }
    }

    /// Extra words people search by that the title doesn't carry.
    var keywords: [String] {
        switch self {
        case .appearance: ["theme", "dark", "light", "color", "colour", "border", "look", "swatch", "mode"]
        case .linear: ["login", "sign in", "api key", "issues", "tickets", "oauth", "account"]
        case .grafana: ["charts", "prometheus", "clickhouse", "token", "metrics", "canvas"]
        case .links: ["open", "paste", "pr", "pull request", "github", "url", "browser", "donzo", "t3", "chat",
                      "cmd v", "cmd n", "session", "review", "link"]
        case .mateInstructions: ["prompt", "rules", "system prompt", "standing", "global instructions"]
        case .missions: ["mission", "stages", "parallel", "concurrency", "limit", "wave", "worktree", "at once"]
        case .dueToday: ["due", "overdue", "daily", "automatic", "today"]
        case .rex: ["runtime", "claude code", "cli", "hooks", "agent runtime"]
        case .t3: ["t3 code", "projects", "thread control", "connect"]
        case .models: ["model", "claude", "opus", "sonnet", "haiku", "gpt", "codex", "provider"]
        case .updates: ["sparkle", "version", "beta", "upgrade", "release"]
        case .notifications: ["alerts", "sound", "banner", "notify", "dock", "badge", "bridge"]
        case .gettingStarted: ["tour", "tutorial", "onboarding", "help", "intro"]
        case .mcp: ["tools", "claude desktop", "cursor", "register", "json", "server"]
        case .diagnostics: ["perf", "performance", "timing", "log", "slow", "debug"]
        }
    }

    /// Sections whose title, blurb or keywords hold every word of `query`, best first. Empty for a blank query.
    static func search(_ query: String) -> [SettingsSection] {
        let words = query.lowercased().split(whereSeparator: { !$0.isLetter && !$0.isNumber }).map(String.init)
        guard !words.isEmpty else { return [] }
        let scored: [(SettingsSection, Int)] = allCases.compactMap { section in
            let title = section.title.lowercased()
            let rest = ([section.blurb] + section.keywords).joined(separator: " ").lowercased()
            var score = 0
            for word in words {
                if title.contains(word) { score += 3 } else if rest.contains(word) { score += 1 } else { return nil }
            }
            return (section, score)
        }
        return scored.sorted { $0.1 > $1.1 }.map(\.0)
    }

    /// The section for an integration (the sidebar opens Settings at one).
    init(_ kind: IntegrationStatus.Kind) {
        switch kind {
        case .t3: self = .t3
        case .rex: self = .rex
        case .linear: self = .linear
        case .grafana: self = .grafana
        }
    }
}

/// "Ask Claude": the catalog goes to the `claude` CLI with the question and it names the sections that answer it.
enum SettingsAsk {
    struct Answer: Equatable {
        var sections: [SettingsSection]
        var note: String
    }

    static func prompt(for question: String) -> String {
        let catalog = SettingsSection.allCases.map { "- \($0.rawValue): \($0.title). \($0.blurb)" }.joined(separator: "\n")
        return """
        You help someone find a setting in Clawban, a kanban app for coding agents. These are the sections of its Settings window:
        \(catalog)

        Their question: \(question)

        Reply with ONLY a JSON object: {"sections": ["<id>", ...], "note": "<one or two short sentences saying what to change and where>"}.
        List at most 3 ids from the list above, the best first. Use no other ids. If nothing fits, return an empty list and say so in the note.
        """
    }

    /// Reads Claude's reply (it may wrap the JSON in prose or a code fence). Unknown ids are dropped.
    static func parse(_ reply: String) -> Answer? {
        guard let start = reply.firstIndex(of: "{"), let end = reply.lastIndex(of: "}"), start < end,
              let object = try? JSONSerialization.jsonObject(with: Data(reply[start...end].utf8)) as? [String: Any]
        else { return nil }
        let ids = (object["sections"] as? [String]) ?? []
        var seen = Set<SettingsSection>()
        let sections = ids.compactMap { SettingsSection(rawValue: $0) }.filter { seen.insert($0).inserted }
        let note = (object["note"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return Answer(sections: Array(sections.prefix(3)), note: note)
    }

    /// The `claude` CLI, if there is one.
    nonisolated static func findClaude() async -> String? {
        let home = NSHomeDirectory()
        let candidates = ["\(home)/.local/bin/claude", "\(home)/.claude/local/claude", "/opt/homebrew/bin/claude", "/usr/local/bin/claude"]
        if let p = candidates.first(where: { FileManager.default.isExecutableFile(atPath: $0) }) { return p }
        let (status, out) = await PullRequestCache.run("/bin/zsh", ["-lc", "command -v claude"], timeout: 10)
        let path = out.trimmingCharacters(in: .whitespacesAndNewlines).components(separatedBy: "\n").last ?? ""
        return status == 0 && path.hasPrefix("/") && FileManager.default.isExecutableFile(atPath: path) ? path : nil
    }

    enum Failure: Error, Equatable { case noClaude, failed(String), unreadable }

    static func ask(_ question: String) async -> Result<Answer, Failure> {
        guard let claude = await findClaude() else { return .failure(.noClaude) }
        let out = await PullRequestCache.runFull(claude, ["-p", prompt(for: question), "--model", "haiku"], timeout: 60)
        guard out.status == 0 else {
            let detail = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            return .failure(.failed(detail.isEmpty ? "claude exited with \(out.status)" : String(detail.prefix(160))))
        }
        guard let answer = parse(out.stdout) else { return .failure(.unreadable) }
        return .success(answer)
    }
}
