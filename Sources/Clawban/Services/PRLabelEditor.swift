import Foundation
import Observation

/// Pure rules for the PR row's "Labels" menu: reading `gh pr view --json labels` and the gh calls to run.
enum PRLabelEditLogic {
    static func labelsArgs(url: String) -> [String] { ["pr", "view", url, "--json", "labels"] }

    static func listArgs(repo: String) -> [String] {
        ["label", "list", "-R", repo, "--json", "name,color,description", "--limit", "500"]
    }

    static func editArgs(url: String, name: String, adding: Bool) -> [String] {
        ["pr", "edit", url, adding ? "--add-label" : "--remove-label", name]
    }

    /// The label names on a PR, from `gh pr view --json labels`. nil when it isn't that JSON.
    static func parse(prJSON data: Data) -> [String]? {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let labels = root["labels"] as? [[String: Any]] else { return nil }
        return labels.compactMap { $0["name"] as? String }
    }

    /// `names` with `name` added or removed (ignoring case), keeping the rest.
    static func applying(_ name: String, adding: Bool, to names: [String]) -> [String] {
        let rest = names.filter { $0.caseInsensitiveCompare(name) != .orderedSame }
        return adding ? rest + [name] : rest
    }
}

/// Backs the "Labels" submenu in a PR's right-click menu: the repo's labels (with GitHub's colors), the labels the
/// PR has now, and adding or removing one with `gh pr edit`. Loads on demand (`prefetch`), never in demo runs or tests.
@MainActor
@Observable
final class PRLabelEditor {
    private let prs: PullRequestCache
    /// "owner/repo" → its labels.
    private(set) var repoLabels: [String: [GitHubLabel]] = [:]
    /// PR url → the label names it has.
    private(set) var applied: [String: [String]] = [:]
    /// PR url → why the last change failed.
    private(set) var failures: [String: String] = [:]
    @ObservationIgnored private var loading: Set<String> = []
    @ObservationIgnored private var editing: Set<String> = []
    @ObservationIgnored private var appliedAt: [String: Date] = [:]
    @ObservationIgnored private var repoAt: [String: Date] = [:]

    static let appliedTTL: TimeInterval = 20
    static let repoTTL: TimeInterval = 10 * 60

    init(prs: PullRequestCache) { self.prs = prs }

    /// Whether the menu should show at all.
    var isAvailable: Bool { prs.isLive && prs.gh != .missing && prs.gh != .signedOut }

    func labels(for url: String) -> [GitHubLabel]? {
        PRLabelLogic.repository(url).flatMap { repoLabels[$0] }
    }

    func has(_ name: String, url: String) -> Bool {
        GitHubLabelLogic.isSelected(name, in: applied[url] ?? [])
    }

    /// Loads the repo's labels and the PR's current ones, unless they're fresh. Cheap to call on hover.
    func prefetch(url: String) {
        guard prs.isLive, let repo = PRLabelLogic.repository(url), !loading.contains(url) else { return }
        let now = Date.now
        let appliedFresh = appliedAt[url].map { now.timeIntervalSince($0) < Self.appliedTTL } ?? false
        let repoFresh = repoAt[repo].map { now.timeIntervalSince($0) < Self.repoTTL } ?? false
        guard !(appliedFresh && repoFresh) else { return }
        loading.insert(url)
        Task {
            defer { loading.remove(url) }
            guard let gh = await prs.usableGH() else { return }
            if !repoFresh {
                let (status, out) = await PullRequestCache.run(gh, PRLabelEditLogic.listArgs(repo: repo), timeout: 20)
                if case .loaded(let l) = GitHubLabelLogic.result(status: status, output: out) {
                    repoLabels[repo] = l
                    repoAt[repo] = .now
                }
            }
            if !appliedFresh, !editing.contains(url) {
                let (status, out) = await PullRequestCache.run(gh, PRLabelEditLogic.labelsArgs(url: url), timeout: 20)
                if status == 0, let names = PRLabelEditLogic.parse(prJSON: Data(out.utf8)) {
                    applied[url] = names
                    appliedAt[url] = .now
                }
            }
        }
    }

    /// Adds `name` to the PR, or removes it when it has it. Shows the change at once; puts it back if gh refuses.
    func toggle(_ name: String, url: String) {
        guard !editing.contains(url) else { return }
        let before = applied[url] ?? []
        let adding = !GitHubLabelLogic.isSelected(name, in: before)
        editing.insert(url)
        failures[url] = nil
        applied[url] = PRLabelEditLogic.applying(name, adding: adding, to: before)
        Task {
            defer { editing.remove(url) }
            guard let gh = await prs.usableGH() else {
                applied[url] = before
                failures[url] = "gh isn't available."
                return
            }
            let (status, out) = await PullRequestCache.run(gh, PRLabelEditLogic.editArgs(url: url, name: name, adding: adding), timeout: 30)
            if status == 0 {
                appliedAt[url] = .now
            } else {
                applied[url] = before
                let line = out.trimmingCharacters(in: .whitespacesAndNewlines).components(separatedBy: "\n").first ?? ""
                failures[url] = line.isEmpty ? "gh exited with status \(status)." : String(line.prefix(160))
            }
        }
    }
}
