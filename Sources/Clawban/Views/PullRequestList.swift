import AppKit
import SwiftUI

// MARK: Helpers

enum PRActions {
    /// Opens per Settings → "Open pull requests in".
    static func open(_ url: String) { PROpener.open(url) }

    static func openOnGitHub(_ url: String) { PROpener.openOnGitHub(url) }

    static func openInLinear(_ url: String) { PROpener.openInLinear(url) }

    static func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    /// "owner/repo" from a GitHub PR URL.
    static func repo(_ ref: PullRequestRef) -> String {
        PRLogic.repo(ref)
    }

    /// Short repository name ("repo" from "owner/repo") for tight spaces.
    static func shortRepo(_ ref: PullRequestRef) -> String {
        let full = PRLogic.repo(ref)
        return full.split(separator: "/").last.map(String.init) ?? full
    }
}

extension Theme {
    @MainActor static func prColor(_ s: PRState) -> Color {
        switch s {
        case .open, .unknown: green
        case .draft: textDim
        case .merged: purple
        case .closed: red.opacity(0.8)
        }
    }

    @MainActor static func prAggregateColor(_ a: PRAggregate) -> Color {
        switch a {
        case .failing: red
        case .open: green
        case .draft: textDim
        case .merged: purple
        case .closed: red.opacity(0.8)
        case .none: textFaint
        }
    }
}

struct PRStateIcon: View {
    var state: PRState
    var size: CGFloat = 11
    var body: some View {
        Image(systemName: symbol)
            .uiFont(size: size, weight: .semibold)
            .foregroundStyle(Theme.prColor(state))
            .frame(width: size + 3)
            .help(state.rawValue.capitalized)
    }

    private var symbol: String {
        switch state {
        case .open, .unknown: "arrow.triangle.pull"
        case .draft: "circle.dashed"
        case .merged: "arrow.triangle.merge"
        case .closed: "xmark.circle"
        }
    }
}

/// Compact icon for a card's aggregate PR state (1 to hundreds of PRs).
struct PRAggregateIcon: View {
    var aggregate: PRAggregate
    var size: CGFloat = 10.5

    var body: some View {
        Image(systemName: symbol)
            .uiFont(size: size, weight: .semibold)
            .foregroundStyle(Theme.prAggregateColor(aggregate))
            .frame(width: size + 3)
    }

    private var symbol: String {
        switch aggregate {
        case .failing: "exclamationmark.circle.fill"
        case .open, .none: "arrow.triangle.pull"
        case .draft: "circle.dashed"
        case .merged: "arrow.triangle.merge"
        case .closed: "xmark.circle"
        }
    }
}

struct ChecksDot: View {
    var checks: PRChecks
    var body: some View {
        Group {
            switch checks {
            case .passing: Circle().fill(Theme.green)
            case .failing: Circle().fill(Theme.red)
            case .pending: Circle().fill(Theme.amber)
            case .none: Circle().strokeBorder(Theme.textFaint, lineWidth: 1)
            }
        }
        .frame(width: 7, height: 7)
        .frame(width: 12, height: 12)
        .contentShape(Rectangle())
        .help(checks == .none ? "No checks" : "Checks \(checks.rawValue)")
    }
}

struct ReviewChip: View {
    var review: PRReview
    var body: some View {
        switch review {
        case .approved: Chip(text: "Approved", tint: Theme.green, symbol: "checkmark")
        case .changesRequested: Chip(text: "Changes", tint: Color.orange, symbol: "arrow.uturn.backward")
        case .reviewRequired: Chip(text: "Review", tint: Theme.amber, symbol: "eye")
        case .none: EmptyView()
        }
    }
}

struct QueueChip: View {
    var position: Int?
    var body: some View {
        Chip(text: position.map { "In merge queue #\($0)" } ?? "In merge queue", tint: Theme.purple, symbol: "arrow.triangle.merge")
    }
}

