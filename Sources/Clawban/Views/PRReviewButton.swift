import SwiftUI

// MARK: Logic

extension PRLogic {
    /// The PRs a Review button offers: open or draft (gh's state when cached, otherwise T3's), most urgent first.
    /// Merged, closed and PRs neither side has reported are left out.
    static func reviewable(_ prs: [(PullRequestRef, PRDetails?)]) -> [PullRequestRef] {
        let kept = prs.filter { let s = state($0.0, $0.1); return s == .open || s == .draft }
            .map { PRItem(cardID: UUID(uuid: UUID_NULL), ref: $0.0, details: $0.1) }
        return sorted(kept).map(\.ref)
    }

    /// "Review" for one PR, "Review 3" for several.
    static func reviewLabel(_ count: Int) -> String {
        count > 1 ? "Review " + String(count) : "Review"
    }

    /// Hover text for a Review button: where a click goes, per Settings → "Open pull requests in".
    static func reviewHelp(_ prs: [PullRequestRef], target: PROpener.Target) -> String {
        guard prs.count == 1 else { return "Choose which of \(prs.count) open PRs to review" }
        let place = switch target {
        case .browser: "in the browser"
        case .linearApp: "in Linear"
        case .donzoCode: "in Donzo Code"
        case .custom: "with your custom link (Settings)"
        }
        return "Review PR " + numberLabel(prs[0].number) + " " + place
    }
}

// MARK: Button

/// Review for a card's open PRs, on board cards. One PR: a click opens it via `PROpener` (browser, Donzo Code or a
/// custom URL, per Settings). Several: a click shows a popover to pick one, or open all.
/// A click-to-open popover rather than hover: hover popovers flicker in lists and vanish on the way to the rows.
struct PRReviewButton: View {
    @Environment(AgentMonitor.self) private var agents
    var pullRequests: [PullRequestRef]
    @State private var picking = false

    var body: some View {
        let prs = PRLogic.reviewable(pullRequests.map { ($0, agents.prs.box($0.url).details) })
        if !prs.isEmpty {
            Button {
                if prs.count == 1 { PRActions.open(prs[0].url) } else { picking.toggle() }
            } label: {
                Text(verbatim: PRLogic.reviewLabel(prs.count))
            }
            .buttonStyle(CardButtonStyle())
            .help(PRLogic.reviewHelp(prs, target: PROpener.currentTarget))
            .popover(isPresented: $picking, arrowEdge: .bottom) {
                PRReviewPicker(pullRequests: prs) { picking = false }.environment(agents)
            }
        }
    }
}

/// A small icon button that lights up blue on hover, sized for a sidebar row.
struct CompactIconButtonStyle: ButtonStyle {
    @State private var hovering = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .uiFont(size: 11, weight: .semibold)
            .foregroundStyle(hovering ? Theme.accent : Theme.textDim)
            .padding(.horizontal, 3)
            .padding(.vertical, 1.5)
            .background(Theme.accent.opacity(configuration.isPressed ? 0.28 : (hovering ? 0.16 : 0)),
                        in: RoundedRectangle(cornerRadius: 4))
            .contentShape(Rectangle())
            .onHover { hovering = $0 }
            .animation(Theme.snappy, value: hovering)
    }
}

// MARK: Picker

