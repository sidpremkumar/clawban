import SwiftUI

enum BoardSection: String, CaseIterable {
    case pinned = "Pinned", work = "Work", personal = "Personal"
}

/// A card's place on its board.
enum Column: String, CaseIterable, Identifiable {
    case backlog = "Backlog", working = "Working", needsYou = "Needs you", review = "Review", done = "Done"
    var id: Self { self }

    /// The Board's columns, left to right: what needs you first, so it's on screen without scrolling.
    static let boardOrder: [Column] = [.needsYou, .review, .working, .backlog, .done]

    var tint: Color {
        switch self {
        case .backlog: Theme.label
        case .working: Theme.working
        case .needsYou: Theme.needsYou
        case .review: Theme.accent
        case .done: Theme.green
        }
    }
}

/// What the Yard shows for a card: waiting on you (a question or a review) or an agent working. Nil when it's
/// in Backlog or Done.
enum ItemState { case waiting, working }

struct PullRequest {
    let number: Int
    let additions: Int
    let deletions: Int
    let files: Int
    var checksPass = true
}

struct AgentQuestion {
    let prompt: String
    let options: [String]
}

struct Board: Identifiable {
    let id: String
    let name: String
    let color: Color
    let section: BoardSection
    var items: [WorkItem]

    var waitingCount: Int { items.filter { $0.state == .waiting }.count }
    var workingCount: Int { items.filter { $0.state == .working }.count }
    func items(in column: Column) -> [WorkItem] { items.filter { $0.column == column } }
}

struct WorkItem: Identifiable {
    let id: String
    let title: String
    var column: Column
    /// One line for the Yard row: the question, or what the agent is doing.
    var summary: String
    let runtime: String
    var priority: String? = nil
    var pr: PullRequest? = nil
    var question: AgentQuestion? = nil
    /// The agent's latest message; seeds the card's chat.
    var latest: String? = nil

    var state: ItemState? {
        switch column {
        case .needsYou, .review: .waiting
        case .working: .working
        case .backlog, .done: nil
        }
    }

    var actionLabel: String { column == .needsYou ? "Answer" : column == .review ? "Review" : "Open" }
}

struct ChatMessage: Identifiable {
    let id = UUID()
    let fromUser: Bool
    let text: String
    /// Live cards the captain attaches to a message: a mission's status, or something waiting on you that you can
    /// act on right in the chat.
    var attachments: [Attachment] = []
}

enum Attachment: Hashable {
    case mission(String)
    case card(String)
    case decision(String)
}

enum MockData {
    static let boards: [Board] = [
        Board(id: "clawban", name: "Clawban", color: Theme.accent, section: .pinned, items: [
            WorkItem(id: "CLW-212", title: "Add review step to the ship flow", column: .needsYou,
                     summary: "Should the review step block merging, or only warn?", runtime: "T3 Code", priority: "High",
                     pr: PullRequest(number: 170, additions: 214, deletions: 38, files: 6),
                     question: AgentQuestion(prompt: "Should the review step block merging, or only warn?",
                                             options: ["Block the merge until it's reviewed",
                                                       "Only warn, and let me merge anyway"]),
                     latest: "I added the review step after the PR opens. Before I wire the merge gate I need to know which behaviour you want."),
            WorkItem(id: "CLW-208", title: "Canvas links open in the wrong board", column: .review,
                     summary: "PR is ready: fixes the board lookup when a canvas is linked twice.", runtime: "Rex",
                     pr: PullRequest(number: 168, additions: 42, deletions: 11, files: 2),
                     latest: "PR is up. The lookup now prefers the board the canvas was opened from. Added a test for the double link."),
            WorkItem(id: "CLW-215", title: "Move cards to Review when a PR opens", column: .review,
                     summary: "PR is ready: cards move to Review as soon as their PR opens.", runtime: "T3 Code",
                     pr: PullRequest(number: 172, additions: 64, deletions: 9, files: 3),
                     latest: "PR is up. Cards now move to Review when the agent opens a PR, and back to In Progress if it's closed."),
            WorkItem(id: "CLW-219", title: "Sparkle feed for the beta track", column: .working,
                     summary: "Writing the appcast generator.", runtime: "Rex",
                     latest: "Writing the appcast generator. Next I'll point the beta feed at it."),
            WorkItem(id: "CLW-221", title: "Show who reviewed on the card", column: .backlog,
                     summary: "Not started.", runtime: "T3 Code"),
            WorkItem(id: "CLW-224", title: "Beta updates switch in Settings", column: .backlog,
                     summary: "Not started.", runtime: "Rex"),
            WorkItem(id: "CLW-201", title: "Add a Review column to boards", column: .done,
                     summary: "Merged.", runtime: "T3 Code", pr: PullRequest(number: 161, additions: 88, deletions: 12, files: 4),
                     latest: "Merged. Boards now have a Review column between In Progress and Done."),
        ]),
        Board(id: "rex", name: "Rex Runtime", color: Theme.working, section: .pinned, items: [
            WorkItem(id: "REX-31", title: "Stream tool output to the card", column: .working,
                     summary: "Wiring the event bus.", runtime: "Rex", latest: "Wiring the event bus."),
            WorkItem(id: "REX-34", title: "Sandbox the shell tool", column: .working,
                     summary: "Running the escape tests.", runtime: "Rex", latest: "Running the escape tests."),
            WorkItem(id: "REX-29", title: "Retry failed tool calls", column: .done,
                     summary: "Merged.", runtime: "Rex"),
        ]),
        Board(id: "vitalize", name: "Vitalize Ops", color: Theme.green, section: .work, items: [
            WorkItem(id: "OPS-77", title: "Rotate the staging credentials", column: .needsYou,
                     summary: "Rotate now, or after tonight's deploy window?", runtime: "T3 Code",
                     question: AgentQuestion(prompt: "Rotate now, or after tonight's deploy window?",
                                             options: ["Rotate now", "After the deploy window"]),
                     latest: "New credentials are staged. Rotating now would restart the staging API."),
        ]),
        Board(id: "studio", name: "Studio Workflows", color: Color(hex: 0x4DB8E6), section: .work, items: [
            WorkItem(id: "STU-12", title: "Nightly digest workflow", column: .working,
                     summary: "Drafting the digest template.", runtime: "T3 Code", latest: "Drafting the digest template."),
        ]),
        Board(id: "personal", name: "Personal", color: Theme.needsYou, section: .personal, items: []),
        Board(id: "home", name: "House Projects", color: Theme.red, section: .personal, items: []),
    ]