/// Compact icons for a sidebar To Review row: review state, failing checks, merge queue (with position) and how
/// many PRs are open. The full wording is in `status.text` (the row's hover text).
struct ReviewStatusIndicators: View {
    var status: PRLogic.ReviewStatus
    var runtime: AgentRuntimeKind = .t3

    var body: some View {
        HStack(spacing: 3) {
            if status.inMergeQueue {
                Image(systemName: "arrow.triangle.merge").foregroundStyle(Theme.purple)
                if let p = status.queuePosition {
                    Text(verbatim: String(p)).foregroundStyle(Theme.purple)
                }
            }
            if status.checksFailing {
                Image(systemName: "xmark.circle.fill").foregroundStyle(Theme.red)
            }
            switch status.review {
            case .approved?: Image(systemName: "checkmark.circle.fill").foregroundStyle(Theme.green)
            case .changesRequested?: Image(systemName: "arrow.uturn.backward.circle.fill").foregroundStyle(Color.orange)
            // Pending is what To Review means; the hover text still says so.
            case .pending?, nil: EmptyView()
            }
            if status.liveCount > 1 {
                Text(verbatim: "×" + String(status.liveCount)).foregroundStyle(Theme.textDim)
            }
        }
        .uiFont(size: 10.5, weight: .semibold)
        .fixedSize()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(status.text)
    }
}

// MARK: Board PR panel row

/// One PR on one line: state, number, title, review, checks, diff size, copy and open.
/// Used by `BoardPRPanel`, where single-click selects a row for keyboard navigation.
struct PullRequestRow: View {
    @Environment(AgentMonitor.self) private var agents
    var ref: PullRequestRef
    var selected = false
    @State private var hovering = false
    @State private var copied = false

    var body: some View {
        // Reading through the box means only this row redraws when this PR refreshes.
        let d = agents.prs.box(ref.url).details
        let state = PRLogic.state(ref, d)
        let title = d.map { $0.title.isEmpty ? PRActions.repo(ref) : $0.title } ?? PRActions.repo(ref)
        HStack(spacing: 7) {
            PRStateIcon(state: state)
            Text(verbatim: PRLogic.numberLabel(ref.number))
                .uiFont(size: 11, weight: .semibold, design: .monospaced)
                .foregroundStyle(Theme.textDim)
            Text(title)
                .uiFont(size: 12)
                .foregroundStyle(state.isLive ? Theme.text : Theme.textDim)
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: .infinity, alignment: .leading)
                .help(d.map { "\($0.title)\n\($0.headRefName ?? "")" } ?? ref.url)
            if let d {
                if state == .open {
                    if d.inMergeQueue { QueueChip(position: d.queuePosition) }
                    ReviewChip(review: d.review)
                    if d.autoMerge && !d.inMergeQueue { Chip(text: "Auto-merge", symbol: "bolt.horizontal") }
                }
                if state.isLive { ChecksDot(checks: d.checks) }
                if let a = d.additions, let r = d.deletions {
                    HStack(spacing: 3) {
                        Text(verbatim: "+\(a)").foregroundStyle(Theme.green.opacity(0.9))
                        Text(verbatim: "−\(r)").foregroundStyle(Theme.red.opacity(0.9))
                    }
                    .uiFont(size: 10.5, weight: .medium, design: .monospaced)
                    .fixedSize()
                }
            }
            Button {
                PRActions.copy(ref.url)
                copied = true
                Task { try? await Task.sleep(for: .seconds(1.2)); copied = false }
            } label: {
                Image(systemName: copied ? "checkmark" : "link")
                    .uiFont(size: 10.5, weight: .semibold)
                    .foregroundStyle(copied ? Theme.green : Theme.textDim)
                    .frame(width: 16, height: 16)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Copy link")
            Button("Open") { PRActions.open(ref.url) }
                .buttonStyle(CardButtonStyle(tint: selected ? Theme.accent : nil))
                .help(PROpener.currentTarget == .browser ? "Open in the browser" : "Open in your chosen app (Settings)")
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 4)
        .background(selected ? Theme.accent.opacity(0.16) : (hovering ? Theme.ink.opacity(0.05) : .clear),
                    in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(selected ? Theme.accent.opacity(0.45) : .clear, lineWidth: 1))
        .contentShape(Rectangle())
        .onHover { hovering = $0 }
        .prLabelPrefetch(ref.url)
        .contextMenu {
            PRRowContextMenu(ref: ref, openPR: PRActions.open)
        }
    }
}

