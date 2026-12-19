import SwiftUI

/// Home: the chat with the board's captain. The captain knows the missions, the inbox and the board, and brings them
/// into the conversation as live cards (a mission's status, a question you can answer, a PR you can approve), so
/// most things can be done right here. The strip at the top switches to a mission's own mate thread.
struct MateView: View {
    @Environment(AppStore.self) private var store
    @State private var draft = ""

    private var messages: [ChatMessage] { store.messages(in: store.thread) }

    private var placeholder: String {
        store.threadMission == nil ? "Message the captain" : "Message this mission's mate"
    }

    var body: some View {
        VStack(spacing: 0) {
            HeaderBar()
            ThreadStrip()
            if let mission = store.threadMission {
                MissionHeader(mission: mission).id(mission.id)
            }
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 14) {
                        ForEach(messages) { MessageView(message: $0) }
                        Color.clear.frame(height: 1).id("end")
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 14)
                }
                .scrollDismissesKeyboard(.interactively)
                .defaultScrollAnchor(.bottom)
                .onChange(of: messages.count) { withAnimation { proxy.scrollTo("end", anchor: .bottom) } }
                .onChange(of: store.thread) { proxy.scrollTo("end", anchor: .bottom) }
            }
            ComposerBar(placeholder: placeholder, text: $draft) { text in
                store.send(text, in: store.thread)
                draft = ""
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
        }
        .background(Theme.background)
    }
}

/// Board captain, then one chip per active mission. An amber dot means that mission needs you.
private struct ThreadStrip: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                chip(.board, label: "Board captain", icon: "sparkles", dot: nil)
                ForEach(store.boardMissions.filter { $0.phase != .done }) { mission in
                    chip(.mission(mission.id), label: mission.title, icon: nil,
                         dot: store.waitingCount(of: mission) > 0 ? Theme.needsYou : mission.phase.tint.opacity(0.7))
                }
            }
            .padding(.horizontal, 16).padding(.vertical, 10)
        }
        .scrollIndicators(.hidden)
        .background(Theme.bar)
        .overlay(alignment: .bottom) { Rectangle().fill(Theme.border).frame(height: 0.5) }
    }

    private func chip(_ thread: Thread, label: String, icon: String?, dot: Color?) -> some View {
        let selected = store.thread == thread
        return Button { store.openThread(thread) } label: {
            HStack(spacing: 6) {
                if let icon { Image(systemName: icon).font(.system(size: 11, weight: .bold)) }
                if let dot { Circle().fill(dot).frame(width: 7, height: 7) }
                Text(label).font(.system(size: 13, weight: .semibold)).lineLimit(1)
            }
            .foregroundStyle(selected ? Theme.text : Theme.dim)
            .padding(.horizontal, 12).padding(.vertical, 7)
            .background(selected ? Theme.accent.opacity(0.22) : Theme.card, in: Capsule())
            .overlay(Capsule().stroke(selected ? Theme.accent.opacity(0.6) : Theme.border, lineWidth: 0.75))
        }
        .buttonStyle(.plain)
    }
}

/// Above a mission's thread: phase, stage progress and what it needs, with its stages and decisions one tap away.
private struct MissionHeader: View {
    @Environment(AppStore.self) private var store
    let mission: Mission
    @State private var expanded = false

