import SwiftUI

/// One mission: the goal and phase, what it needs from you, its stages (cards) in order, the decisions so far, and
/// its thread with the mate.
struct MissionView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.hasSideRail) private var hasSideRail
    let mission: Mission
    @State private var draft = ""

    private var cards: [WorkItem] { store.cards(of: mission) }
    private var chat: [ChatMessage] { store.missionChats[mission.id] ?? [] }

    var body: some View {
        VStack(spacing: 0) {
            if !hasSideRail { BackBar(title: "Missions") }
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 22) {
                        header
                        if let question = mission.question {
                            DecisionCard(mission: mission, question: question, showsMission: false)
                        }
                        if !cards.isEmpty { stages }
                        if !mission.decisions.isEmpty { decisions }
                        thread.id("chat")
                    }
                    .padding(18)
                }
                .scrollDismissesKeyboard(.interactively)
                .onChange(of: chat.count) { withAnimation { proxy.scrollTo("chat", anchor: .bottom) } }
            }
            ComposerBar(placeholder: "Message the mate about this mission", text: $draft) { text in
                store.send(text, toMission: mission.id)
                draft = ""
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
        }
        .background(Theme.background)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("MISSION · \(store.board.name.uppercased())").font(.system(size: 11, weight: .bold)).tracking(0.7)
                .foregroundStyle(Theme.label)
            Text(mission.title).font(.system(size: 26, weight: .bold)).foregroundStyle(Theme.text)
            Text(mission.goal).font(.system(size: 15)).foregroundStyle(Theme.dim)
            PhaseSteps(current: mission.phase)
            HStack(spacing: 14) {
                if !cards.isEmpty {
                    Label("\(cards.filter { $0.column == .done }.count) of \(cards.count) stages done",
                          systemImage: "flag.checkered")
                }
                Label(mission.autonomy, systemImage: "pause.circle")
            }
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(Theme.label)
        }
    }

    private var stages: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionLabel("Stages · one card and one PR each")
            VStack(spacing: 0) {
                ForEach(Array(cards.enumerated()), id: \.element.id) { index, card in
                    if index > 0 { Divider().overlay(Theme.border).padding(.leading, 50) }
                    StageRow(index: index + 1, card: card)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: Theme.cardRadius))
            .cardSurface()
        }
    }

    private var decisions: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionLabel("Decisions")
            VStack(alignment: .leading, spacing: 10) {
                ForEach(mission.decisions) { decision in
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text(decision.id).font(.system(size: 12, weight: .bold, design: .monospaced))
                            .foregroundStyle(Theme.label).frame(width: 24, alignment: .leading)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(decision.text).font(.system(size: 14)).foregroundStyle(Theme.text)
                            Text(decision.byOwner ? "Your decision" : "Agent's default, until you decide")
                                .font(.system(size: 11, weight: .medium))
                                .foregroundStyle(decision.byOwner ? Theme.accentText : Theme.needsYou)
                        }
                    }
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .cardSurface()
        }
    }

    private var thread: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel("Mission thread with the mate")
            ForEach(chat) { ChatBubble(message: $0) }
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
private struct StageRow: View {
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

/// The board-wide chat with the mate.
struct BoardChatView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.hasSideRail) private var hasSideRail
    @State private var draft = ""

    var body: some View {
        VStack(spacing: 0) {
            if !hasSideRail { BackBar(title: "Missions") }
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        HStack(spacing: 10) {
                            MateAvatar(size: 36)
                            VStack(alignment: .leading, spacing: 2) {
                                Text("\(store.board.name) mate").font(.system(size: 18, weight: .bold))
                                    .foregroundStyle(Theme.text)
                                Text("Plans missions with you and keeps the board moving")
                                    .font(.system(size: 12)).foregroundStyle(Theme.dim)
                            }
                        }
                        .padding(.bottom, 8)
                        ForEach(store.chat) { ChatBubble(message: $0) }
                        Color.clear.frame(height: 1).id("end")
                    }
                    .padding(18)
                }
                .onAppear { proxy.scrollTo("end", anchor: .bottom) }
                .onChange(of: store.chat.count) { withAnimation { proxy.scrollTo("end", anchor: .bottom) } }
            }
            ComposerBar(placeholder: "Message the mate", text: $draft) { text in
                store.send(text)
                draft = ""
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
        }
        .background(Theme.background)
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