    static let cardReplies = [
        "Got it. I'll pick that up now.",
        "On it. I'll post here when the change is pushed.",
        "Makes sense. Updating the PR.",
    ]

    static let opening: [ChatMessage] = [
        ChatMessage(fromUser: true, text: "Where are we?"),
        ChatMessage(fromUser: false, text: "Three missions on this board. Beta update track is running on its own; the other two need you.",
                    attachments: [.mission("review-gate"), .mission("beta-track"), .mission("canvas-everywhere")]),
        ChatMessage(fromUser: false, text: "First, the agent on CLW-212 is stuck until you pick one:",
                    attachments: [.card("CLW-212")]),
        ChatMessage(fromUser: false, text: "And before I write the stages for Canvases on the phone, one decision:",
                    attachments: [.decision("canvas-everywhere")]),
        ChatMessage(fromUser: false, text: "Two PRs are ready for you. Both have green checks; say \"approve both\" and I'll merge them.",
                    attachments: [.card("CLW-215"), .card("CLW-208")]),
    ]

    static let canvasTitle = "How a card gets shipped"
    static let canvasSubtitle = "Built by the captain · explains CLW-212"
    static let followUp = "Explain the review step in more detail"

    static let replies = [
        "On it. I'll update the canvas with that in a minute.",
        "Good question. I'll check the card and get back to you here.",
        "Noted. I've added that to the explainer.",
    ]

    static let canvasHTML = """
    <!doctype html><html><head><meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <style>
    :root { color-scheme: light; }
    body { margin:0; padding:22px 20px 40px; background:#FAF9F5; color:#1F1F1F;
      font:16px/1.5 -apple-system, system-ui, sans-serif; }
    h1, h2 { font-family: Georgia, 'Times New Roman', serif; font-weight:600; margin:0; }
    h1 { font-size:30px; line-height:1.15; }
    h2 { font-size:21px; margin:30px 0 10px; }
    .lede { color:#5E5D59; margin:8px 0 22px; font-size:17px; }
    .flow { display:flex; flex-wrap:wrap; align-items:center; gap:8px 6px; }
    .box { border:1.5px solid #1F1F1F; border-radius:10px; padding:9px 13px; font-weight:600; background:#fff; }
    .box.hot { border-color:#5C85FF; background:#EEF2FF; color:#2F55D4; }
    .arrow { color:#5E5D59; font-size:18px; }
    ol { padding-left:22px; margin:0; } li { margin:0 0 10px; } li b { font-family:Georgia,serif; }
    .cols { display:flex; flex-wrap:wrap; gap:12px; }
    .col { flex:1 1 220px; border-radius:12px; padding:14px 16px; }
    .col h3 { margin:0 0 6px; font:700 12px -apple-system,sans-serif; letter-spacing:.7px; text-transform:uppercase; }
    .before { background:#F0EEE6; } .after { background:#EEF2FF; }
    .col p { margin:0; font-size:15px; }
    .callout { margin-top:28px; border-left:4px solid #5C85FF; background:#fff; padding:14px 16px;
      border-radius:0 12px 12px 0; font-family:Georgia,serif; font-size:18px; }
    </style></head><body>
    <h1>How a card gets shipped</h1>
    <p class="lede">A card goes from idea to merged code with an agent doing the typing and you making the calls.</p>
    <div class="flow">
      <span class="box">Card</span><span class="arrow">→</span>
      <span class="box">Agent works</span><span class="arrow">→</span>
      <span class="box">PR opens</span><span class="arrow">→</span>
      <span class="box hot">Review</span><span class="arrow">→</span>
      <span class="box">Merged</span>
    </div>
    <h2>What happens at each step</h2>
    <ol>
      <li><b>Card.</b> You (or the captain) write a brief: goal, steps, and what done looks like.</li>
      <li><b>Agent works.</b> An agent picks it up in its own worktree and codes. If it's stuck it asks you a question.</li>
      <li><b>PR opens.</b> The agent pushes a branch and opens a pull request. Checks run.</li>
      <li><b>Review.</b> You read the summary, skim the diff, and approve or send it back.</li>
      <li><b>Merged.</b> The card moves to Done and the board updates itself.</li>
    </ol>
    <h2>Before and after</h2>
    <div class="cols">
      <div class="col before"><h3>Before</h3><p>You open an editor, find the file, write the change, push, and wait on CI.</p></div>
      <div class="col after"><h3>With Clawban</h3><p>You write one paragraph. You come back to a PR with the checks already green.</p></div>
    </div>
    <div class="callout">You're only pulled in at Review, or when the agent asks a question.</div>
    </body></html>
    """
}