/// Shared right-click actions for any PR link row.
struct PRRowContextMenu: View {
    @Environment(AgentMonitor.self) private var agents: AgentMonitor?
    var ref: PullRequestRef
    var openPR: (String) -> Void = PRActions.open

    var body: some View {
        Button("Open") { openPR(ref.url) }
        Button("Open on GitHub") { PRActions.openOnGitHub(ref.url) }
        if PROpener.linearURL(for: ref.url) != nil {
            Button("Open in Linear") { PRActions.openInLinear(ref.url) }
        }
        Divider()
        Button("Copy Link") { PRActions.copy(ref.url) }
        Button("Copy \(PRLogic.numberLabel(ref.number))") { PRActions.copy(PRLogic.numberLabel(ref.number)) }
        if let editor = agents?.labelEditor, editor.isAvailable {
            Divider()
            PRLabelsMenu(editor: editor, url: ref.url)
        }
    }
}

/// "Labels" submenu: the repo's GitHub labels with their colors, a check on the ones the PR has; picking one adds
/// or removes it on GitHub.
struct PRLabelsMenu: View {
    var editor: PRLabelEditor
    var url: String

    var body: some View {
        Menu("Labels") {
            if let labels = editor.labels(for: url) {
                if labels.isEmpty {
                    Text("No labels in this repo")
                } else {
                    ForEach(labels) { label in
                        Toggle(isOn: Binding(get: { editor.has(label.name, url: url) },
                                             set: { _ in editor.toggle(label.name, url: url) })) {
                            Label { Text(label.name) } icon: { Image(nsImage: Self.dot(label.colorHex)) }
                        }
                    }
                }
                if let failure = editor.failures[url] {
                    Divider()
                    Text("Couldn't update: \(failure)")
                }
            } else {
                Text("Loading labels…")
            }
        }
        .onAppear { editor.prefetch(url: url) }
    }

    /// A filled circle in the label's GitHub color (not a template, so menus keep the color).
    static func dot(_ hex: String) -> NSImage {
        let color = NSColor(Color(hex: hex) ?? .gray)
        let image = NSImage(size: NSSize(width: 12, height: 12), flipped: false) { rect in
            color.setFill()
            NSBezierPath(ovalIn: rect.insetBy(dx: 1, dy: 1)).fill()
            return true
        }
        image.isTemplate = false
        return image
    }
}

private struct PRLabelPrefetch: ViewModifier {
    @Environment(AgentMonitor.self) private var agents: AgentMonitor?
    var url: String

    func body(content: Content) -> some View {
        content.onHover { if $0 { agents?.labelEditor.prefetch(url: url) } }
    }
}

extension View {
    /// Warms the PR's label list when the pointer reaches the row, so its right-click "Labels" menu is ready.
    func prLabelPrefetch(_ url: String) -> some View { modifier(PRLabelPrefetch(url: url)) }
}

// MARK: Card PR row (directly linkable)

/// A clean, directly clickable PR link row used in `CardDetailView` (compact) and `CardPRPopover` (wide).
/// Clicking anywhere on the row opens the PR; hovering reveals a quiet copy-link button without crowding the title.
struct CardPRRow: View {
    @Environment(AgentMonitor.self) private var agents
    var ref: PullRequestRef
    var style: PullRequestList.Style = .compact
    var showRepo = false
    var openPR: (String) -> Void = PRActions.open
    @State private var hovering = false
    @State private var copied = false