    var body: some View {
        let cards = store.cards(of: mission)
        VStack(alignment: .leading, spacing: 10) {
            Button { withAnimation(.snappy) { expanded.toggle() } } label: {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 8) {
                        PhasePill(mission: mission, cards: cards)
                        Spacer()
                        Text(expanded ? "Hide" : cards.isEmpty ? "Plan" : "Stages")
                            .font(.system(size: 12, weight: .semibold)).foregroundStyle(Theme.accentText)
                        Image(systemName: "chevron.down").font(.system(size: 11, weight: .bold))
                            .foregroundStyle(Theme.accentText).rotationEffect(.degrees(expanded ? 180 : 0))
                    }
                    Text(mission.goal).font(.system(size: 13)).foregroundStyle(Theme.dim)
                        .multilineTextAlignment(.leading).lineLimit(expanded ? nil : 1)
                    if !cards.isEmpty { StageBar(cards: cards) }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if expanded {
                PhaseSteps(current: mission.phase)
                if !cards.isEmpty {
                    VStack(spacing: 0) {
                        ForEach(Array(cards.enumerated()), id: \.element.id) { index, card in
                            if index > 0 { Divider().overlay(Theme.border).padding(.leading, 50) }
                            StageRow(index: index + 1, card: card)
                        }
                    }
                    .clipShape(RoundedRectangle(cornerRadius: Theme.cardRadius))
                    .cardSurface()
                }
                if !mission.decisions.isEmpty { DecisionList(decisions: mission.decisions) }
                Label(mission.autonomy, systemImage: "pause.circle").font(.system(size: 12, weight: .medium))
                    .foregroundStyle(Theme.label)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 12)
        .frame(maxHeight: expanded ? 460 : nil, alignment: .top)
        .background(Theme.sheet)
        .overlay(alignment: .bottom) { Rectangle().fill(Theme.border).frame(height: 0.5) }
    }
}

private struct DecisionList: View {
    let decisions: [Decision]

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(decisions) { decision in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(decision.id).font(.system(size: 11, weight: .bold, design: .monospaced))
                        .foregroundStyle(Theme.label).frame(width: 22, alignment: .leading)
                    Text(decision.text).font(.system(size: 13)).foregroundStyle(Theme.text)
                    Spacer(minLength: 4)
                    Text(decision.byOwner ? "yours" : "default").font(.system(size: 10, weight: .bold))
                        .foregroundStyle(decision.byOwner ? Theme.accentText : Theme.needsYou)
                }
            }
        }
    }
}

/// One chat message and the live cards attached to it.
private struct MessageView: View {
    let message: ChatMessage

    var body: some View {
        if message.fromUser {
            ChatBubble(message: message)
        } else {
            // Full width: the attached cards need the room more than an avatar column does.
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 7) {
                    MateAvatar(size: 22)
                    Text("Captain").font(.system(size: 12, weight: .bold)).foregroundStyle(Theme.label)
                }
                Text(message.text).font(.system(size: 15)).foregroundStyle(Theme.text)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                ForEach(message.attachments, id: \.self) { AttachmentView(attachment: $0) }
            }
        }
    }
}

/// A live card in the chat. It reads the current state, so once you've answered or approved, it shows that.
private struct AttachmentView: View {
    @Environment(AppStore.self) private var store
    let attachment: Attachment

    var body: some View {
        switch attachment {
        case .mission(let id):
            if let mission = store.mission(id) { MissionCard(mission: mission) }
        case .card(let id):
            if let card = store.card(id) {
                if card.state == .waiting {
                    InboxCard(item: card, showsMission: store.thread == .board)
                } else {
                    DoneRow(text: "\(card.id) · \(card.summary)", action: { store.open(card) })
                }
            }
        case .decision(let id):
            if let mission = store.mission(id) {
                if let question = mission.question {
                    DecisionCard(mission: mission, question: question, showsMission: store.thread == .board)
                } else if let last = mission.decisions.last {
                    DoneRow(text: "\(last.id) recorded · \(last.text)", action: { store.openThread(.mission(id)) })
                }
            }
        }
    }
}

/// What an attachment collapses to once it's handled.
private struct DoneRow: View {
    let text: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: "checkmark.circle.fill").foregroundStyle(Theme.green)
                Text(text).font(.system(size: 13)).foregroundStyle(Theme.dim).lineLimit(2)
                    .multilineTextAlignment(.leading)
                Spacer(minLength: 4)
                Image(systemName: "chevron.right").font(.system(size: 11, weight: .semibold)).foregroundStyle(Theme.label)
            }
            .padding(.horizontal, 12).padding(.vertical, 10)
            .cardSurface()
        }
        .buttonStyle(.plain)
    }
}