/// The popover behind a Review button with several PRs: searchable, virtualized for hundreds of open PRs,
/// one row per PR (click to open it), and "Open all" when the list is small.
struct PRReviewPicker: View {
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.uiTextScale) private var textScale
    var pullRequests: [PullRequestRef]
    /// Where a picked PR opens; per Settings unless the caller says otherwise.
    var openPR: (String) -> Void = PRActions.open
    var dismiss: () -> Void

    @State private var query = ""

    private static let placeholderCardID = UUID(uuid: (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0))

    static func scrollHeight(rowCount: Int, textScale: Double = 1) -> CGFloat {
        let scale = max(0.7, textScale)
        return min(340 * scale, CGFloat(max(rowCount, 1)) * 42 * scale + 4)
    }

    var body: some View {
        let unique = CardPRListLogic.deduplicated(pullRequests)
        let isLarge = unique.count > CardPRListLogic.compactLimit
        let filtered: [PullRequestRef] = {
            let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { return unique }
            return unique.filter { pr in
                CardPRListLogic.matchesQuery(
                    PRItem(cardID: Self.placeholderCardID, ref: pr, details: agents.prs.details(pr.url)),
                    query: trimmed
                )
            }
        }()

        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text("Review which PR?")
                    .uiFont(size: 13, weight: .semibold)
                    .foregroundStyle(Theme.text)
                if unique.count > 1 {
                    Text(verbatim: "\(unique.count)")
                        .uiFont(size: 10.5, weight: .semibold, design: .monospaced)
                        .foregroundStyle(Theme.textDim)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .background(Theme.ink.opacity(0.08), in: Capsule())
                }
                Spacer()
                if agents.prs.isRefreshing { Spinner(color: Theme.textDim, size: 10) }
            }
            if isLarge {
                HStack(spacing: 5) {
                    Image(systemName: "magnifyingglass")
                        .uiFont(size: 10.5)
                        .foregroundStyle(Theme.textFaint)
                    TextField("Filter #number, title, repo…", text: $query)
                        .textFieldStyle(.plain)
                        .uiFont(size: 11.5)
                        .foregroundStyle(Theme.text)
                    if !query.isEmpty {
                        Button { query = "" } label: {
                            Image(systemName: "xmark.circle.fill")
                                .uiFont(size: 10.5)
                                .foregroundStyle(Theme.textFaint)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 7)
                .padding(.vertical, 4.5)
                .background(Theme.canvas, in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.hairline, lineWidth: 0.75))
            }
            if filtered.isEmpty {
                Text("No matching pull requests")
                    .uiFont(size: 11.5)
                    .foregroundStyle(Theme.textFaint)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 14)
            } else if filtered.count <= 7 {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(filtered, id: \.url) { pr in
                        PRReviewPickerRow(ref: pr, openPR: openPR) { open([pr]) }
                    }
                }
            } else {
                ScrollView(.vertical) {
                    VStack(alignment: .leading, spacing: 2) {
                        ForEach(filtered, id: \.url) { pr in
                            PRReviewPickerRow(ref: pr, openPR: openPR) { open([pr]) }
                        }
                    }
                }
                .frame(height: Self.scrollHeight(rowCount: filtered.count, textScale: textScale))
            }
            Divider()
            HStack {
                GHHint()
                Spacer()
                if filtered.count > 1 && filtered.count <= CardPRListLogic.openAllLimit {
                    Button("Open all \(filtered.count)") { open(filtered) }
                        .buttonStyle(CardButtonStyle(prominent: true))
                } else if filtered.count > CardPRListLogic.openAllLimit {
                    Text("\(filtered.count) open PRs")
                        .uiFont(size: 11)
                        .foregroundStyle(Theme.textFaint)
                }
            }
        }
        .padding(10)
        .frame(width: 420 * textScale)
        .background(Theme.column)
        // Fills in titles and checks for PRs not fetched lately; cached ones aren't refetched.
        .task(id: unique.map(\.url)) {
            await agents.prs.refresh(unique.map(\.url), force: false)
        }
    }

    private func open(_ prs: [PullRequestRef]) {
        for pr in prs { openPR(pr.url) }
        dismiss()
    }
}

/// One PR in the picker: state, number and title over the repo, then review and checks when gh has them.
private struct PRReviewPickerRow: View {
    @Environment(AgentMonitor.self) private var agents
    var ref: PullRequestRef
    var openPR: (String) -> Void = PRActions.open
    var action: () -> Void
    @State private var hovering = false
    @State private var copied = false

    var body: some View {
        let d = agents.prs.box(ref.url).details
        let state = PRLogic.state(ref, d)
        HStack(spacing: 5) {
            Button(action: action) {
                HStack(spacing: 7) {
                    PRStateIcon(state: state)
                    VStack(alignment: .leading, spacing: 1) {
                        HStack(spacing: 5) {
                            Text(verbatim: PRLogic.numberLabel(ref.number))
                                .uiFont(size: 11, weight: .semibold, design: .monospaced)
                                .foregroundStyle(hovering ? Theme.accent : Theme.textDim)
                            if let title = d?.title, !title.isEmpty {
                                Text(title)
                                    .uiFont(size: 12)
                                    .foregroundStyle(Theme.text)
                                    .lineLimit(1)
                                    .truncationMode(.tail)
                            }
                        }
                        Text(PRActions.repo(ref))
                            .uiFont(size: 10.5)
                            .foregroundStyle(Theme.textFaint)
                            .lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    if let d {
                        if state == .open { ReviewChip(review: d.review) }
                        ChecksDot(checks: d.checks)
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .pointerStyle(.link)
            .help(d.map { "\($0.title)\n\(ref.url)" } ?? ref.url)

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
            }

            Image(systemName: "arrow.up.right")
                .uiFont(size: 9.5, weight: .semibold)
                .foregroundStyle(hovering ? Theme.accent : Theme.textFaint)
                .allowsHitTesting(false)
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 5)
        .background(hovering ? Theme.ink.opacity(0.06) : .clear, in: RoundedRectangle(cornerRadius: 6))
        .contentShape(Rectangle())
        .onHover { hovering = $0 }
        .prLabelPrefetch(ref.url)
        .contextMenu {
            PRRowContextMenu(ref: ref, openPR: openPR)
        }
    }
}
