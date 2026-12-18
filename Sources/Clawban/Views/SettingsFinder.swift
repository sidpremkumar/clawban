import SwiftUI

/// Which Settings section was just jumped to, so its header can flash.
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

/// A section's header: its icon in an accent tile, the title, and the id Settings scrolls to. Flashes when jumped to.
struct SettingsHeader: View {
    @Environment(SettingsNav.self) private var nav
    var section: SettingsSection
    var title: String? = nil

    init(_ section: SettingsSection, title: String? = nil) {
        self.section = section
        self.title = title
    }

    var body: some View {
        let lit = nav.flash == section
        HStack(spacing: 8) {
            Image(systemName: section.symbol)
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(.white)
                .frame(width: 22, height: 22)
                .background(Color.accentColor.gradient, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
            Text(title ?? section.title).uiFont(.headline)
            Spacer(minLength: 0)
        }
        .padding(.vertical, 2)
        .padding(.horizontal, 4)
        .background(Color.accentColor.opacity(lit ? 0.18 : 0), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .animation(.easeInOut(duration: 0.35), value: lit)
        .id(section)
    }
}

/// The top of Settings: search as you type, or ask Claude where something is. Both end in a jump to the section.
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
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: asking ? "sparkles" : "magnifyingglass")
                    .foregroundStyle(asking ? Color.accentColor : .secondary)
                    .symbolEffect(.pulse, isActive: asking)
                TextField("Search settings, or ask: “how do I open PR links in T3?”", text: $query)
                    .textFieldStyle(.plain)
                    .focused($focused)
                    .onSubmit(ask)
                    .onChange(of: query) { _, _ in
                        answer = nil
                        problem = nil
                    }
                if !query.isEmpty {
                    Button { clear() } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(.tertiary) }
                        .buttonStyle(.plain)
                        .help("Clear")
                }
                Button(action: ask) {
                    Label(asking ? "Asking…" : "Ask Claude", systemImage: "sparkles").uiFont(.caption)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
                .disabled(trimmed.isEmpty || asking)
                .help("Have Claude find the right setting (⏎)")
            }
            .padding(.horizontal, 10).padding(.vertical, 7)
            .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(Color.accentColor.opacity(focused ? 0.6 : 0), lineWidth: 1.5))

            if let answer {
                VStack(alignment: .leading, spacing: 6) {
                    if !answer.note.isEmpty {
                        Label(answer.note, systemImage: "sparkles").uiFont(.callout).foregroundStyle(.primary)
                    }
                    chips(answer.sections)
                }
            } else if let problem {
                Label(problem, systemImage: "exclamationmark.triangle").uiFont(.caption).foregroundStyle(.orange)
                if !matches.isEmpty { chips(matches) }
            } else if !trimmed.isEmpty {
                if matches.isEmpty {
                    Text("Nothing matches. Press Return to ask Claude.").uiFont(.caption).foregroundStyle(.secondary)
                } else {
                    chips(matches)
                }
            }
        }
        .padding(.vertical, 4)
    }

    private func chips(_ sections: [SettingsSection]) -> some View {
        FlowChips(items: sections) { section in
            Button { jump(section) } label: {
                Label(section.title, systemImage: section.symbol)
                    .uiFont(.caption)
                    .padding(.horizontal, 9).padding(.vertical, 5)
                    .background(Color.accentColor.opacity(0.14), in: Capsule())
            }
            .buttonStyle(.plain)
            .help(section.blurb)
        }
    }

    private func clear() {
        task?.cancel()
        asking = false
        query = ""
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

/// Chips that wrap onto more lines when they don't fit.
private struct FlowChips<Item: Hashable, Content: View>: View {
    var items: [Item]
    @ViewBuilder var content: (Item) -> Content

    var body: some View {
        SettingsChipLayout(spacing: 6) {
            ForEach(items, id: \.self) { content($0) }
        }
    }
}

private struct SettingsChipLayout: Layout {
    var spacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        arrange(width: proposal.width ?? .infinity, subviews: subviews).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let laid = arrange(width: bounds.width, subviews: subviews)
        for (subview, origin) in zip(subviews, laid.origins) {
            subview.place(at: CGPoint(x: bounds.minX + origin.x, y: bounds.minY + origin.y), proposal: .unspecified)
        }
    }

    private func arrange(width: CGFloat, subviews: Subviews) -> (size: CGSize, origins: [CGPoint]) {
        var origins: [CGPoint] = []
        var x: CGFloat = 0, y: CGFloat = 0, rowHeight: CGFloat = 0, maxX: CGFloat = 0
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > 0, x + size.width > width { x = 0; y += rowHeight + spacing; rowHeight = 0 }
            origins.append(CGPoint(x: x, y: y))
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
            maxX = max(maxX, x - spacing)
        }
        return (CGSize(width: maxX, height: y + rowHeight), origins)
    }
}
