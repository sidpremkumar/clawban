import SwiftUI

/// The 9 top-level categories in the Linear-style Settings left rail. Every `SettingsSection` maps to one category.
enum SettingsCategory: String, CaseIterable, Identifiable, Hashable {
    case appearance
    case integrations
    case links
    case captain
    case t3
    case rex
    case mcp
    case notifications
    case system

    var id: String { rawValue }

    var title: String {
        switch self {
        case .appearance: "Appearance"
        case .integrations: "Integrations"
        case .links: "Links"
        case .captain: "Captain & Daily"
        case .t3: "T3 Code & Models"
        case .rex: "Rex Runtime"
        case .mcp: "MCP"
        case .notifications: "Notifications"
        case .system: "App & Updates"
        }
    }

    var symbol: String {
        switch self {
        case .appearance: "paintpalette"
        case .integrations: "checklist"
        case .links: "link"
        case .captain: "text.bubble"
        case .t3: "terminal"
        case .rex: "bolt.horizontal"
        case .mcp: "point.3.connected.trianglepath.dotted"
        case .notifications: "bell.badge"
        case .system: "arrow.down.circle"
        }
    }

    var subtitle: String {
        switch self {
        case .appearance: "Themes, status colors, working borders, and appearance mode"
        case .integrations: "Linear sign-in, API key, and Grafana data sources"
        case .links: "Where pasted PRs, pull requests, and Linear tickets open"
        case .captain: "Standing captain instructions, mission stages, and daily Due Today boards"
        case .t3: "T3 Code CLI, thread control, and default thread models"
        case .rex: "Local Rex terminal runtime, readiness checks, repos, and CLI defaults"
        case .mcp: "Local MCP bridge registration for Claude Code, Codex, and other clients"
        case .notifications: "macOS alert permissions, test alerts, and waiting reminders"
        case .system: "Updates, beta channel, Getting Started tour, and diagnostics"
        }
    }

    var sections: [SettingsSection] {
        switch self {
        case .appearance: [.appearance]
        case .integrations: [.linear, .grafana]
        case .links: [.links]
        case .captain: [.mateInstructions, .missions, .dueToday]
        case .t3: [.t3, .models]
        case .rex: [.rex]
        case .mcp: [.mcp]
        case .notifications: [.notifications]
        case .system: [.updates, .gettingStarted, .diagnostics]
        }
    }

    static func category(for section: SettingsSection) -> SettingsCategory {
        switch section {
        case .appearance: .appearance
        case .linear, .grafana: .integrations
        case .links: .links
        case .mateInstructions, .missions, .dueToday: .captain
        case .t3, .models: .t3
        case .rex: .rex
        case .mcp: .mcp
        case .notifications: .notifications
        case .updates, .gettingStarted, .diagnostics: .system
        }
    }
}

/// Which Settings section was just jumped to, so its card & header can flash.
@MainActor @Observable
final class SettingsNav {
    var flash: SettingsSection?

    func flash(_ section: SettingsSection) {
        flash = section
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(1400))
            if self?.flash == section { self?.flash = nil }
        }
    }
}

/// A flat hairline settings section header. Flashes subtly when jumped to via `SettingsFinder` or a deep-link.
struct SettingsHeader: View {
    @Environment(SettingsNav.self) private var nav: SettingsNav?
    var section: SettingsSection
    var title: String? = nil

    init(_ section: SettingsSection, title: String? = nil) {
        self.section = section
        self.title = title
    }

    var body: some View {
        let lit = nav?.flash == section
        HStack(spacing: 7) {
            Image(systemName: section.symbol)
                .dsFont(.meta, weight: .semibold)
                .foregroundStyle(lit ? Theme.text : Theme.textDim)
                .frame(width: 20, height: 20)
                .background(
                    lit ? Theme.selectionFill : Theme.ink.opacity(Theme.isDark ? 0.05 : 0.06),
                    in: RoundedRectangle(cornerRadius: DS.Radius.sm)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .strokeBorder(lit ? Theme.selectionBorder : Theme.hairline, lineWidth: 1)
                )
            Text(title ?? section.title)
                .dsFont(.body, weight: .semibold)
                .foregroundStyle(Theme.text)
            Spacer(minLength: 0)
        }
        .padding(.vertical, 2)
        .padding(.horizontal, 4)
        .background(lit ? Theme.selectionFill : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .animation(.easeInOut(duration: 0.25), value: lit)
        .id(section)
    }
}

/// Flat 1px hairline settings card (`Theme.column`, `DS.Radius.lg` 8pt) used across Settings and Board Settings.
struct SettingsCard<Content: View>: View {
    @Environment(SettingsNav.self) private var nav: SettingsNav?
    var section: SettingsSection? = nil
    var title: String? = nil
    var footer: String? = nil
    @ViewBuilder var content: () -> Content

