import SwiftUI

/// Marks the text and icon of a PR link in chat so a hover can tell which PR is under the pointer.
struct PRLinkAttribute: TextAttribute {
    var url: String
}

/// One PR link's place in a chat `Text`: its URL and where it is drawn (a link that wraps has one per line).
struct PRLinkRect: Equatable {
    var url: String
    var rect: CGRect
}

/// What a hover over the chat text found.
enum PRHoverLogic {
    /// The link whose box holds `point`, with a little slack so the gap between words doesn't flicker.
    static func link(at point: CGPoint, in links: [PRLinkRect], slop: CGFloat = 2) -> PRLinkRect? {
        links.first { $0.rect.insetBy(dx: -slop, dy: -slop).contains(point) }
    }

    /// Every link's rect from a text layout, merged per URL and line, in the text's own coordinates.
    @MainActor static func links(in layouts: [Text.LayoutKey.AnchoredLayout], proxy: GeometryProxy) -> [PRLinkRect] {
        var out: [PRLinkRect] = []
        for anchored in layouts {
            let origin = proxy[anchored.origin]
            for line in anchored.layout {
                var current: PRLinkRect?
                for run in line {
                    guard let attribute = run[PRLinkAttribute.self] else {
                        if let c = current { out.append(c); current = nil }
                        continue
                    }
                    let box = run.typographicBounds.rect.offsetBy(dx: origin.x, dy: origin.y)
                    if var c = current, c.url == attribute.url {
                        c.rect = c.rect.union(box)
                        current = c
                    } else {
                        if let c = current { out.append(c) }
                        current = PRLinkRect(url: attribute.url, rect: box)
                    }
                }
                if let c = current { out.append(c) }
            }
        }
        return out
    }
}

private struct PRLinkRectsKey: PreferenceKey {
    static let defaultValue: [PRLinkRect] = []
    static func reduce(value: inout [PRLinkRect], nextValue: () -> [PRLinkRect]) { value += nextValue() }
}

extension View {
    /// Shows a card with the PR's title and state while the pointer rests on a PR link in this chat text.
    func prHoverCard() -> some View { modifier(PRHoverCardModifier()) }
}

private struct PRHoverCardModifier: ViewModifier {
    @Environment(\.chatPRSource) private var source
    @State private var links: [PRLinkRect] = []
    /// The link the pointer is on right now.
    @State private var over: PRLinkRect?
    /// The link the card is showing for.
    @State private var shown: PRLinkRect?
    @State private var overCard = false
    @State private var pending: Task<Void, Never>?

    func body(content: Content) -> some View {
        if source == nil {
            content
        } else {
            content
                .overlayPreferenceValue(Text.LayoutKey.self) { layouts in
                    GeometryReader { proxy in
                        Color.clear.preference(key: PRLinkRectsKey.self, value: PRHoverLogic.links(in: layouts, proxy: proxy))
                    }
                    .allowsHitTesting(false)
                }
                .onPreferenceChange(PRLinkRectsKey.self) { links = $0 }
                .onContinuousHover { phase in
                    switch phase {
                    case .active(let point): move(to: PRHoverLogic.link(at: point, in: links))
                    case .ended: move(to: nil)
                    }
                }
                .popover(item: $shown, attachmentAnchor: .rect(.rect(shown?.rect ?? .zero)), arrowEdge: .bottom) { link in
                    PRHoverCardView(url: link.url)
                        .onHover { overCard = $0; if !$0 { move(to: over) } }
                }
                .onDisappear { pending?.cancel() }
        }
    }

    /// Opens the card after the pointer rests on a link, and closes it a moment after the pointer leaves, so it can
    /// cross the gap to the card.
    private func move(to link: PRLinkRect?) {
        if link?.url == over?.url, link?.rect == over?.rect { return }
        over = link
        pending?.cancel()
        if let link {
            if shown?.url == link.url { return }
            pending = Task {
                try? await Task.sleep(for: .milliseconds(shown == nil ? 450 : 150))
                guard !Task.isCancelled else { return }
                shown = link
            }
        } else if shown != nil {
            pending = Task {
                try? await Task.sleep(for: .milliseconds(180))
                guard !Task.isCancelled, !overCard else { return }
                shown = nil
            }
        }
    }
}

extension PRLinkRect: Identifiable {
    var id: String { url }
}

/// The card: the PR's repository and number, its title, and what gh reports about it.
struct PRHoverCardView: View {
    @Environment(\.chatPRSource) private var source
    var url: String

