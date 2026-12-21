import SwiftUI

/// Subtle context-pressure pill shown in the Captain Panel, Shipping Yard, and Mission Workbench headers once a
/// coordinator reaches elevated (>= 65%, amber) or high (>= 80%, red) context usage. Hidden while healthy.
/// Clicking opens the digest-check popover with a one-click manual **Recycle with Digest** action (D5: never auto-recycles).
struct ContextPressurePill: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var boardID: UUID
    var targetRole: SessionRecycler.TargetRole
    var mateLink: MateLink
    var chat: MateChat? = nil
    /// Disable when a parent view (such as `MatePanel`) already owns the turn-completion refresh hook.
    var autoRefresh: Bool = true

    @State private var showing = false

    private var health: ContextHealth? {
        agents.contextHealthByThread[mateLink.threadID]
    }

    var body: some View {
        Group {
            if let health, (!health.isHealthy || showing) {
                let fillTint: Color = health.level == .high ? Theme.red : (health.level == .elevated ? Theme.amber : Theme.green)
                let textTint: Color = health.level == .high ? Theme.redText : (health.level == .elevated ? Theme.amberText : Theme.green)
                let symbol: String = health.level == .high
                    ? "gauge.with.dots.needle.100percent"
                    : (health.level == .elevated ? "gauge.with.dots.needle.67percent" : "checkmark.circle.fill")
                Button { showing.toggle() } label: {
                    HStack(spacing: 4) {
                        Image(systemName: symbol)
                            .dsFont(.micro)
                        Text(health.pillLabel)
                            .uiFont(size: DS.TypeRole.micro.pointSize, weight: DS.TypeRole.micro.defaultWeight, design: .monospaced) { $0.monospacedDigit() }
                            .lineLimit(1)
                    }
                    .foregroundStyle(textTint)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2.5)
                    .background(
                        fillTint.opacity(Theme.isDark ? 0.12 : 0.10),
                        in: RoundedRectangle(cornerRadius: DS.Radius.sm)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: DS.Radius.sm)
                            .strokeBorder(fillTint.opacity(0.35), lineWidth: 0.75)
                    )
                    .fixedSize()
                }
                .buttonStyle(.plain)
                .pointerStyle(.link)
                .help("Coordinator context pressure (\(health.compactRatioLabel)). Click to check handoff digest or recycle session.")
                .accessibilityLabel("Context pressure: \(health.pillLabel)")
                .accessibilityIdentifier("context-pressure-pill")
                .popover(isPresented: $showing, arrowEdge: .bottom) {
                    ContextRecyclePopover(
                        boardID: boardID,
                        targetRole: targetRole,
                        mateLink: mateLink,
                        health: health
                    )
                    .environment(store)
                    .environment(agents)
                }
            }
        }
        .onChange(of: chat?.runState) { oldState, newState in
            guard autoRefresh else { return }
            if oldState == .running, let newState, newState != .running {
                let tid = mateLink.threadID
                Task { await agents.refreshContextPressure(force: true, turnCompletedThreads: [tid]) }
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .openContextPressurePopover)) { note in
            if let targetBoard = note.object as? UUID, targetBoard != boardID { return }
            if let h = health, !h.isHealthy {
                showing = true
            }
        }
    }
}

