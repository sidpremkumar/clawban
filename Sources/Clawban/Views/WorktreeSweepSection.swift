import AppKit
import Foundation
import SwiftUI

/// Pure, testable selection and formatting rules for the manual Board Settings → Worktrees sweep UI.
enum WorktreeSweepLogic {
    /// Default pre-selected canonical paths (Tanner A4): ONLY Clawban-tracked worktrees whose PR is strictly MERGED
    /// and verified by all 7 safety rules. Untracked worktrees and closed-unmerged PRs are never pre-selected.
    static func defaultSelection(for candidates: [WorktreeManager.WorktreeCandidate]) -> Set<String> {
        Set(candidates.filter(\.isDefaultSelected).map(\.canonicalPath))
    }

    /// Whether a candidate row may be toggled for sweeping.
    /// Non-removable worktrees (failing any of the 7 rules) are never selectable.
    /// Untracked worktrees stay read-only/unchecked by default unless `allowUntracked` is explicitly enabled.
    static func canSelect(_ candidate: WorktreeManager.WorktreeCandidate, allowUntracked: Bool = false) -> Bool {
        guard candidate.isRemovable else { return false }
        return candidate.isTrackedByClawban || allowUntracked
    }

    static func formatBytes(_ bytes: UInt64?) -> String {
        guard let bytes else { return "—" }
        return ByteCountFormatter.string(fromByteCount: Int64(bytes), countStyle: .file)
    }

    static func reclaimableBytes(
        candidates: [WorktreeManager.WorktreeCandidate],
        selected: Set<String>
    ) -> UInt64 {
        candidates
            .filter { selected.contains($0.canonicalPath) }
            .reduce(0) { $0 + ($1.diskBytes ?? 0) }
    }

