import SwiftUI

struct MateAvatar: View {
    var size: CGFloat = 30

    var body: some View {
        Image(systemName: "sparkles").font(.system(size: size * 0.45, weight: .semibold))
            .foregroundStyle(Theme.accentText)
            .frame(width: size, height: size)
            .background(Theme.accent.opacity(0.15), in: Circle())
    }
}

/// A mission at a glance (the captain shows these in chat; tap to open its thread): phase and stage, title, a progress bar made of its cards, and what it needs from you.
struct MissionCard: View {
    @Environment(AppStore.self) private var store
    let mission: Mission

    var body: some View {
        let cards = store.cards(of: mission)
        let waiting = store.waitingCount(of: mission)
        Button { store.openThread(.mission(mission.id)) } label: {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    PhasePill(mission: mission, cards: cards)
                    Spacer()
                    Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(Theme.label)
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(mission.title).font(.system(size: 18, weight: .bold)).foregroundStyle(Theme.text)
                    Text(mission.goal).font(.system(size: 13)).foregroundStyle(Theme.dim)
                        .multilineTextAlignment(.leading).lineLimit(2)
                }
                if !cards.isEmpty { StageBar(cards: cards) }
                HStack(spacing: 8) {
                    if waiting > 0 {
                        Circle().fill(Theme.needsYou).frame(width: 7, height: 7)
                        Text(waiting == 1 ? "1 thing needs you" : "\(waiting) things need you")
                            .font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.needsYou)
                    } else {
                        Circle().fill(Theme.green).frame(width: 7, height: 7)
                        Text("Running on its own").font(.system(size: 13, weight: .medium)).foregroundStyle(Theme.dim)
                    }
                    Spacer()
                }
            }
            .padding(14)
            .background(Theme.card, in: RoundedRectangle(cornerRadius: Theme.cardRadius))
            .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius)
                .stroke(waiting > 0 ? Theme.needsYou.opacity(0.4) : Theme.border, lineWidth: waiting > 0 ? 0.75 : 0.5))
        }
        .buttonStyle(.plain)
    }
}

/// "BUILD · stage 2 of 4" or "PLAN".
struct PhasePill: View {
    let mission: Mission
    let cards: [WorkItem]

    var body: some View {
        let done = cards.filter { $0.column == .done }.count
        HStack(spacing: 5) {
            Text(mission.phase.rawValue.uppercased()).font(.system(size: 10, weight: .heavy)).tracking(0.8)
            if mission.phase == .build, !cards.isEmpty {
                Text("· stage \(min(done + 1, cards.count)) of \(cards.count)").font(.system(size: 11, weight: .semibold))
            }
        }
        .foregroundStyle(mission.phase.tint)
        .padding(.horizontal, 8).padding(.vertical, 4)
        .background(mission.phase.tint.opacity(0.13), in: Capsule())
    }
}

/// One segment per stage (card), coloured by where it is: done, review, needs you, working, not started.
struct StageBar: View {
    let cards: [WorkItem]

    var body: some View {
        let done = cards.filter { $0.column == .done }.count
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 4) {
                ForEach(cards) { card in
                    Capsule().fill(card.column == .backlog ? Theme.border : card.column.tint)
                        .frame(height: 6)
                }
            }
            Text("\(done) of \(cards.count) stages done").font(.system(size: 11, weight: .medium))
                .foregroundStyle(Theme.label)
        }
    }
}

/// Plan → Approve → Build → Checks, with the current phase lit.
struct PhaseSteps: View {
    let current: Phase

    var body: some View {
        let currentIndex = Phase.steps.firstIndex(of: current) ?? Phase.steps.count
        HStack(spacing: 6) {
            ForEach(Array(Phase.steps.enumerated()), id: \.offset) { index, phase in
                let isDone = index < currentIndex
                let isCurrent = index == currentIndex
                HStack(spacing: 5) {
                    Image(systemName: isDone ? "checkmark.circle.fill" : isCurrent ? "circle.inset.filled" : "circle")
                        .font(.system(size: 12))
                    Text(phase.rawValue).font(.system(size: 12, weight: isCurrent ? .bold : .medium))
                }
                .foregroundStyle(isCurrent ? phase.tint : isDone ? Theme.dim : Theme.label)
                if index < Phase.steps.count - 1 {
                    Rectangle().fill(Theme.border).frame(height: 1).frame(maxWidth: 18)
                }
            }
        }
    }
}

/// A stage: its number, the card's title, and where it is ("Merged · PR #161", "Agent working", "Needs you").
struct StageRow: View {
    @Environment(AppStore.self) private var store
    let index: Int
    let card: WorkItem

    private var status: (String, String, Color) {
        switch card.column {
        case .done: ("checkmark.circle.fill", card.pr.map { "Merged · PR #\($0.number)" } ?? "Done", Theme.green)
        case .review: ("arrow.triangle.pull", "Ready for your review", Theme.accentText)
        case .needsYou: ("questionmark.circle.fill", "Agent has a question for you", Theme.needsYou)
        case .working: ("circle.dotted", "Agent working", Theme.workingText)
        case .backlog: ("circle", "Not started", Theme.label)
        }
    }

    var body: some View {
        let (icon, text, tint) = status
        VStack(alignment: .leading, spacing: 10) {
            Button { store.open(card) } label: {
                HStack(spacing: 12) {
                    Image(systemName: icon).font(.system(size: 18)).foregroundStyle(tint).frame(width: 24)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("S\(index) · \(card.title)").font(.system(size: 14, weight: .semibold))
                            .foregroundStyle(card.column == .backlog ? Theme.dim : Theme.text)
                            .multilineTextAlignment(.leading)
                        Text(text).font(.system(size: 12, weight: card.state == .waiting ? .semibold : .regular))
                            .foregroundStyle(tint)
                    }
                    Spacer(minLength: 6)
                    Image(systemName: "chevron.right").font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(Theme.label)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            // A stage waiting on you shows what it needs right here, so you can act without leaving the mission.
            if let question = card.question {
                Text(question.prompt).font(.system(size: 14)).foregroundStyle(Theme.text).padding(.leading, 36)
                AnswerButtons(options: question.options) { store.answer(card.id, with: $0) }.padding(.leading, 36)
            } else if card.column == .review {
                VStack(alignment: .leading, spacing: 8) {
                    if let pr = card.pr { PRLine(pr: pr) }
                    Button { store.approve(card.id) } label: {
                        Label("Approve & merge", systemImage: "checkmark")
                            .font(.system(size: 14, weight: .bold)).foregroundStyle(.black)
                            .frame(maxWidth: .infinity).padding(.vertical, 10)
                            .background(Theme.green, in: RoundedRectangle(cornerRadius: 10))
                    }
                    .buttonStyle(.plain)
                }
                .padding(.leading, 36)
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 12)
        .background(card.state == .waiting ? Theme.needsYou.opacity(0.05) : .clear)
    }
}

/// Back button bar for phones without the side rail.
struct BackBar: View {
    @Environment(AppStore.self) private var store
    let title: String
    var trailing: AnyView? = nil

    var body: some View {
        HStack(spacing: 4) {
            Button { store.back() } label: {
                Label(title, systemImage: "chevron.left").font(.system(size: 15, weight: .semibold))
                    .padding(.vertical, 8).padding(.trailing, 8)
            }
            Spacer()
            if let trailing { trailing }
        }
        .foregroundStyle(Theme.text)
        .padding(.horizontal, 12).padding(.vertical, 4)
        .background(Theme.bar)
    }
}