private struct ContextRecyclePopover: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var boardID: UUID
    var targetRole: SessionRecycler.TargetRole
    var mateLink: MateLink
    var health: ContextHealth

    @State private var digestStatus: SessionRecycler.DigestStatus = .missing
    @State private var isRecycling = false
    @State private var waitingForDigest = false
    @State private var promptSentAt: Date?
    @State private var recycledNotice: String?
    @State private var errorMessage: String?

    private var currentBoard: Board? { store.board(boardID) }
    private var liveLink: MateLink {
        currentBoard.flatMap { SessionRecycler.liveLink(on: $0, role: targetRole) } ?? mateLink
    }

    var body: some View {
        let fillTint: Color = health.level == .high ? Theme.red : (health.level == .elevated ? Theme.amber : Theme.green)
        let textTint: Color = health.level == .high ? Theme.redText : (health.level == .elevated ? Theme.amberText : Theme.green)
        VStack(alignment: .leading, spacing: 11) {
            // Header row
            HStack(spacing: 8) {
                Image(systemName: health.level == .high ? "gauge.with.dots.needle.100percent" : "gauge.with.dots.needle.67percent")
                    .dsFont(.title)
                    .foregroundStyle(textTint)
                VStack(alignment: .leading, spacing: 1) {
                    Text("Context pressure · \(health.pillLabel)")
                        .dsFont(.body, weight: .semibold)
                        .foregroundStyle(Theme.text)
                    Text("\(health.compactRatioLabel) · \(health.isApproximate ? "post-compaction estimate" : "exact token usage")")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textDim)
                }
                Spacer(minLength: 4)
                Text(health.level.label.uppercased())
                    .dsFont(.micro, weight: .bold)
                    .foregroundStyle(textTint)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(fillTint.opacity(Theme.isDark ? 0.14 : 0.11), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(fillTint.opacity(0.35), lineWidth: 0.75))
            }

            Rectangle().fill(Theme.hairline).frame(height: 1)

            // Session-bound handoff digest status
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    Image(systemName: digestStatus.isFresh ? "checkmark.seal.fill" : "exclamationmark.triangle.fill")
                        .dsFont(.meta, weight: .semibold)
                        .foregroundStyle(digestStatus.isFresh ? Theme.green : Theme.amberText)
                    Text(digestStatus.isFresh ? "Session-bound handoff digest ready" : "Handoff digest check")
                        .dsFont(.meta, weight: .semibold)
                        .foregroundStyle(Theme.text)
                }

                Text(digestStatus.humanSummary)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                    .fixedSize(horizontal: false, vertical: true)

                if let prov = digestStatus.provenance {
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 4) {
                            Text("Written:")
                                .foregroundStyle(Theme.textFaint)
                            Text("\(Self.relativeTime(prov.writtenAt, now: agents.now())) (\(prov.writtenAt.formatted(date: .omitted, time: .shortened)))")
                                .foregroundStyle(Theme.text)
                        }
                        HStack(spacing: 4) {
                            Text("Session:")
                                .foregroundStyle(Theme.textFaint)
                            Text(prov.sessionID)
                                .foregroundStyle(prov.sessionID == liveLink.threadID ? Theme.green : Theme.amberText)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                        HStack(spacing: 4) {
                            Text("Source:")
                                .foregroundStyle(Theme.textFaint)
                            Text(prov.pathOrCanvasID)
                                .foregroundStyle(Theme.textDim)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                    }
                    .dsFont(.mono)
                    .padding(8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(Theme.canvas))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
                }
            }

            if waitingForDigest {
                HStack(spacing: 6) {
                    ProgressView().controlSize(.mini)
                    Text("Waiting for fresh digest…")
                        .dsFont(.meta, weight: .medium)
                        .foregroundStyle(Theme.amberText)
                    if let sent = promptSentAt {
                        Text("prompted \(Self.relativeTime(sent, now: agents.now()))")
                            .dsFont(.micro, tabular: true)
                            .foregroundStyle(Theme.textFaint)
                    }
                }
            }

            if let recycledNotice {
                HStack(spacing: 6) {
                    Image(systemName: "checkmark.circle.fill")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.green)
                    Text(recycledNotice)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.green)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            if let errorMessage {
                Text(errorMessage)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.redText)
                    .fixedSize(horizontal: false, vertical: true)
            }

            // Action bar
            HStack(spacing: 8) {
                Button {
                    Task { await triggerRecycle() }
                } label: {
                    HStack(spacing: 5) {
                        if isRecycling {
                            ProgressView().controlSize(.mini)
                        } else {
                            Image(systemName: "arrow.triangle.2.circlepath")
                                .dsFont(.micro)
                        }
                        Text(isRecycling ? "Recycling…" : (waitingForDigest ? "Waiting for fresh digest…" : "Recycle with Digest"))
                    }
                }
                .buttonStyle(ActionButtonStyle(tier: .primary, tint: digestStatus.isFresh ? Theme.accent : Theme.amber))
                .disabled(isRecycling)
                .accessibilityIdentifier("recycle-with-digest-button")

                Button("Re-check") {
                    refreshDigestStatus()
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .disabled(isRecycling)
            }
        }
        .padding(14)
        .frame(width: 390, alignment: .leading)
        .background(Theme.card)
        .onAppear { refreshDigestStatus() }
        .onChange(of: currentBoard?.handoffDigest) { refreshDigestStatus() }
        .onChange(of: currentBoard?.minionHandoffDigest) { refreshDigestStatus() }
    }

    private func refreshDigestStatus() {
        guard let board = currentBoard else { return }
        let status = SessionRecycler.checkDigest(
            board: board,
            role: targetRole,
            liveLink: liveLink,
            store: store,
            now: agents.now()
        )
        digestStatus = status
        if status.isFresh {
            waitingForDigest = false
        }
    }

    private func triggerRecycle() async {
        errorMessage = nil
        recycledNotice = nil
        isRecycling = true
        defer { isRecycling = false }
        do {
            let deps = ClawbanApp.isDemo ? DemoData.demoRecycleDependencies(store: store, agents: agents) : nil
            let outcome = try await SessionRecycler.recycle(
                boardID: boardID,
                role: targetRole,
                store: store,
                agents: agents,
                dependencies: deps
            )
            switch outcome {
            case .waitingForFreshDigest(let reason, let sentAt):
                digestStatus = reason
                promptSentAt = sentAt
                waitingForDigest = true
            case .recycled(let oldID, let newID, let settled, _):
                waitingForDigest = false
                let settleNote = settled ? "old session \(oldID) settled" : "old session \(oldID) left open"
                recycledNotice = "Recycled to \(newID) (\(settleNote)). Outbox, PR watches, and instructions preserved."
                refreshDigestStatus()
            case .abortedStaleCurrentSession:
                errorMessage = "Coordinator changed before cutover; recycle aborted safely."
                refreshDigestStatus()
            }
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private static func relativeTime(_ date: Date, now: Date) -> String {
        let s = max(0, Int(now.timeIntervalSince(date)))
        if s < 60 { return "\(s)s ago" }
        if s < 3600 { return "\(s / 60)m ago" }
        let h = s / 3600
        let m = (s % 3600) / 60
        return m > 0 ? "\(h)h \(m)m ago" : "\(h)h ago"
    }
}

extension Notification.Name {
    static let openContextPressurePopover = Notification.Name("clawban.openContextPressurePopover")
}
