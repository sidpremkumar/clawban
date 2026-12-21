import CryptoKit
import Foundation

/// Deterministic, versioned canonical SHA-256 digest for frozen Mission plans.
///
/// Hashes an explicit projection (`digestVersion = 1`) of:
/// - user decisions (`number`, `question`, `answer`)
/// - stages (`tag`, `title`, `brief`, canonical `deps` stage tags, `writeScopes`, `size`)
/// - acceptance criteria (`id`, `text`, `stageTag`, `proofSignal`, `supersededBy`)
/// - approved amendments replayed in ascending `seq` order (only for `effectiveDigest`)
///
/// Explicitly EXCLUDES runtime execution fields (`cardID`, `proof`, `provedAt`, `proofSource`,
/// `proofHeadSHA`, `proofPRURL`, `checkpointAt`, `continuedAt`, `mergedNoteAt`, `evidence`,
/// `verifiedAt`, AC `failing`/`passing` runtime status, `notes`, `escapes`, timestamps, and UUIDs)
/// so plan digests remain stable throughout Build and across runs.
enum MissionPlanDigest {
    static let currentDigestVersion = 1

    struct Projection: Codable, Equatable, Sendable {
        struct Decision: Codable, Equatable, Sendable {
            var number: Int
            var question: String
            var answer: String
        }

        struct Stage: Codable, Equatable, Sendable {
            var tag: String
            var title: String
            var brief: String
            var deps: [String]?
            var writeScopes: [String]?
            var size: String?
        }

        struct Acceptance: Codable, Equatable, Sendable {
            var id: String
            var text: String
            var stageTag: String
            var proofSignal: String
            var supersededBy: String?
        }

        struct AppliedAmendment: Codable, Equatable, Sendable {
            var seq: Int
            var reason: String
            var affectedStages: [String]
            var summary: String
            var supersedesAC: [MissionACSupersession]?
            var updatedBriefs: [MissionStageBriefUpdate]?
        }

        var digestVersion: Int
        var decisions: [Decision]
        var stages: [Stage]
        var acceptance: [Acceptance]
        var appliedAmendments: [AppliedAmendment]
    }

    /// Computes the baseline plan digest (`appliedAmendments = []`).
    /// Stamped once as `mission.originalPlanDigest` when the user approves the plan.
    static func compute(for mission: Mission) -> String {
        hash(projection(for: mission, replayApprovedAmendments: false))
    }

    /// Computes the effective plan digest by replaying all human-approved amendments
    /// (`status == .approved && approvedAt != nil`) in ascending `seq` order.
    /// Equals `compute(for:)` when no amendments have been approved.
    static func effectiveDigest(for mission: Mission) -> String {
        hash(projection(for: mission, replayApprovedAmendments: true))
    }

    /// Short 8-hex-character display form (e.g. `sha256:a1b2c3d4...` -> `a1b2c3d4`).
    static func short(_ digest: String) -> String {
        let stripped = digest.hasPrefix("sha256:") ? String(digest.dropFirst(7)) : digest
        return String(stripped.prefix(8))
    }

    /// Canonical line-ending and whitespace normalization for hashed text fields.
    static func normalize(_ s: String) -> String {
        s.replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Builds the explicit versioned projection hashed by `compute` / `effectiveDigest`.
    static func projection(for mission: Mission, replayApprovedAmendments: Bool) -> Projection {
        let decisions = mission.decisions
            .sorted { $0.number < $1.number }
            .map {
                Projection.Decision(
                    number: $0.number,
                    question: normalize($0.question),
                    answer: normalize($0.answer)
                )
            }

        var stages = mission.stages.enumerated().map { idx, st -> Projection.Stage in
            let deps: [String]? = st.depStageIDs == nil ? nil : Missions.dependencyTags(of: idx, in: mission)
            let scopes = st.writeScopes?.map { normalize($0) }
            let size = st.size.map { normalize($0).uppercased() }
            return Projection.Stage(
                tag: Mission.stageTag(idx),
                title: normalize(st.title),
                brief: normalize(st.brief),
                deps: deps,
                writeScopes: scopes,
                size: size
            )
        }

        var acceptance = (mission.acceptance ?? []).map { item in
            Projection.Acceptance(
                id: normalize(item.id),
                text: normalize(item.text),
                stageTag: normalize(item.stageTag).uppercased(),
                proofSignal: normalize(item.proofSignal),
                supersededBy: item.supersededBy.map { normalize($0) }
            )
        }

        var applied: [Projection.AppliedAmendment] = []
        if replayApprovedAmendments {
            let approved = (mission.amendments ?? [])
                .filter { $0.status == .approved && $0.approvedAt != nil }
                .sorted { $0.seq < $1.seq }

            // Strip any replacement ACs already persisted on `mission.acceptance` so replaying in ascending
            // `seq` order produces the exact same canonical order regardless of approval order.
            let approvedReplacementIDs = Set(
                approved.flatMap { ($0.supersedesAC ?? []).map { normalize($0.replacementID).uppercased() } }
            )
            if !approvedReplacementIDs.isEmpty {
                acceptance.removeAll { approvedReplacementIDs.contains($0.id.uppercased()) }
            }

            for amendment in approved {
                let normSupersedes = amendment.supersedesAC?.map {
                    MissionACSupersession(
                        id: normalize($0.id),
                        replacementID: normalize($0.replacementID),
                        replacementText: normalize($0.replacementText),
                        stageTag: normalize($0.stageTag).uppercased(),
                        proofSignal: normalize($0.proofSignal)
                    )
                }
                if let supersedes = normSupersedes {
                    for s in supersedes {
                        if let idx = acceptance.firstIndex(where: { $0.id.caseInsensitiveCompare(s.id) == .orderedSame }) {
                            acceptance[idx].supersededBy = s.replacementID
                        }
                        if !acceptance.contains(where: { $0.id.caseInsensitiveCompare(s.replacementID) == .orderedSame }) {
                            acceptance.append(Projection.Acceptance(
                                id: s.replacementID,
                                text: s.replacementText,
                                stageTag: s.stageTag,
                                proofSignal: s.proofSignal,
                                supersededBy: nil
                            ))
                        }
                    }
                }
                let normBriefs = amendment.updatedBriefs?.map {
                    MissionStageBriefUpdate(
                        stageTag: normalize($0.stageTag).uppercased(),
                        brief: normalize($0.brief)
                    )
                }
                if let briefs = normBriefs {
                    for u in briefs {
                        if let idx = stages.firstIndex(where: { $0.tag.caseInsensitiveCompare(u.stageTag) == .orderedSame }) {
                            stages[idx].brief = u.brief
                        }
                    }
                }
                applied.append(Projection.AppliedAmendment(
                    seq: amendment.seq,
                    reason: normalize(amendment.reason),
                    affectedStages: amendment.affectedStages.map { normalize($0).uppercased() },
                    summary: normalize(amendment.summary),
                    supersedesAC: normSupersedes,
                    updatedBriefs: normBriefs
                ))
            }
        }

        return Projection(
            digestVersion: currentDigestVersion,
            decisions: decisions,
            stages: stages,
            acceptance: acceptance,
            appliedAmendments: applied
        )
    }

    static func canonicalJSON(for projection: Projection) -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return (try? encoder.encode(projection)) ?? Data()
    }

    static func hash(_ projection: Projection) -> String {
        let data = canonicalJSON(for: projection)
        let digest = SHA256.hash(data: data)
        return "sha256:" + digest.map { String(format: "%02x", $0) }.joined()
    }
}