    var body: some View {
        // Reading through the box means only this row redraws when this PR refreshes.
        let d = agents.prs.box(ref.url).details
        let state = PRLogic.state(ref, d)
        let numberText = PRLogic.numberLabel(ref.number)
        let titleText = d.flatMap { $0.title.isEmpty ? nil : $0.title } ?? PRActions.repo(ref)

        HStack(alignment: .center, spacing: 6) {
            Button { openPR(ref.url) } label: {
                Group {
                    if style == .compact {
                        compactContent(numberText: numberText, titleText: titleText, state: state, details: d)
                    } else {
                        wideContent(numberText: numberText, titleText: titleText, state: state, details: d)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .pointerStyle(.link)
            .help(tooltip(details: d, state: state))
            .accessibilityLabel("\(numberText), \(titleText), \(state.rawValue)")
            .accessibilityHint("Opens pull request")

            if hovering || copied {
                Button {
                    PRActions.copy(ref.url)
                    copied = true
                    Task { try? await Task.sleep(for: .seconds(1.2)); copied = false }
                } label: {
                    Image(systemName: copied ? "checkmark" : "link")
                        .uiFont(size: 10, weight: .semibold)
                        .foregroundStyle(copied ? Theme.green : Theme.textDim)
                        .frame(width: 20, height: 20)
                        .background(Theme.ink.opacity(0.07), in: RoundedRectangle(cornerRadius: 4))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("Copy PR link")
                .accessibilityLabel("Copy PR link")
            }

            Image(systemName: "arrow.up.right")
                .uiFont(size: 9.5, weight: .semibold)
                .foregroundStyle(hovering ? Theme.accent : Theme.textFaint)
                .frame(width: 12)
                .allowsHitTesting(false)
        }
        .padding(.horizontal, 8)
        .padding(.vertical, style == .compact ? 6 : 5)
        .background(hovering ? Theme.ink.opacity(0.06) : .clear, in: RoundedRectangle(cornerRadius: 6))
        .contentShape(Rectangle())
        .onHover { hovering = $0 }
        .animation(Theme.snappy, value: hovering)
        .prLabelPrefetch(ref.url)
        .contextMenu {
            PRRowContextMenu(ref: ref, openPR: openPR)
        }
    }

    @ViewBuilder
    private func compactContent(numberText: String, titleText: String, state: PRState, details d: PRDetails?) -> some View {
        let showsSeparateRepo = showRepo && d?.title.isEmpty == false
        let hasDetailsLine = compactHasMeta(state: state, details: d, showsSeparateRepo: showsSeparateRepo)
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                PRStateIcon(state: state)
                Text(verbatim: numberText)
                    .uiFont(size: 11, weight: .semibold, design: .monospaced)
                    .foregroundStyle(hovering ? Theme.accent : Theme.textDim)
                    .fixedSize()
                Text(titleText)
                    .uiFont(size: 12, weight: state.isLive ? .medium : .regular)
                    .foregroundStyle(hovering ? Theme.text : (state.isLive ? Theme.text : Theme.textDim))
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            if hasDetailsLine {
                HStack(spacing: 5) {
                    if let d {
                        if state.isLive, d.checks != .none { ChecksDot(checks: d.checks) }
                        if state == .open {
                            if d.inMergeQueue { QueueChip(position: d.queuePosition) }
                            ReviewChip(review: d.review)
                            if d.autoMerge && !d.inMergeQueue { Chip(text: "Auto-merge", symbol: "bolt.horizontal") }
                        } else if state == .draft {
                            Text("Draft").uiFont(size: 10.5).foregroundStyle(Theme.textFaint)
                        }
                        if let a = d.additions, let r = d.deletions {
                            HStack(spacing: 2.5) {
                                Text(verbatim: "+\(a)").foregroundStyle(Theme.green.opacity(0.85))
                                Text(verbatim: "−\(r)").foregroundStyle(Theme.red.opacity(0.85))
                            }
                            .uiFont(size: 10, weight: .medium, design: .monospaced)
                            .fixedSize()
                        }
                    }
                    if showsSeparateRepo {
                        Text(PRActions.shortRepo(ref))
                            .uiFont(size: 10, design: .monospaced)
                            .foregroundStyle(Theme.textFaint)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                }
                .padding(.leading, 20)
            }
        }
    }

    @ViewBuilder
    private func wideContent(numberText: String, titleText: String, state: PRState, details d: PRDetails?) -> some View {
        let showsSeparateRepo = showRepo && d?.title.isEmpty == false
        HStack(spacing: 7) {
            PRStateIcon(state: state)
            Text(verbatim: numberText)
                .uiFont(size: 11, weight: .semibold, design: .monospaced)
                .foregroundStyle(hovering ? Theme.accent : Theme.textDim)
                .fixedSize()
            Text(titleText)
                .uiFont(size: 12, weight: state.isLive ? .medium : .regular)
                .foregroundStyle(hovering ? Theme.text : (state.isLive ? Theme.text : Theme.textDim))
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: .infinity, alignment: .leading)
            if showsSeparateRepo {
                Text(PRActions.shortRepo(ref))
                    .uiFont(size: 10.5, design: .monospaced)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(1)
                    .fixedSize()
            }
            if let d {
                if state == .open {
                    if d.inMergeQueue { QueueChip(position: d.queuePosition) }
                    ReviewChip(review: d.review)
                    if d.autoMerge && !d.inMergeQueue { Chip(text: "Auto-merge", symbol: "bolt.horizontal") }
                }
                if state.isLive, d.checks != .none { ChecksDot(checks: d.checks) }
                if let a = d.additions, let r = d.deletions {
                    HStack(spacing: 2.5) {
                        Text(verbatim: "+\(a)").foregroundStyle(Theme.green.opacity(0.85))
                        Text(verbatim: "−\(r)").foregroundStyle(Theme.red.opacity(0.85))
                    }
                    .uiFont(size: 10.5, weight: .medium, design: .monospaced)
                    .fixedSize()
                }
            }
        }
    }

    private func compactHasMeta(state: PRState, details d: PRDetails?, showsSeparateRepo: Bool) -> Bool {
        if showsSeparateRepo { return true }
        guard let d else { return false }
        if state.isLive && d.checks != .none { return true }
        if state == .draft { return true }
        if state == .open && (d.inMergeQueue || d.review != .none || d.autoMerge) { return true }
        if d.additions != nil && d.deletions != nil { return true }
        return false
    }

    private func tooltip(details d: PRDetails?, state: PRState) -> String {
        var lines: [String] = []
        if let title = d?.title, !title.isEmpty {
            lines.append("\(PRLogic.numberLabel(ref.number)) \(title)")
        } else {
            lines.append("\(PRLogic.numberLabel(ref.number)) · \(PRActions.repo(ref))")
        }
        var meta: [String] = [state.rawValue.capitalized]
        if let branch = d?.headRefName, !branch.isEmpty { meta.append(branch) }
        lines.append(meta.joined(separator: " · "))
        lines.append(ref.url)
        return lines.joined(separator: "\n")
    }
}

// MARK: Card PR list (scales from 1 to hundreds of PRs)

/// Every PR linked to a card, cleanly linkable and scalable to hundreds of PRs:
/// - 1–5 PRs: crisp inline linked rows, no chrome clutter.
/// - 6+ PRs: search field, smart non-zero state filter chips, and a bounded windowed `VStack`.
struct PullRequestList: View {
    enum Style {
        /// Inside `CardDetailView` (340pt wide): compact 2-line rows and a tighter scroll height.
        case compact
        /// Inside `CardPRPopover` or expanded `CardDetailView` (480pt wide): single-line rows and a taller viewport.
        case wide
    }

    @Environment(AgentMonitor.self) private var agents
    @Environment(\.uiTextScale) private var textScale
    var pullRequests: [PullRequestRef]
    var style: Style = .compact
    var showHeader = true
    var openPR: (String) -> Void = PRActions.open
    var isExpanded = false
    var onToggleExpand: (() -> Void)? = nil

    @State private var filter: CardPRFilter = .all
    @State private var query = ""
    @State private var visibleLimit = Self.windowStep

    static let windowStep = 40
    private static let placeholderCardID = UUID(uuid: (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0))

    /// Deterministic viewport height for scrollable PR lists so popovers size predictably for 6 or 500 PRs.
    static func scrollHeight(rowCount: Int, style: Style, textScale: Double = 1) -> CGFloat {
        let scale = max(0.7, textScale)
        let rowHeight: CGFloat = (style == .compact ? 42 : 31) * scale
        let maxHeight: CGFloat = (style == .compact ? 228 : 400) * scale
        return min(maxHeight, CGFloat(max(rowCount, 1)) * rowHeight + 8)
    }

    var body: some View {
        let unique = CardPRListLogic.deduplicated(pullRequests)
        let items = unique.map { PRItem(cardID: Self.placeholderCardID, ref: $0, details: agents.prs.details($0.url)) }
        let counts = CardPRListLogic.counts(items)
        let activeFilter: CardPRFilter = counts.count(for: filter) > 0 ? filter : .all
        let visible = CardPRListLogic.visible(items, filter: activeFilter, query: query)
        let isLarge = unique.count > CardPRListLogic.compactLimit
        let showRepo = CardPRListLogic.hasMultipleRepos(unique)
        let filters = counts.availableFilters
        let scrollThreshold = style == .compact ? 4 : 10

        VStack(alignment: .leading, spacing: 6) {
            if showHeader {
                header(counts: counts, isLarge: isLarge)
            }
            if isLarge {
                searchBar
                if !filters.isEmpty {
                    filterBar(filters: filters, counts: counts, activeFilter: activeFilter)
                }
            }
            listContainer(visible: visible, total: unique.count, showRepo: showRepo, scrollThreshold: scrollThreshold)
            if isLarge, activeFilter != .all || !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, !visible.isEmpty {
                HStack(spacing: 6) {
                    Text("Showing \(visible.count) of \(unique.count)")
                        .uiFont(size: 10.5)
                        .foregroundStyle(Theme.textFaint)
                    Spacer(minLength: 0)
                    Button("Reset") {
                        filter = .all
                        query = ""
                    }
                    .buttonStyle(.plain)
                    .uiFont(size: 10.5, weight: .medium)
                    .foregroundStyle(Theme.accent)
                }
                .padding(.horizontal, 2)
            }
        }
        .task(id: unique.map(\.url)) {
            let ordered = CardPRListLogic.refreshOrder(unique) { agents.prs.details($0) }
            await agents.prs.refresh(ordered, force: unique.count <= CardPRListLogic.forceRefreshLimit)
        }
        .onChange(of: filter) { _, _ in visibleLimit = Self.windowStep }
        .onChange(of: query) { _, _ in visibleLimit = Self.windowStep }
    }

    private func header(counts: CardPRCounts, isLarge: Bool) -> some View {
        HStack(spacing: 5) {
            Image(systemName: "arrow.triangle.pull")
                .uiFont(size: 10, weight: .semibold)
                .foregroundStyle(Theme.textDim)
            Text(counts.total == 1 ? "Pull request" : "Pull requests")
                .uiFont(size: 11, weight: .semibold)
                .foregroundStyle(Theme.textDim)
            if counts.total > 1 {
                Text(verbatim: "\(counts.total)")
                    .uiFont(size: 10, weight: .semibold, design: .monospaced)
                    .foregroundStyle(Theme.textDim)
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1)
                    .background(Theme.ink.opacity(0.08), in: Capsule())
            }
            if counts.total > 1, !counts.summary.isEmpty {
                Text(counts.summary)
                    .uiFont(size: 10.5)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            Spacer(minLength: 4)
            if agents.prs.isRefreshing {
                Spinner(color: Theme.textDim, size: 9)
            }
            if let onToggleExpand, isLarge {
                Button(action: onToggleExpand) {
                    Image(systemName: isExpanded ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right")
                        .uiFont(size: 10, weight: .semibold)
                        .foregroundStyle(Theme.textDim)
                        .frame(width: 20, height: 18)
                        .background(Theme.ink.opacity(0.06), in: RoundedRectangle(cornerRadius: 4))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(isExpanded ? "Compact pull request list" : "Expand pull request list")
                .accessibilityLabel(isExpanded ? "Compact pull request list" : "Expand pull request list")
            }
        }
    }

    private var searchBar: some View {
        HStack(spacing: 5) {
            Image(systemName: "magnifyingglass")
                .uiFont(size: 10.5)
                .foregroundStyle(Theme.textFaint)
            TextField("Filter #number, title, repo…", text: $query)
                .textFieldStyle(.plain)
                .uiFont(size: 11.5)
                .foregroundStyle(Theme.text)
                .accessibilityLabel("Filter pull requests")
            if !query.isEmpty {
                Button { query = "" } label: {
                    Image(systemName: "xmark.circle.fill")
                        .uiFont(size: 10.5)
                        .foregroundStyle(Theme.textFaint)
                }
                .buttonStyle(.plain)
                .help("Clear search")
                .accessibilityLabel("Clear search")
            }
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 4.5)
        .background(Theme.canvas, in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.hairline, lineWidth: 0.75))
    }

    private func filterBar(filters: [CardPRFilter], counts: CardPRCounts, activeFilter: CardPRFilter) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 4) {
                ForEach(filters) { f in
                    let n = counts.count(for: f)
                    Button { filter = f } label: {
                        Chip(text: "\(f.rawValue) \(n)", tint: activeFilter == f ? chipTint(f) : nil)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private func chipTint(_ f: CardPRFilter) -> Color {
        switch f {
        case .all: Theme.blue
        case .open: Theme.green
        case .failing: Theme.red
        case .merged: Theme.purple
        case .closed: Theme.textDim
        }
    }

    @ViewBuilder
    private func listContainer(visible: [PRItem], total: Int, showRepo: Bool, scrollThreshold: Int) -> some View {
        Group {
            if visible.isEmpty {
                VStack(spacing: 5) {
                    Text("No matching pull requests")
                        .uiFont(size: 11.5)
                        .foregroundStyle(Theme.textFaint)
                    if filter != .all || !query.isEmpty {
                        Button("Clear filter") {
                            filter = .all
                            query = ""
                        }
                        .buttonStyle(.plain)
                        .uiFont(size: 11, weight: .medium)
                        .foregroundStyle(Theme.accent)
                    }
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 16)
            } else if visible.count <= scrollThreshold {
                VStack(alignment: .leading, spacing: 0) {
                    rows(visible, showRepo: showRepo)
                }
                .padding(3)
            } else {
                let shown = visible.count > visibleLimit ? Array(visible.prefix(visibleLimit)) : visible
                let hiddenCount = visible.count - shown.count
                ScrollView(.vertical) {
                    VStack(alignment: .leading, spacing: 0) {
                        rows(shown, showRepo: showRepo)
                        if hiddenCount > 0 {
                            let nextBatch = min(Self.windowStep, hiddenCount)
                            Rectangle()
                                .fill(Theme.hairline.opacity(0.45))
                                .frame(height: 0.5)
                                .padding(.horizontal, 8)
                            HStack(spacing: 8) {
                                Button {
                                    visibleLimit = min(visible.count, visibleLimit + Self.windowStep)
                                } label: {
                                    HStack(spacing: 4) {
                                        Image(systemName: "chevron.down").uiFont(size: 8.5, weight: .semibold)
                                        Text("Show \(nextBatch) more")
                                        if hiddenCount > nextBatch {
                                            Text("(\(hiddenCount) hidden)").foregroundStyle(Theme.textFaint)
                                        }
                                    }
                                    .uiFont(size: 11, weight: .medium)
                                    .foregroundStyle(Theme.textDim)
                                    .padding(.vertical, 5)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                Spacer(minLength: 0)
                                if hiddenCount > nextBatch {
                                    Button("Show all") { visibleLimit = visible.count }
                                        .buttonStyle(.plain)
                                        .uiFont(size: 11, weight: .medium)
                                        .foregroundStyle(Theme.accent)
                                        .padding(.vertical, 5)
                                }
                            }
                            .padding(.horizontal, 8)
                        }
                    }
                    .padding(3)
                }
                .frame(height: Self.scrollHeight(rowCount: visible.count, style: style, textScale: textScale))
            }
        }
        .background(Theme.ink.opacity(Theme.isDark ? 0.03 : 0.025), in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Theme.hairline, lineWidth: 0.75))
    }

    @ViewBuilder
    private func rows(_ items: [PRItem], showRepo: Bool) -> some View {
        let firstID = items.first?.id
        ForEach(items) { item in
            if item.id != firstID {
                Rectangle()
                    .fill(Theme.hairline.opacity(0.45))
                    .frame(height: 0.5)
                    .padding(.horizontal, 8)
            }
            CardPRRow(ref: item.ref, style: style, showRepo: showRepo, openPR: openPR)
        }
    }
}

/// A note when gh can't add titles, checks and reviews.
struct GHHint: View {
    @Environment(AgentMonitor.self) private var agents
    var body: some View {
        switch agents.prs.gh {
        case .missing:
            Text("Install the GitHub CLI (gh) to see titles, checks and reviews.")
                .uiFont(size: 11).foregroundStyle(Theme.textFaint)
        case .signedOut:
            Text("Run `gh auth login` to see titles, checks and reviews.")
                .uiFont(size: 11).foregroundStyle(Theme.textFaint)
        case .unknown, .ready:
            if let until = agents.prs.pausedUntil {
                Text("GitHub rate limit low · PR updates paused until \(until.formatted(date: .omitted, time: .shortened))")
                    .uiFont(size: 11).foregroundStyle(Theme.textFaint)
                    .help("Clawban stops polling PRs while fewer than \(PRPolling.lowRemaining) GitHub API points are left this hour.")
            }
        }
    }
}

/// The popover behind a card's PR link: searchable, filterable, windowed for 1 to hundreds of PRs.
struct CardPRPopover: View {
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.uiTextScale) private var textScale
    @Environment(\.dismiss) private var dismiss
    var card: Card

    var body: some View {
        let prs = card.agent?.pullRequests ?? []
        let unique = CardPRListLogic.deduplicated(prs)
        let reviewable = PRLogic.reviewable(unique.map { ($0, agents.prs.box($0.url).details) })
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                if let l = card.linearIssue {
                    Text(l.identifier)
                        .uiFont(size: 11, weight: .semibold, design: .monospaced)
                        .foregroundStyle(Theme.textFaint)
                }
                Text(card.title)
                    .uiFont(size: 13, weight: .semibold)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Spacer(minLength: 4)
            }
            PullRequestList(pullRequests: prs, style: .wide, showHeader: true)
            HStack {
                GHHint()
                Spacer()
                if reviewable.count > 1 && reviewable.count <= CardPRListLogic.openAllLimit {
                    Button("Open all \(reviewable.count) open") {
                        for pr in reviewable { PRActions.open(pr.url) }
                        dismiss()
                    }
                    .buttonStyle(CardButtonStyle(prominent: true))
                }
            }
        }
        .padding(12)
        .frame(width: 480 * textScale)
        .background(Theme.column)
    }
}