    /// Deterministic demo worktree candidates for `-demo -demo-rex` UI inspection and proof captures.
    static func demoCandidates(repoRoot: String) -> [WorktreeManager.WorktreeCandidate] {
        let now = Date()
        let mergedAt = now.addingTimeInterval(-3600)
        let repoName = URL(fileURLWithPath: repoRoot).lastPathComponent
        let parent = URL(fileURLWithPath: repoRoot).deletingLastPathComponent().path
        let cloveBase = "\(parent)/\(repoName).clove"
        let gitBase = "\(parent)/\(repoName).worktrees"

        let cleanPath = "\(cloveBase)/feat-s8-context-recycle"
        let cleanReport = WorktreeManager.SafetyReport(
            repoRoot: repoRoot,
            worktreePath: cleanPath,
            canonicalRepoRoot: repoRoot,
            canonicalWorktreePath: cleanPath,
            branch: "feat/s8-context-recycle",
            headSHA: "41e8ac73f785124488446fd4fcd89b1a480b581f",
            policy: .strict,
            pr: WorktreeManager.PRVerification(
                url: "https://github.com/sidpremkumar/clawban/pull/195",
                state: "MERGED",
                headSHA: "41e8ac73f785124488446fd4fcd89b1a480b581f",
                mergedAt: mergedAt
            ),
            violations: []
        )

        let closedPath = "\(gitBase)/chore-abandoned-experiment"
        let closedReport = WorktreeManager.SafetyReport(
            repoRoot: repoRoot,
            worktreePath: closedPath,
            canonicalRepoRoot: repoRoot,
            canonicalWorktreePath: closedPath,
            branch: "chore/abandoned-experiment",
            headSHA: "9a1c3f0d1234567890abcdef1234567890abcdef",
            policy: .strict,
            pr: WorktreeManager.PRVerification(
                url: "https://github.com/sidpremkumar/clawban/pull/179",
                state: "CLOSED",
                headSHA: "9a1c3f0d1234567890abcdef1234567890abcdef",
                mergedAt: nil
            ),
            violations: [.closedNotMerged(url: "https://github.com/sidpremkumar/clawban/pull/179")]
        )

        let untrackedPath = "\(cloveBase)/t3-external-refactor"
        let untrackedReport = WorktreeManager.SafetyReport(
            repoRoot: repoRoot,
            worktreePath: untrackedPath,
            canonicalRepoRoot: repoRoot,
            canonicalWorktreePath: untrackedPath,
            branch: "t3/external-refactor",
            headSHA: "7b2e4d1c1234567890abcdef1234567890abcdef",
            policy: .strict,
            pr: WorktreeManager.PRVerification(
                url: "https://github.com/sidpremkumar/clawban/pull/182",
                state: "MERGED",
                headSHA: "7b2e4d1c1234567890abcdef1234567890abcdef",
                mergedAt: mergedAt
            ),
            violations: []
        )

        let dirtyPath = "\(gitBase)/feat-wip-worktree-guard"
        let dirtyReport = WorktreeManager.SafetyReport(
            repoRoot: repoRoot,
            worktreePath: dirtyPath,
            canonicalRepoRoot: repoRoot,
            canonicalWorktreePath: dirtyPath,
            branch: "feat/wip-worktree-guard",
            headSHA: "c5f8a21e1234567890abcdef1234567890abcdef",
            policy: .strict,
            pr: WorktreeManager.PRVerification(
                url: "https://github.com/sidpremkumar/clawban/pull/196",
                state: "OPEN",
                headSHA: "c5f8a21e1234567890abcdef1234567890abcdef",
                mergedAt: nil
            ),
            violations: [.dirtyWorktree(changeCount: 2), .prNotMerged(state: "OPEN", url: "https://github.com/sidpremkumar/clawban/pull/196")]
        )

        let lockedPath = "\(gitBase)/ops-hotfix-lock"
        let lockedReport = WorktreeManager.SafetyReport(
            repoRoot: repoRoot,
            worktreePath: lockedPath,
            canonicalRepoRoot: repoRoot,
            canonicalWorktreePath: lockedPath,
            branch: "ops/hotfix-lock",
            headSHA: "e1d2c3b41234567890abcdef1234567890abcdef",
            policy: .strict,
            pr: WorktreeManager.PRVerification(
                url: "https://github.com/sidpremkumar/clawban/pull/190",
                state: "MERGED",
                headSHA: "e1d2c3b41234567890abcdef1234567890abcdef",
                mergedAt: mergedAt
            ),
            violations: [.worktreeLocked(reason: "active release")]
        )

        return [
            WorktreeManager.WorktreeCandidate(
                path: cleanPath,
                canonicalPath: cleanPath,
                branch: "feat/s8-context-recycle",
                kind: .clove,
                isTrackedByClawban: true,
                cardTitle: "S8: Context pressure & atomic recycle",
                diskBytes: 88_300_000,
                safety: cleanReport
            ),
            WorktreeManager.WorktreeCandidate(
                path: untrackedPath,
                canonicalPath: untrackedPath,
                branch: "t3/external-refactor",
                kind: .clove,
                isTrackedByClawban: false,
                cardTitle: nil,
                diskBytes: 117_900_000,
                safety: untrackedReport
            ),
            WorktreeManager.WorktreeCandidate(
                path: closedPath,
                canonicalPath: closedPath,
                branch: "chore/abandoned-experiment",
                kind: .git,
                isTrackedByClawban: true,
                cardTitle: "Experiment: alternate scheduler",
                diskBytes: 33_100_000,
                safety: closedReport
            ),
            WorktreeManager.WorktreeCandidate(
                path: dirtyPath,
                canonicalPath: dirtyPath,
                branch: "feat/wip-worktree-guard",
                kind: .git,
                isTrackedByClawban: true,
                cardTitle: "S9: Safe worktree guard",
                diskBytes: 49_000_000,
                safety: dirtyReport
            ),
            WorktreeManager.WorktreeCandidate(
                path: lockedPath,
                canonicalPath: lockedPath,
                branch: "ops/hotfix-lock",
                kind: .git,
                isTrackedByClawban: true,
                cardTitle: "Release hotfix verification",
                diskBytes: 29_500_000,
                safety: lockedReport
            ),
        ]
    }
}

