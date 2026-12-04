import SwiftUI

extension Color {
    init?(hex: String?) {
        guard var s = hex?.trimmingCharacters(in: .whitespaces) else { return nil }
        if s.hasPrefix("#") { s.removeFirst() }
        guard s.count == 6, let v = UInt32(s, radix: 16) else { return nil }
        self.init(red: Double((v >> 16) & 0xFF) / 255, green: Double((v >> 8) & 0xFF) / 255, blue: Double(v & 0xFF) / 255)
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
}

extension CardAgent {
    var tint: Color {
        if needsInput { return .orange }
        if status.isActive { return .blue }
        if hasMergedPR { return .purple }
        if hasOpenPR { return .green }
        if status.isFinishedBadly { return .red }
        return .secondary
    }

    var symbol: String {
        if needsInput { return "questionmark.bubble.fill" }
        if status.isActive { return "gearshape.2.fill" }
        if hasMergedPR { return "arrow.triangle.merge" }
        if hasOpenPR { return "arrow.triangle.pull" }
        if status.isFinishedBadly { return "xmark.octagon.fill" }
        return "checkmark.circle.fill"
    }
}

struct AgentPill: View {
    var agent: CardAgent
    var body: some View {
        Label(agent.displayState, systemImage: agent.symbol)
            .font(.caption2.weight(.semibold))
            .foregroundStyle(agent.tint)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(agent.tint.opacity(0.12), in: Capsule())
            .symbolEffect(.pulse, isActive: agent.status.isActive)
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