    var body: some View {
        let d = source?.details(url)
        let parts = PROpener.parse(url)
        let state = ChatPRBadge.state(d) ?? .unknown
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 5) {
                PRStateIcon(state: state, size: 11)
                Text(verbatim: [parts.map { "\($0.owner)/\($0.repo)" }, d.map { PRLogic.numberLabel($0.number) }]
                    .compactMap { $0 }.joined(separator: " "))
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textDim)
                    .lineLimit(1)
            }
            if let title = d?.title, !title.isEmpty {
                Text(verbatim: title)
                    .dsFont(.title)
                    .foregroundStyle(Theme.text)
                    .lineLimit(3)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let d {
                FlowChips(chips: PRHoverCardView.chips(d, state: state))
                if let branch = d.headRefName, !branch.isEmpty {
                    HStack(spacing: 4) {
                        Image(systemName: "arrow.triangle.branch").dsFont(.micro)
                        Text(verbatim: branch).dsFont(.mono).lineLimit(1).truncationMode(.middle)
                    }
                    .foregroundStyle(Theme.textDim)
                }
                if let line = PRHoverCardView.footer(d, state: state) {
                    Text(verbatim: line).dsFont(.mono).foregroundStyle(Theme.textFaint)
                }
            }
        }
        .padding(12)
        .frame(width: 300, alignment: .leading)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
    }

    /// The facts worth a glance: state, checks, review, conflicts, auto-merge, size of the change.
    static func chips(_ d: PRDetails, state: PRState) -> [PRHoverChip] {
        var chips = [PRHoverChip(text: state.rawValue.capitalized, tint: Theme.prColor(state), symbol: nil)]
        if state.isLive {
            switch d.checks {
            case .passing: chips.append(.init(text: "Checks passing", tint: Theme.green, symbol: "checkmark.circle"))
            case .failing: chips.append(.init(text: "Checks failing", tint: Theme.redText, symbol: "xmark.circle"))
            case .pending: chips.append(.init(text: "Checks running", tint: Theme.amberText, symbol: "clock"))
            case .none: break
            }
            switch d.review {
            case .approved: chips.append(.init(text: "Approved", tint: Theme.green, symbol: "checkmark"))
            case .changesRequested: chips.append(.init(text: "Changes requested", tint: Theme.redText, symbol: "exclamationmark.bubble"))
            case .reviewRequired: chips.append(.init(text: "Review required", tint: Theme.amberText, symbol: "person.crop.circle.badge.questionmark"))
            case .none: break
            }
            if d.mergeable == .conflicting { chips.append(.init(text: "Conflicts", tint: Theme.redText, symbol: "exclamationmark.triangle")) }
            if d.inMergeQueue {
                chips.append(.init(text: d.queuePosition.map { "In queue · \($0)" } ?? "In merge queue", tint: Theme.purple, symbol: "arrow.triangle.merge"))
            } else if d.autoMerge {
                chips.append(.init(text: "Auto-merge", tint: nil, symbol: "bolt.horizontal"))
            }
        }
        return chips
    }

    /// "+120 −8" and, for a merged PR, when.
    static func footer(_ d: PRDetails, state: PRState) -> String? {
        var parts: [String] = []
        if let a = d.additions, let r = d.deletions { parts.append("+\(a) −\(r)") }
        if state == .merged, let at = d.mergedAt { parts.append("merged " + at.formatted(.relative(presentation: .named))) }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}

struct PRHoverChip: Identifiable, Equatable {
    var text: String
    var tint: Color?
    var symbol: String?
    var id: String { text }
}

/// Chips laid out left to right, wrapping when the row is full.
private struct FlowChips: View {
    var chips: [PRHoverChip]

    var body: some View {
        WrappingRow(spacing: 5) {
            ForEach(chips) { Chip(text: $0.text, tint: $0.tint, symbol: $0.symbol) }
        }
    }
}

private struct WrappingRow: Layout {
    var spacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        arrange(width: proposal.width ?? .infinity, subviews: subviews).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let placed = arrange(width: bounds.width, subviews: subviews)
        for (subview, frame) in zip(subviews, placed.frames) {
            subview.place(at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY), proposal: .unspecified)
        }
    }

    private func arrange(width: CGFloat, subviews: Subviews) -> (size: CGSize, frames: [CGRect]) {
        var frames: [CGRect] = []
        var x: CGFloat = 0, y: CGFloat = 0, rowHeight: CGFloat = 0, maxX: CGFloat = 0
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > 0, x + size.width > width { x = 0; y += rowHeight + spacing; rowHeight = 0 }
            frames.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
            maxX = max(maxX, x - spacing)
        }
        return (CGSize(width: maxX, height: y + rowHeight), frames)
    }
}
