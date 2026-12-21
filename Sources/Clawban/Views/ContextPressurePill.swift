import SwiftUI

/// Subtle context-pressure pill shown in the Captain Panel and Shipping Yard headers once a coordinator reaches
/// elevated (>= 65%, amber) or high (>= 80%, red) context usage. Hidden while healthy.
/// Clicking opens the digest-check popover with a one-click manual **Recycle with Digest** action (D5: never auto-recycles).
struct ContextPressurePill: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var boardID: UUID
    var targetRole: SessionRecycler.TargetRole
    var mateLink: MateLink
    var chat: MateChat? = nil

    @State private var showing = false

    private var health: ContextHealth? {
        agents.contextHealthByThread[mateLink.threadID]
    }

    var body: some View {
        Group {
            if let health, (!health.isHealthy || showing) {
                let tint: Color = health.level == .high ? Theme.red : (health.level == .elevated ? Theme.amber : Theme.green)
                let symbol: String = health.level == .high
                    ? "gauge.with.dots.needle.100percent"
                    : (health.level == .elevated ? "gauge.with.dots.needle.67percent" : "checkmark.circle.fill")
                Button { showing.toggle() } label: {
                    HStack(spacing: 4) {
                        Image(systemName: symbol)
                            .uiFont(size: 9.5, weight: .semibold)
                        Text(health.pillLabel)
                            .uiFont(size: 10.5, weight: .semibold)
                            .monospacedDigit()
                            .lineLimit(1)
                    }
                    .foregroundStyle(tint)
                    .padding(.horizontal, 7).padding(.vertical, 2.5)
                    .background(tint.opacity(0.16), in: Capsule())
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
        let tint: Color = health.level == .high ? Theme.red : (health.level == .elevated ? Theme.amber : Theme.green)
        VStack(alignment: .leading, spacing: 11) {
            // Header row
            HStack(spacing: 8) {
                Image(systemName: health.level == .high ? "gauge.with.dots.needle.100percent" : "gauge.with.dots.needle.67percent")
                    .uiFont(size: 13, weight: .semibold)
                    .foregroundStyle(tint)
                VStack(alignment: .leading, spacing: 1) {
                    Text("Context pressure · \(health.pillLabel)")
                        .uiFont(size: 12.5, weight: .semibold)
                        .foregroundStyle(Theme.text)
                    Text("\(health.compactRatioLabel) · \(health.isApproximate ? "post-compaction estimate" : "exact token usage")")
                        .uiFont(size: 10.5)
                        .foregroundStyle(Theme.textDim)
                        .monospacedDigit()
                }
                Spacer(minLength: 4)
                Text(health.level.label.uppercased())
                    .uiFont(size: 9.5, weight: .bold)
                    .foregroundStyle(tint)
                    .padding(.horizontal, 6).padding(.vertical, 2)
                    .background(tint.opacity(0.16), in: Capsule())
            }

            Divider()

            // Session-bound handoff digest status
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    Image(systemName: digestStatus.isFresh ? "checkmark.seal.fill" : "exclamationmark.triangle.fill")
                        .uiFont(size: 11.5)
                        .foregroundStyle(digestStatus.isFresh ? Theme.green : Theme.amber)
                    Text(digestStatus.isFresh ? "Session-bound handoff digest ready" : "Handoff digest check")
                        .uiFont(size: 11.5, weight: .semibold)
                        .foregroundStyle(Theme.text)
                }

                Text(digestStatus.humanSummary)
                    .uiFont(size: 11)
                    .foregroundStyle(Theme.textDim)
                    .fixedSize(horizontal: false, vertical: true)

                if let prov = digestStatus.provenance {
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 4) {
                            Text("Written:")
                                .foregroundStyle(Theme.textFaint)
                            Text("\(Self.relativeTime(prov.writtenAt, now: agents.now())) (\(prov.writtenAt.formatted(date: .omitted, time: .shortened)))")
                                .foregroundStyle(Theme.text)
                                .monospacedDigit()
                        }
                        HStack(spacing: 4) {
                            Text("Session:")
                                .foregroundStyle(Theme.textFaint)
                            Text(prov.sessionID)
                                .foregroundStyle(prov.sessionID == liveLink.threadID ? Theme.green : Theme.amber)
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
                    .uiFont(size: 10.5)
                    .padding(8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: 6).fill(Theme.cardHover.opacity(0.65)))
                }
            }

            if waitingForDigest {
                HStack(spacing: 6) {
                    ProgressView().controlSize(.mini)
                    Text("Waiting for fresh digest…")
                        .uiFont(size: 11, weight: .medium)
                        .foregroundStyle(Theme.amber)
                    if let sent = promptSentAt {
                        Text("prompted \(Self.relativeTime(sent, now: agents.now()))")
                            .uiFont(size: 10)
                            .foregroundStyle(Theme.textFaint)
                    }
                }
            }

            if let recycledNotice {
                HStack(spacing: 6) {
                    Image(systemName: "checkmark.circle.fill")
                        .uiFont(size: 11)
                        .foregroundStyle(Theme.green)
                    Text(recycledNotice)
                        .uiFont(size: 11)
                        .foregroundStyle(Theme.green)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            if let errorMessage {
                Text(errorMessage)
                    .uiFont(size: 11)
                    .foregroundStyle(Theme.red)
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
                                .uiFont(size: 10.5, weight: .semibold)
                        }
                        Text(isRecycling ? "Recycling…" : (waitingForDigest ? "Waiting for fresh digest…" : "Recycle with Digest"))
                    }
                }
                .buttonStyle(.borderedProminent)
                .tint(digestStatus.isFresh ? Theme.accent : Theme.amber)
                .disabled(isRecycling)
                .accessibilityIdentifier("recycle-with-digest-button")

                Button("Re-check") {
                    refreshDigestStatus()
                }
                .disabled(isRecycling)
            }
            .controlSize(.small)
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
