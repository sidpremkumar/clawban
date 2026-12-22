import Foundation
import Observation

/// Runs a review-bar button's command and keeps the latest outcome per PR and button, so each button shows its own
/// spinner and result and a failing tool explains itself (exit status and the tail of its output).
@MainActor
@Observable
final class ReviewActionRunner {
    static let shared = ReviewActionRunner()

    struct Outcome: Equatable {
        var prID: String
        var actionID: UUID
        var label: String
        var succeeded: Bool
        /// "exited with status 1", "timed out after 5 min"; nil on success.
        var failure: String?
        var output: String
    }

    private(set) var running: Set<String> = []
    private(set) var outcomes: [String: Outcome] = [:]

    static let timeout: TimeInterval = 300
    static let outputLines = 12

    static func runKey(_ prID: String, _ actionID: UUID) -> String { "\(prID)\n\(actionID.uuidString)" }
    func isRunning(_ prID: String, _ actionID: UUID) -> Bool { running.contains(Self.runKey(prID, actionID)) }
    func outcomes(for prID: String) -> [Outcome] { outcomes.values.filter { $0.prID == prID }.sorted { $0.label < $1.label } }
    func dismiss(_ prID: String, _ actionID: UUID) { outcomes[Self.runKey(prID, actionID)] = nil }

    /// The last lines of `text`, trimmed.
    nonisolated static func tail(_ text: String, lines: Int = outputLines) -> String {
        text.split(separator: "\n", omittingEmptySubsequences: true).suffix(lines).joined(separator: "\n")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    nonisolated static func outcome(_ a: ReviewAction, prID: String, result: ProcessOutput) -> Outcome {
        let combined = [result.stdout, result.stderr].filter { !$0.isEmpty }.joined(separator: "\n")
        let failure: String? = result.timedOut ? "timed out after \(Int(timeout / 60)) min"
            : result.status == 0 ? nil : "exited with status \(result.status)"
        return Outcome(prID: prID, actionID: a.id, label: a.title, succeeded: failure == nil, failure: failure, output: tail(combined))
    }

    func run(_ a: ReviewAction, key: PRKey, detail: PRDetail?, then: @escaping @MainActor () async -> Void = {}) {
        let k = Self.runKey(key.id, a.id)
        guard !running.contains(k) else { return }
        running.insert(k)
        outcomes[k] = nil
        let run = a.invocation(for: key, detail: detail)
        Task {
            let out = await ProcessRunner.run("/bin/zsh", arguments: ["-lc", run.command], environment: run.environment,
                                              timeout: Self.timeout)
            running.remove(k)
            outcomes[k] = Self.outcome(a, prID: key.id, result: out)
            await then()
        }
    }
}