    var body: some View {
        let lit = section != nil && nav?.flash == section
        VStack(alignment: .leading, spacing: 6) {
            if let section {
                SettingsHeader(section, title: title)
            } else if let title {
                Text(title.uppercased())
                    .tracking(0.5)
                    .dsFont(.micro)
                    .foregroundStyle(Theme.textFaint)
                    .padding(.leading, 2)
            }
            VStack(alignment: .leading, spacing: 10) {
                content()
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.column, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
            .overlay(
                RoundedRectangle(cornerRadius: DS.Radius.lg)
                    .strokeBorder(lit ? Theme.focusRing : Theme.hairline, lineWidth: lit ? 1.5 : 1)
            )
            .animation(.easeInOut(duration: 0.25), value: lit)
            if let footer, !footer.isEmpty {
                Text(footer)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 2)
            }
        }
    }
}

/// Hairline horizontal divider inside a `SettingsCard`.
struct SettingsCardDivider: View {
    var body: some View {
        Rectangle()
            .fill(Theme.hairline)
            .frame(height: 1)
    }
}

/// Two-column key/value row inside a `SettingsCard`.
struct SettingsLabeledRow<Content: View>: View {
    var label: String
    @ViewBuilder var content: () -> Content

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            Text(label)
                .dsFont(.body)
                .foregroundStyle(Theme.textDim)
            Spacer(minLength: 8)
            content()
        }
    }
}

/// The top of the Settings rail: search as you type, or ask Claude where something is. Both end in a jump to the section.
struct SettingsFinder: View {
    @State private var query = ""
    @State private var asking = false
    @State private var answer: SettingsAsk.Answer?
    @State private var problem: String?
    @State private var task: Task<Void, Never>?
    @FocusState private var focused: Bool
    var jump: (SettingsSection) -> Void

    private var matches: [SettingsSection] { SettingsSection.search(query) }
    private var trimmed: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Image(systemName: asking ? "sparkles" : "magnifyingglass")
                    .dsFont(.meta)
                    .foregroundStyle(asking ? Theme.accent : Theme.textFaint)
                    .symbolEffect(.pulse, isActive: asking)
                TextField("Search or ask…", text: $query)
                    .textFieldStyle(.plain)
                    .dsFont(.body)
                    .focused($focused)
                    .onSubmit(submitSearch)
                    .onChange(of: query) { _, _ in
                        answer = nil
                        problem = nil
                    }
                if !query.isEmpty {
                    Button { clear() } label: {
                        Image(systemName: "xmark.circle.fill")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                    }
                    .buttonStyle(.plain)
                    .help("Clear")
                }
            }
            .panelField(focused: focused, fill: Theme.canvas)

            if !trimmed.isEmpty {
                Button(action: ask) {
                    HStack(spacing: 5) {
                        Image(systemName: "sparkles")
                        Text(asking ? "Asking Claude…" : "Ask Claude")
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(ActionButtonStyle(tier: .primary))
                .disabled(trimmed.isEmpty || asking)
                .help("Have Claude find the right setting (⏎)")
            }

            if let answer {
                VStack(alignment: .leading, spacing: 6) {
                    if !answer.note.isEmpty {
                        Label(answer.note, systemImage: "sparkles")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.text)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    resultRows(answer.sections)
                }
                .padding(8)
                .background(Theme.column, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
            } else if let problem {
                VStack(alignment: .leading, spacing: 6) {
                    Label(problem, systemImage: "exclamationmark.triangle")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.amberText)
                        .fixedSize(horizontal: false, vertical: true)
                    if !matches.isEmpty { resultRows(matches) }
                }
            } else if !trimmed.isEmpty {
                if matches.isEmpty {
                    Text("No direct match. Press Return or click Ask Claude.")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    resultRows(matches)
                }
            }
        }
    }

    private func resultRows(_ sections: [SettingsSection]) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(sections) { section in
                SettingsFinderHitRow(section: section) {
                    jump(section)
                }
            }
        }
    }

    private func submitSearch() {
        if let first = matches.first, answer == nil {
            jump(first)
        } else {
            ask()
        }
    }

    private func clear() {
        task?.cancel()
        asking = false
        query = ""
        answer = nil
        problem = nil
    }

    private func ask() {
        let question = trimmed
        guard !question.isEmpty, !asking else { return }
        asking = true
        answer = nil
        problem = nil
        task = Task {
            let result = await SettingsAsk.ask(question)
            guard !Task.isCancelled else { return }
            asking = false
            switch result {
            case .success(let found):
                answer = found
                if let first = found.sections.first { jump(first) }
            case .failure(.noClaude): problem = "The claude CLI isn't installed, so here is a plain search instead."
            case .failure(.unreadable): problem = "Claude's answer wasn't readable. Here is a plain search instead."
            case .failure(.failed(let why)): problem = "Couldn't ask Claude (\(why))."
            }
        }
    }
}

private struct SettingsFinderHitRow: View {
    var section: SettingsSection
    var action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Image(systemName: section.symbol)
                    .dsFont(.meta)
                    .foregroundStyle(hovering ? Theme.text : Theme.textDim)
                    .frame(width: 14)
                Text(section.title)
                    .dsFont(.meta, weight: .medium)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                Spacer(minLength: 0)
                Image(systemName: "arrow.turn.down.left")
                    .dsFont(.micro)
                    .foregroundStyle(Theme.textFaint)
                    .opacity(hovering ? 1 : 0)
            }
            .padding(.horizontal, 7)
            .padding(.vertical, 5)
            .background(
                hovering ? Theme.selectionFill : Theme.ink.opacity(Theme.isDark ? 0.04 : 0.05),
                in: RoundedRectangle(cornerRadius: DS.Radius.sm)
            )
            .overlay(
                RoundedRectangle(cornerRadius: DS.Radius.sm)
                    .strokeBorder(hovering ? Theme.selectionBorder : Theme.hairline, lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help(section.blurb)
    }
}
