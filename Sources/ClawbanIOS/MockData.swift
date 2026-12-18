import SwiftUI

enum BoardSection: String, CaseIterable {
    case pinned = "Pinned", work = "Work", personal = "Personal"
}

enum ItemState { case waiting, working }

struct Board: Identifiable {
    let id: String
    let name: String
    let color: Color
    let section: BoardSection
    var items: [WorkItem]

    var waitingCount: Int { items.filter { $0.state == .waiting }.count }
    var workingCount: Int { items.filter { $0.state == .working }.count }
}

struct WorkItem: Identifiable {
    let id: String
    let title: String
    let state: ItemState
    let actionLabel: String
    let summary: String
    let runtime: String
}

struct ChatMessage: Identifiable {
    let id = UUID()
    let fromUser: Bool
    let text: String
}

enum MockData {
    static let boards: [Board] = [
        Board(id: "clawban", name: "Clawban", color: Theme.accent, section: .pinned, items: [
            WorkItem(id: "CLW-212", title: "Add review step to the ship flow", state: .waiting, actionLabel: "Answer",
                     summary: "Should the review step block merging, or only warn?", runtime: "T3 Code"),
            WorkItem(id: "CLW-208", title: "Canvas links open in the wrong board", state: .waiting, actionLabel: "Review",
                     summary: "PR is ready: fixes the board lookup when a canvas is linked twice.", runtime: "Rex"),
            WorkItem(id: "CLW-215", title: "Mate keeps stale context after a switch", state: .waiting, actionLabel: "Review",
                     summary: "PR is ready: clears the thread cache on board change.", runtime: "T3 Code"),
            WorkItem(id: "CLW-219", title: "Sparkle feed for the beta track", state: .working, actionLabel: "",
                     summary: "Writing the appcast generator.", runtime: "Rex"),
        ]),
        Board(id: "rex", name: "Rex Runtime", color: Theme.working, section: .pinned, items: [
            WorkItem(id: "REX-31", title: "Stream tool output to the card", state: .working, actionLabel: "",
                     summary: "Wiring the event bus.", runtime: "Rex"),
            WorkItem(id: "REX-34", title: "Sandbox the shell tool", state: .working, actionLabel: "",
                     summary: "Running the escape tests.", runtime: "Rex"),
        ]),
        Board(id: "vitalize", name: "Vitalize Ops", color: Theme.green, section: .work, items: [
            WorkItem(id: "OPS-77", title: "Rotate the staging credentials", state: .waiting, actionLabel: "Answer",
                     summary: "Rotate now, or after tonight's deploy window?", runtime: "T3 Code"),
        ]),
        Board(id: "studio", name: "Studio Workflows", color: Color(hex: 0x4DB8E6), section: .work, items: [
            WorkItem(id: "STU-12", title: "Nightly digest workflow", state: .working, actionLabel: "",
                     summary: "Drafting the digest template.", runtime: "T3 Code"),
        ]),
        Board(id: "personal", name: "Personal", color: Theme.needsYou, section: .personal, items: []),
        Board(id: "home", name: "House Projects", color: Theme.red, section: .personal, items: []),
    ]

    static let opening: [ChatMessage] = [
        ChatMessage(fromUser: true, text: "Can you explain how a card actually gets shipped?"),
        ChatMessage(fromUser: false, text: "Sure. I put a one-page explainer on the canvas above. Short version: you only get pulled in at Review, or when an agent asks a question."),
        ChatMessage(fromUser: true, text: "What's waiting on me right now?"),
        ChatMessage(fromUser: false, text: "Three things: CLW-212 has a question, and CLW-208 and CLW-215 are ready to review."),
    ]

    static let canvasTitle = "How a card gets shipped"
    static let canvasSubtitle = "Built by the mate · explains CLW-212"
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
      <li><b>Card.</b> You (or the mate) write a brief: goal, steps, and what done looks like.</li>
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
