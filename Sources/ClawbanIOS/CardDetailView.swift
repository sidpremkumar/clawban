import SwiftUI

/// One card, full screen: its status, the agent's question (if any), the PR, and a chat with the card's agent.
/// With the side rail, Back and the card's actions live there; without it, a bar across the top has them.
struct CardDetailView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.hasSideRail) private var hasSideRail
    let item: WorkItem
    @State private var draft = ""

    private var chat: [ChatMessage] { store.cardChats[item.id] ?? [] }

    var body: some View {
        VStack(spacing: 0) {
            if !hasSideRail { topBar }
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 18) {
                        header
                        if let question = item.question { asks(question) }
                        if item.column == .review { reviewActions }
                        agentChat.id("chat")
                    }
                    .padding(18)
                }
                .scrollDismissesKeyboard(.interactively)
                .onChange(of: chat.count) { withAnimation { proxy.scrollTo("chat", anchor: .bottom) } }
            }
            ComposerBar(placeholder: "Message the agent on \(item.id)", text: $draft) { text in
                store.send(text, toCard: item.id)
                draft = ""
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
        }
        .background(Theme.background)
    }

    private var topBar: some View {
        BackBar(title: "Back", trailing: item.column == .review ? AnyView(
            Button { store.approve(item.id) } label: {
                Label("Approve", systemImage: "checkmark.circle").font(.system(size: 14, weight: .semibold))
            }
            .tint(Theme.green)) : nil)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let mission = store.mission(forCard: item.id) {
                Button { store.openThread(.mission(mission.id)) } label: {
                    HStack(spacing: 5) {
                        Image(systemName: "scope").font(.system(size: 11, weight: .semibold))
                        Text(mission.title).fontWeight(.semibold)
                        if let stage = mission.cardIDs.firstIndex(of: item.id) {
                            Text("· stage \(stage + 1) of \(mission.cardIDs.count)")
                        }
                    }
                    .font(.system(size: 12))
                    .foregroundStyle(Theme.workingText)
                }
                .buttonStyle(.plain)
            }
            Text("\(item.id) · \(store.boardName(for: item.id))").font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Theme.dim)
            Text(item.title).font(.system(size: 22, weight: .bold)).foregroundStyle(Theme.text)
            HStack(spacing: 8) {
                TintChip(text: item.column.rawValue, tint: item.column.tint,
                         textColor: item.column == .working ? Theme.workingText : nil)
                if let priority = item.priority { TintChip(text: priority, systemImage: "flag.fill", tint: Theme.red) }
                TintChip(text: item.runtime, systemImage: "terminal", tint: Theme.accent, textColor: Theme.accentText)
            }
            if let pr = item.pr { PRLine(pr: pr) }
        }
    }

    private func asks(_ question: AgentQuestion) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("The agent asks".uppercased()).font(.system(size: 11, weight: .bold)).tracking(0.7)
                .foregroundStyle(Theme.needsYou)
            Text(question.prompt).font(.system(size: 16, weight: .medium)).foregroundStyle(Theme.text)
            AnswerButtons(options: question.options) { store.answer(item.id, with: $0) }
            Text("Tap an answer to send it, or write your own below.").font(.system(size: 12))
                .foregroundStyle(Theme.label)
        }
        .padding(14)
        .background(Theme.needsYou.opacity(0.07), in: RoundedRectangle(cornerRadius: Theme.cardRadius))
        .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius).stroke(Theme.needsYou.opacity(0.35), lineWidth: 0.5))
    }

    private var reviewActions: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Ready for review".uppercased()).font(.system(size: 11, weight: .bold)).tracking(0.7)
                .foregroundStyle(Theme.accentText)
            Text(item.summary).font(.system(size: 15)).foregroundStyle(Theme.text)
            Button { store.approve(item.id) } label: {
                Label("Approve & merge", systemImage: "checkmark")
                    .font(.system(size: 15, weight: .bold)).foregroundStyle(.black)
                    .frame(maxWidth: .infinity).padding(.vertical, 12)
                    .background(Theme.green, in: RoundedRectangle(cornerRadius: 11))
            }
            .buttonStyle(.plain)
            Text("Want changes? Tell the agent below.").font(.system(size: 12)).foregroundStyle(Theme.label)
        }
        .padding(14)
        .background(Theme.accent.opacity(0.07), in: RoundedRectangle(cornerRadius: Theme.cardRadius))
        .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius).stroke(Theme.accent.opacity(0.35), lineWidth: 0.5))
    }

    private var agentChat: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel("Chat with the agent on \(item.id)")
            if chat.isEmpty {
                Text("No messages yet. Anything you send goes to the agent on this card.")
                    .font(.system(size: 14)).foregroundStyle(Theme.dim)
            }
            ForEach(chat) { ChatBubble(message: $0) }
        }
    }
}