/// Board Settings → Worktrees section: discovers git worktrees & Clove APFS clones, evaluates the 7-rule safety guard,
/// pre-selects ONLY Clawban-tracked + merged 7-rule-clean worktrees (Tanner A4), and runs manual sweeps on demand (D5).
struct WorktreeSweepSection: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents

    let repoRoot: String
    let approveCloveSteps: Bool

    @State private var candidates: [WorktreeManager.WorktreeCandidate] = []
    @State private var selectedPaths: Set<String> = []
    @State private var allowUntracked = false
    @State private var scanning = false
    @State private var sweeping = false
    @State private var hasScanned = false
    @State private var statusBanner: String?
    @State private var warningBanner: String?
    @State private var usingDemoFixture = false

    private var selectedCount: Int {
        candidates.filter { selectedPaths.contains($0.canonicalPath) }.count
    }

    private var reclaimableBytes: UInt64 {
        WorktreeSweepLogic.reclaimableBytes(candidates: candidates, selected: selectedPaths)
    }

    var body: some View {
        Section {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(headerSummary)
                        .uiFont(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                if scanning || sweeping {
                    ProgressView().controlSize(.small)
                }
                Button("Scan") {
                    Task { await scanWorktrees() }
                }
                .controlSize(.small)
                .disabled(scanning || sweeping)
                .accessibilityLabel("Scan worktrees")
            }

            if !hasScanned && scanning {
                Text("Scanning git worktrees and Clove clones against the 7-rule safety guard…")
                    .uiFont(.caption)
                    .foregroundStyle(.secondary)
            } else if candidates.isEmpty {
                Text("No secondary git worktrees or Clove clones found for this repository.")
                    .uiFont(.caption)
                    .foregroundStyle(.secondary)
            } else {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(candidates) { candidate in
                        candidateRow(candidate)
                        if candidate.id != candidates.last?.id {
                            Divider()
                        }
                    }
                }
                .padding(.vertical, 2)
            }

            if candidates.contains(where: { !$0.isTrackedByClawban && $0.isRemovable }) {
                Toggle("Allow selecting untracked clean worktrees", isOn: $allowUntracked)
                    .uiFont(.caption)
                    .onChange(of: allowUntracked) { _, allowed in
                        if !allowed {
                            let untracked = Set(candidates.filter { !$0.isTrackedByClawban }.map(\.canonicalPath))
                            selectedPaths.subtract(untracked)
                        }
                    }
                    .accessibilityLabel("Allow selecting untracked clean worktrees")
            }

            HStack(spacing: 10) {
                Button(role: .destructive) {
                    Task { await sweepSelected() }
                } label: {
                    Label(
                        selectedCount > 0
                            ? "Sweep clean worktrees (\(selectedCount))"
                            : "Sweep clean worktrees",
                        systemImage: "trash"
                    )
                }
                .disabled(selectedCount == 0 || scanning || sweeping)
                .accessibilityLabel("Sweep clean worktrees")

                if selectedCount > 0 {
                    Text("\(WorktreeSweepLogic.formatBytes(reclaimableBytes)) reclaimable")
                        .uiFont(.caption)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }

            if let statusBanner {
                Label(statusBanner, systemImage: "checkmark.circle.fill")
                    .uiFont(.caption)
                    .foregroundStyle(.green)
            }
            if let warningBanner {
                Label(warningBanner, systemImage: "exclamationmark.triangle.fill")
                    .uiFont(.caption)
                    .foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }

            Text("Manual sweep only. Pre-selects only Clawban-tracked worktrees whose PR is strictly merged (HEAD matches merged SHA) and passes all 7 safety rules. Untracked trees and closed-unmerged PRs stay unchecked; safety is revalidated immediately before deletion.")
                .uiFont(.caption)
                .foregroundStyle(.secondary)
                .background {
                    if ClawbanApp.isDemo && ProcessInfo.processInfo.arguments.contains("-demo-open-board-settings") {
                        DemoScrollIntoViewAnchor()
                    }
                }
        } header: {
            Text("Worktrees")
        }
        .task(id: repoRoot) {
            await scanWorktrees()
        }
        .onReceive(NotificationCenter.default.publisher(for: .demoSweepWorktrees)) { _ in
            Task { await sweepSelected() }
        }
    }

    private var headerSummary: String {
        guard hasScanned else { return "7-rule safe worktree guard (Clove + git)" }
        if candidates.isEmpty { return "0 worktrees detected" }
        let removable = candidates.filter(\.isRemovable).count
        let trackedClean = candidates.filter(\.isDefaultSelected).count
        return "\(candidates.count) worktree\(candidates.count == 1 ? "" : "s") · \(trackedClean) tracked & clean · \(removable) removable"
    }

    @ViewBuilder
    private func candidateRow(_ candidate: WorktreeManager.WorktreeCandidate) -> some View {
        let selectable = WorktreeSweepLogic.canSelect(candidate, allowUntracked: allowUntracked)
        let isSelected = selectedPaths.contains(candidate.canonicalPath)
        let branchLabel = candidate.branch ?? URL(fileURLWithPath: candidate.canonicalPath).lastPathComponent

        HStack(alignment: .top, spacing: 8) {
            Toggle(isOn: Binding(
                get: { isSelected },
                set: { checked in
                    guard selectable else { return }
                    if checked {
                        selectedPaths.insert(candidate.canonicalPath)
                    } else {
                        selectedPaths.remove(candidate.canonicalPath)
                    }
                }
            )) {
                EmptyView()
            }
            .toggleStyle(.checkbox)
            .labelsHidden()
            .disabled(!selectable || sweeping)
            .padding(.top, 2)
            .accessibilityLabel("Select worktree \(branchLabel)")
            .accessibilityValue(isSelected ? "Selected" : "Unchecked")

            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 5) {
                    Text(branchLabel)
                        .uiFont(size: 12, weight: .semibold) { $0.monospaced() }
                        .lineLimit(1)
                        .truncationMode(.middle)
                    kindBadge(candidate.kind)
                    trackedBadge(candidate.isTrackedByClawban)
                    Spacer(minLength: 4)
                    Text(WorktreeSweepLogic.formatBytes(candidate.diskBytes))
                        .uiFont(.caption)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                }

                if candidate.isRemovable {
                    let detail: String = {
                        if !candidate.isTrackedByClawban && !allowUntracked {
                            return "Removable · untracked (unchecked by default)"
                        }
                        if let sha = candidate.safety.headSHA {
                            return "Removable · PR merged, HEAD \(sha.prefix(7)) verified"
                        }
                        return "Removable · all 7 rules passed"
                    }()
                    Label(detail, systemImage: "checkmark.circle.fill")
                        .uiFont(.caption)
                        .foregroundStyle(candidate.isTrackedByClawban ? Color.green : Color.secondary)
                } else {
                    let reason = candidate.safety.primaryReason ?? "Failed safety check"
                    Label("Kept: \(reason)", systemImage: "shield.lefthalf.filled")
                        .uiFont(.caption)
                        .foregroundStyle(.orange)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    private func kindBadge(_ kind: WorktreeKind) -> some View {
        let label = kind == .clove ? "clove" : "git"
        let tint: Color = kind == .clove ? .accentColor : .secondary
        return Text(label)
            .font(.system(size: 10, weight: .medium, design: .monospaced))
            .padding(.horizontal, 5)
            .padding(.vertical, 1)
            .foregroundStyle(tint)
            .background(tint.opacity(0.14), in: Capsule())
    }

    private func trackedBadge(_ tracked: Bool) -> some View {
        let tint: Color = tracked ? .blue : .secondary
        return Text(tracked ? "Tracked" : "Untracked")
            .font(.system(size: 10, weight: .medium))
            .padding(.horizontal, 5)
            .padding(.vertical, 1)
            .foregroundStyle(tint)
            .background(tint.opacity(0.14), in: Capsule())
    }

    // MARK: - Actions

    private func scanWorktrees() async {
        scanning = true
        statusBanner = nil
        warningBanner = nil
        defer {
            scanning = false
            hasScanned = true
        }

        let expandedRepo = (repoRoot as NSString).expandingTildeInPath
        if ClawbanApp.isDemo && !FileManager.default.fileExists(atPath: expandedRepo) {
            usingDemoFixture = true
            let demo = WorktreeSweepLogic.demoCandidates(repoRoot: repoRoot)
            candidates = demo
            selectedPaths = WorktreeSweepLogic.defaultSelection(for: demo)
            return
        }

        usingDemoFixture = false
        var tracked = Set<String>()
        var titles: [String: String] = [:]
        var prDetailsByURL: [String: PRDetails] = [:]
        for card in store.data.cards {
            if let wt = card.agent?.worktreePath, !wt.isEmpty {
                tracked.insert(wt)
                titles[wt] = card.title
            }
            for pr in card.agent?.pullRequests ?? [] {
                if let d = agents.prs.details(pr.url) {
                    prDetailsByURL[d.url] = d
                }
            }
        }
        let knownPRs = Array(prDetailsByURL.values)
        let trackedSnapshot = tracked
        let titlesSnapshot = titles

        let discovered = await Task.detached(priority: .userInitiated) {
            await WorktreeManager.discoverCandidates(
                repoRoot: expandedRepo,
                trackedPaths: trackedSnapshot,
                cardTitleByPath: titlesSnapshot,
                knownPRs: knownPRs
            )
        }.value

        candidates = discovered
        selectedPaths = WorktreeSweepLogic.defaultSelection(for: discovered)
    }

    private func sweepSelected() async {
        let chosen = selectedPaths
        guard !chosen.isEmpty else { return }
        sweeping = true
        statusBanner = nil
        warningBanner = nil
        defer { sweeping = false }

        if usingDemoFixture {
            let toRemove = candidates.filter { chosen.contains($0.canonicalPath) && $0.isRemovable }
            let reclaimed = toRemove.reduce(UInt64(0)) { $0 + ($1.diskBytes ?? 0) }
            let removedSet = Set(toRemove.map(\.canonicalPath))
            candidates.removeAll { removedSet.contains($0.canonicalPath) }
            selectedPaths.subtract(removedSet)
            let count = toRemove.count
            statusBanner = "Removed \(count) clean worktree\(count == 1 ? "" : "s") (\(WorktreeSweepLogic.formatBytes(reclaimed)) reclaimed)."
            return
        }

        let expandedRepo = (repoRoot as NSString).expandingTildeInPath
        var prDetailsByURL: [String: PRDetails] = [:]
        for card in store.data.cards {
            for pr in card.agent?.pullRequests ?? [] {
                if let d = agents.prs.details(pr.url) {
                    prDetailsByURL[d.url] = d
                }
            }
        }
        let knownPRs = Array(prDetailsByURL.values)
        let snapshotCandidates = candidates
        let approve = approveCloveSteps

        let result = await Task.detached(priority: .userInitiated) {
            await WorktreeManager.sweep(
                repoRoot: expandedRepo,
                candidates: snapshotCandidates,
                selectedCanonicalPaths: chosen,
                approveCloveSteps: approve,
                knownPRs: knownPRs
            )
        }.value

        if !result.removedPaths.isEmpty {
            let count = result.removedPaths.count
            let sizeText = result.reclaimedBytes > 0 ? " (\(WorktreeSweepLogic.formatBytes(result.reclaimedBytes)) reclaimed)" : ""
            statusBanner = "Removed \(count) clean worktree\(count == 1 ? "" : "s")\(sizeText)."
        }
        let issues = result.skipped + result.failed
        if !issues.isEmpty {
            let summary = issues.prefix(3).map { issue in
                let label = issue.branch ?? URL(fileURLWithPath: issue.path).lastPathComponent
                return "\(label): \(issue.reason)"
            }.joined(separator: " · ")
            warningBanner = "Kept \(issues.count) worktree\(issues.count == 1 ? "" : "s") after revalidation: \(summary)"
        }

        // Refresh list after sweep so UI reflects disk state cleanly.
        let removedSet = Set(result.removedPaths)
        candidates.removeAll { removedSet.contains($0.canonicalPath) }
        selectedPaths.subtract(removedSet)
    }
}

/// Demo-only AppKit helper that scrolls the enclosing `NSScrollView` (e.g. Board Settings grouped Form)
/// so the Worktrees section is centered when `-demo-open-board-settings` captures a proof screenshot.
private struct DemoScrollIntoViewAnchor: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView { NSView() }
    func updateNSView(_ nsView: NSView, context: Context) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
            guard let scrollView = nsView.enclosingScrollView,
                  let docView = scrollView.documentView else { return }
            let pt = nsView.convert(NSPoint(x: 0, y: nsView.bounds.midY), to: docView)
            let visibleHeight = scrollView.contentView.bounds.height
            let targetY = max(0, pt.y - visibleHeight + 60)
            docView.scroll(NSPoint(x: 0, y: targetY))
        }
    }
}
