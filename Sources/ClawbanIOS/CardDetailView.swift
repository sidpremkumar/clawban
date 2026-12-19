import SwiftUI

/// One card, full screen: its status, the agent's question (if any), the PR, and a chat with the card's agent.
/// With the side rail, Back and the card's actions live there; without it, a bar across the top has them.
struct CardDetailView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.hasSideRail) private var hasSideRail
    let item: WorkItem
    @State private var choice = 0
    @State private var draft = ""

    private var chat: [ChatMessage] { store.cardChats[item.id] ?? [] }

    var body: some View {
        VStack(spacing: 0) {
            if !hasSideRail { topBar }
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        header
                        if let question = item.question { asks(question) }
                        if let pr = item.pr { pullRequest(pr) }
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
        HStack(spacing: 4) {
            Button { store.closeCard() } label: {
                Label("Back", systemImage: "chevron.left").font(.system(size: 15, weight: .semibold))
                    .padding(.vertical, 8).padding(.trailing, 8)
            }
            Spacer()
            if item.column == .review {
                Button { store.approve(item.id) } label: {
                    Label("Approve", systemImage: "checkmark.circle").font(.system(size: 14, weight: .semibold))
                }
                .tint(Theme.green)
            }
            Button { store.showCanvas = true } label: {
                Image(systemName: "doc.richtext").frame(width: 36, height: 36)
            }
            .accessibilityLabel("Canvas")
        }
        .foregroundStyle(Theme.text)
        .padding(.horizontal, 12).padding(.vertical, 4)
        .background(Theme.bar)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("\(item.id) · \(store.boardName(for: item.id))").font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Theme.dim)
            Text(item.title).font(.system(size: 22, weight: .bold)).foregroundStyle(Theme.text)
            HStack(spacing: 8) {
                TintChip(text: item.column.rawValue, tint: item.column.tint,
                         textColor: item.column == .working ? Theme.workingText : nil)
                if let priority = item.priority { TintChip(text: priority, systemImage: "flag.fill", tint: Theme.red) }
                TintChip(text: item.runtime, systemImage: "terminal", tint: Theme.accent, textColor: Theme.accentText)
            }
        }
    }

    private func asks(_ question: AgentQuestion) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("The agent asks".uppercased()).font(.system(size: 11, weight: .bold)).tracking(0.7)
                .foregroundStyle(Theme.needsYou)
            Text(question.prompt).font(.system(size: 15, weight: .medium)).foregroundStyle(Theme.text)
            ForEach(question.options.indices, id: \.self) { i in
                Button { choice = i } label: {
                    HStack(spacing: 10) {
                        Image(systemName: choice == i ? "largecircle.fill.circle" : "circle")
                            .foregroundStyle(choice == i ? Theme.needsYou : Theme.label)
                        Text(question.options[i]).font(.system(size: 14)).foregroundStyle(Theme.text)
                            .multilineTextAlignment(.leading)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .padding(11)
                    .cardSurface(choice == i ? Theme.cardSelected : Theme.card, radius: 11)
                }
                .buttonStyle(.plain)
            }
            Button { store.answer(item.id, with: question.options[choice]) } label: {
                Text("Send answer").font(.system(size: 15, weight: .bold)).foregroundStyle(.black)
                    .frame(maxWidth: .infinity).padding(.vertical, 12)
                    .background(Theme.needsYou, in: RoundedRectangle(cornerRadius: 11))
            }
        }
        .padding(14)
        .background(Theme.needsYou.opacity(0.10), in: RoundedRectangle(cornerRadius: Theme.cardRadius))
        .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius).stroke(Theme.needsYou.opacity(0.35), lineWidth: 0.5))
    }

    private func pullRequest(_ pr: PullRequest) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel("Pull request")
            HStack(spacing: 10) {
                Image(systemName: "arrow.triangle.pull").foregroundStyle(Theme.green)
                Text("#\(pr.number)").font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                TintChip(text: pr.checksPass ? "Checks pass" : "Checks failing",
                         systemImage: pr.checksPass ? "checkmark" : "xmark", tint: pr.checksPass ? Theme.green : Theme.red)
                Spacer()
            }
            Text("+\(pr.additions) −\(pr.deletions) · \(pr.files) files").font(.system(size: 13, design: .monospaced))
                .foregroundStyle(Theme.dim)
        }
        .padding(14).frame(maxWidth: .infinity, alignment: .leading).cardSurface()
    }

    private var agentChat: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel("Chat with the agent")
            if chat.isEmpty {
                Text("No messages yet. Anything you send goes to the agent on this card.")
                    .font(.system(size: 14)).foregroundStyle(Theme.dim)
            }
            ForEach(chat) { ChatBubble(message: $0) }
        }
    }
}
