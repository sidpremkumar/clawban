import SwiftUI

/// A mission's phase, as on the Mac (docs/missions.md): the captain plans it with you, you approve the plan, agents
/// build it one card per stage, then the closing checks run.
enum Phase: String, CaseIterable {
    case plan = "Plan", approve = "Approve", build = "Build", checks = "Checks", done = "Done"

    static let steps: [Phase] = [.plan, .approve, .build, .checks]

    var tint: Color {
        switch self {
        case .plan, .approve: Theme.needsYou
        case .build: Theme.working
        case .checks: Theme.accent
        case .done: Theme.green
        }
    }
}

/// A decision recorded for a mission: D1, D2… Yours ("owner decision") or the agent's default until you decide.
struct Decision: Identifiable {
    let id: String
    let text: String
    let byOwner: Bool
}

/// A goal plus a set of the board's cards (its stages). Done when its cards are done and the checks pass.
struct Mission: Identifiable {
    let id: String
    let boardID: String
    let title: String
    let goal: String
    var phase: Phase
    /// The cards that make up the work, in stage order.
    var cardIDs: [String]
    var decisions: [Decision]
    /// A decision the captain needs from you before it can go on (planning questions mostly).
    var question: AgentQuestion?
    var autonomy = "Pauses after each stage"
    /// The captain's latest one-line status, shown on the mission's card.
    var status: String
}

extension MockData {
    static let missions: [Mission] = [
        Mission(id: "review-gate", boardID: "clawban", title: "Review before merge",
                goal: "Every PR gets a human review step before it can merge.",
                phase: .build, cardIDs: ["CLW-201", "CLW-212", "CLW-215", "CLW-221"],
                decisions: [
                    Decision(id: "D1", text: "Review happens after checks pass, not before.", byOwner: true),
                    Decision(id: "D2", text: "A review nobody picks up nags after 2 days.", byOwner: false),
                ],
                status: "Stage 2 of 4. The agent on CLW-212 needs one answer from you; CLW-215 is ready to review."),
        Mission(id: "beta-track", boardID: "clawban", title: "Beta update track",
                goal: "Beta testers get every build; everyone else only gets releases.",
                phase: .build, cardIDs: ["CLW-219", "CLW-224"],
                decisions: [Decision(id: "D1", text: "Beta is opt-in from Settings, off by default.", byOwner: true)],
                autonomy: "Runs to the end",
                status: "Stage 1 of 2. Writing the appcast generator; nothing needs you."),
        Mission(id: "canvas-everywhere", boardID: "clawban", title: "Canvases on the phone",
                goal: "Read and share any board or mission canvas from the iPhone app.",
                phase: .plan, cardIDs: [],
                decisions: [],
                question: AgentQuestion(prompt: "When you open a canvas on the phone, should it take the whole screen or open as a sheet you can swipe away?",
                                        options: ["Whole screen", "A sheet I can swipe away"]),
                status: "Planning. One decision from you, then I'll write the stages."),
        Mission(id: "live-output", boardID: "rex", title: "Live tool output",
                goal: "Stream every tool call's output to its card as it happens.",
                phase: .build, cardIDs: ["REX-29", "REX-31", "REX-34"],
                decisions: [Decision(id: "D1", text: "Keep the last 500 lines per card.", byOwner: false)],
                autonomy: "Runs to the end",
                status: "Stage 2 of 3. Two agents working; nothing needs you."),
    ]
}
