import SwiftUI

extension Color {
    init?(hex: String?) {
        guard let normalized = HexColor.normalize(hex),
              let v = UInt32(normalized.dropFirst(), radix: 16) else { return nil }
        self.init(.sRGB, red: Double((v >> 16) & 0xFF) / 255, green: Double((v >> 8) & 0xFF) / 255, blue: Double(v & 0xFF) / 255)
    }

    /// Canonical `#RRGGBB` string in sRGB, for persisting user-picked colors.
    var hexString: String? {
        guard let srgb = NSColor(self).usingColorSpace(.sRGB) else { return nil }
        let r = Int((min(max(srgb.redComponent, 0), 1) * 255).rounded())
        let g = Int((min(max(srgb.greenComponent, 0), 1) * 255).rounded())
        let b = Int((min(max(srgb.blueComponent, 0), 1) * 255).rounded())
        return String(format: "#%02X%02X%02X", r, g, b)
    }
}

extension Priority {
    var tint: Color {
        switch self {
        case .urgent: .red
        case .high: .orange
        case .medium: .yellow
        case .low: .blue
        case .none: .secondary
        }
    }

    /// Semantic WCAG AA small-text color for priority labels and icons across boards and popovers.
    @MainActor var semanticTextColor: Color {
        switch self {
        case .urgent: Theme.redText
        case .high: Theme.amberText
        case .medium, .low, .none: Theme.textFaint
        }
    }
}

extension CardAgent {
    var tint: Color {
        if needsInput { return .orange }
        if status.isActive || isBackgroundWorking { return .blue }
        if allPRsDone { return .purple }
        if hasOpenPR { return .green }
        if status.isFinishedBadly { return .red }
        return .secondary
    }

    var symbol: String {
        if needsInput { return "questionmark.bubble.fill" }
        if status.isActive { return "gearshape.2.fill" }
        if isBackgroundWorking { return "hourglass" }
        if allPRsDone { return "arrow.triangle.merge" }
        if hasOpenPR { return "arrow.triangle.pull" }
        if status.isFinishedBadly { return "xmark.octagon.fill" }
        return "checkmark.circle.fill"
    }
}

extension CardAgent {
    /// `tint`, amber like needs-input when it's the user's turn (see `Board.awaitsUser(_:)`).
    func tint(awaitingUser: Bool) -> Color { awaitingUser && !needsInput ? .orange : tint }
    func symbol(awaitingUser: Bool) -> String {
        awaitingUser && !needsInput ? "arrowshape.turn.up.left.fill" : symbol
    }
}

/// The "Your turn" state: the agent finished and handed the work back without a PR.
enum YourTurn {
    static let help = "The agent finished without opening a PR and nothing is running, so the next step is yours. "
        + "It clears when you reply, a PR opens or the card moves to Done. Done with it? Settle the thread "
        + "(right-click the card or use the card panel)."
    static let withMateHelp = "The agent finished without opening a PR, and the board's captain (or minion) hears about "
        + "this card, so it goes first: it reads the agent and sends it on, settles it, or raises what you must "
        + "decide in your Inbox. It becomes your turn if the captain raises it or stops following up."
}

struct AgentPill: View {
    var agent: CardAgent
    /// It's the user's turn: show "Your turn" in amber, like needs-input.
    var awaitingUser = false
    var body: some View {
        let tint = resolvedTint
        // A layer-driven spinner while it runs: SwiftUI's own symbol effects redraw the window every frame.
        Label {
            Text(agent.displayState(awaitingUser: awaitingUser))
        } icon: {
            if agent.status.isActive {
                Spinner(color: tint, size: 9, lineWidth: 1.4)
            } else {
                Image(systemName: agent.symbol(awaitingUser: awaitingUser))
            }
        }
            .dsFont(.micro)
            .foregroundStyle(tint)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(tint.opacity(0.12), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
            .overlay(
                RoundedRectangle(cornerRadius: DS.Radius.sm)
                    .strokeBorder(tint.opacity(0.28), lineWidth: 0.5)
            )
            .help(awaitingUser && !agent.needsInput ? YourTurn.help : "")
    }

    @MainActor private var resolvedTint: Color {
        if agent.needsInput || awaitingUser { return Theme.amberText }
        if agent.status.isFinishedBadly { return Theme.redText }
        return agent.tint(awaitingUser: awaitingUser)
    }
}

enum DueFormat {
    static func text(_ date: Date) -> String {
        let cal = Calendar.current
        if cal.isDateInToday(date) { return "Today" }
        if cal.isDateInTomorrow(date) { return "Tomorrow" }
        if cal.isDateInYesterday(date) { return "Yesterday" }
        return date.formatted(.dateTime.month(.abbreviated).day())
    }

    static func isOverdue(_ date: Date) -> Bool {
        Calendar.current.startOfDay(for: date) < Calendar.current.startOfDay(for: .now)
    }
}

let boardSymbols = [
    "house", "cart", "checklist", "hammer", "wrench.and.screwdriver", "briefcase", "book", "dumbbell",
    "leaf", "car", "gift", "airplane", "dollarsign.circle", "heart", "sparkles", "shippingbox",
    "chevron.left.forwardslash.chevron.right", "terminal", "server.rack", "flag", "lightbulb", "star",
]
