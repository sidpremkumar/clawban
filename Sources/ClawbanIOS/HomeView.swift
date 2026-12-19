import SwiftUI

/// The Shipping Yard, read top to bottom in order of what matters:
/// 1. Needs you: every card waiting on you, as a card you can act on right here (answer, approve).
/// 2. Working: what agents are doing, one line each.
/// 3. The mate's canvas (a small tile; tap for full screen) and the mate chat, with the composer pinned below.
struct HomeView: View {
    @Environment(AppStore.self) private var store
    /// On a wide screen the canvas lives in its own pane, so the tile is left out here.
    var showsCanvasCard = true
    @State private var draft = ""

    private var waiting: [WorkItem] { store.board.items.filter { $0.state == .waiting } }
    private var working: [WorkItem] { store.board.items.filter { $0.state == .working } }

    var body: some View {
        VStack(spacing: 0) {
            HeaderBar()
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 24) {
                        needsYou
                        if !working.isEmpty { workingSection }
                        if showsCanvasCard { CanvasTile() }
                        MateChat().id("chat")
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 14)
                }
                .scrollDismissesKeyboard(.interactively)
                .onChange(of: store.chat.count) { withAnimation { proxy.scrollTo("chat", anchor: .bottom) } }
            }
            ComposerBar(placeholder: "Ask the mate… @ a card", text: $draft) { text in
                store.send(text)
                draft = ""
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
        }
        .background(Theme.background)
    }

    private var needsYou: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionHeader(title: "Needs you", count: waiting.count, tint: Theme.needsYou)
            if waiting.isEmpty {
                AllClear()
            }
            ForEach(waiting) { InboxCard(item: $0) }
        }
    }

    private var workingSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionHeader(title: "Working", count: working.count, tint: Theme.working)
            VStack(spacing: 0) {
                ForEach(Array(working.enumerated()), id: \.element.id) { index, item in
                    if index > 0 { Divider().overlay(Theme.border).padding(.leading, 34) }
                    WorkingRow(item: item)
                }
            }
            .cardSurface()
        }
    }
}

/// Board name (tap to switch boards) and settings. Without the side rail it also carries the Yard/Board picker.
struct HeaderBar: View {
    @Environment(AppStore.self) private var store
    @Environment(\.hasSideRail) private var hasSideRail

    var body: some View {
        VStack(spacing: 10) {
            HStack(spacing: 10) {
                Button { store.showSwitcher = true } label: {
                    HStack(spacing: 9) {
                        RoundedRectangle(cornerRadius: 7).fill(store.board.color).frame(width: 24, height: 24)
                        Text(store.board.name).font(.system(size: 22, weight: .bold)).foregroundStyle(Theme.text)
                        Image(systemName: "chevron.down").font(.system(size: 12, weight: .bold)).foregroundStyle(Theme.dim)
                    }
                }
                .accessibilityLabel("Switch board, current board \(store.board.name)")
                Spacer()
                if !hasSideRail {
                    Button { store.showSettings = true } label: {
                        Image(systemName: "gearshape").font(.system(size: 17)).foregroundStyle(Theme.dim)
                            .frame(width: 34, height: 34)
                    }
                    .accessibilityLabel("Settings")
                }
            }
            if !hasSideRail {
                Picker("View", selection: Binding(get: { store.screen },
                                                  set: { s in withAnimation(.snappy) { store.screen = s } })) {
                    Text("Yard").tag(Screen.yard)
                    Text("Board").tag(Screen.board)
                }
                .pickerStyle(.segmented)
            }
        }
        .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 10)
        .background(Theme.bar)
    }
}

/// "NEEDS YOU  3" with a coloured dot.
struct SectionHeader: View {
    let title: String
    let count: Int
    let tint: Color

    var body: some View {
        HStack(spacing: 7) {
            Circle().fill(tint).frame(width: 8, height: 8)
            SectionLabel(title)
            Text("\(count)").font(.system(size: 11, weight: .bold)).foregroundStyle(Theme.label)
            Spacer()
        }
    }
}

private struct AllClear: View {
    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "checkmark.circle.fill").font(.system(size: 22)).foregroundStyle(Theme.green)
            VStack(alignment: .leading, spacing: 2) {
                Text("All clear").font(.system(size: 15, weight: .semibold)).foregroundStyle(Theme.text)
                Text("Nothing is waiting on you on this board.").font(.system(size: 13)).foregroundStyle(Theme.dim)
            }
            Spacer()
        }
        .padding(14)
        .cardSurface()
    }
}

/// A card waiting on you, with its action inline: tap an answer to send it, or approve a review.
/// Tapping the title opens the card (chat with the agent, PR details).
struct InboxCard: View {
    @Environment(AppStore.self) private var store
    let item: WorkItem

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Button { store.open(item) } label: {
                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 6) {
                        Text(item.column == .needsYou ? "QUESTION" : "REVIEW")
                            .font(.system(size: 10, weight: .heavy)).tracking(0.8)
                            .foregroundStyle(item.column == .needsYou ? Theme.needsYou : Theme.accentText)
                        Text("· \(item.id) · \(item.runtime)").font(.system(size: 11, weight: .medium))
                            .foregroundStyle(Theme.label)
                        if item.priority != nil {
                            Image(systemName: "flag.fill").font(.system(size: 9)).foregroundStyle(Theme.red)
                        }
                        Spacer()
                        Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold))
                            .foregroundStyle(Theme.label)
                    }
                    Text(item.title).font(.system(size: 16, weight: .semibold)).foregroundStyle(Theme.text)
                        .multilineTextAlignment(.leading)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if let question = item.question {
                Text(question.prompt).font(.system(size: 14)).foregroundStyle(Theme.dim)
                AnswerButtons(cardID: item.id, question: question)
            } else if item.column == .review {
                Text(item.summary).font(.system(size: 14)).foregroundStyle(Theme.dim)
                if let pr = item.pr { PRLine(pr: pr) }
                HStack(spacing: 8) {
                    Button { store.approve(item.id) } label: {
                        Label("Approve & merge", systemImage: "checkmark")
                            .font(.system(size: 14, weight: .bold)).foregroundStyle(.black)
                            .frame(maxWidth: .infinity).padding(.vertical, 11)
                            .background(Theme.green, in: RoundedRectangle(cornerRadius: 11))
                    }
                    Button { store.open(item) } label: {
                        Text("Look first").font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                            .padding(.horizontal, 16).padding(.vertical, 11)
                            .cardSurface(Theme.cardSelected, radius: 11)
                    }
                }
                .buttonStyle(.plain)
            }
        }
        .padding(14)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: Theme.cardRadius))
        .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius)
            .stroke((item.column == .needsYou ? Theme.needsYou : Theme.accent).opacity(0.35), lineWidth: 0.75))
        .transition(.asymmetric(insertion: .opacity, removal: .move(edge: .leading).combined(with: .opacity)))
    }
}

/// The agent's options as buttons: one tap sends that answer.
struct AnswerButtons: View {
    @Environment(AppStore.self) private var store
    let cardID: String
    let question: AgentQuestion

    var body: some View {
        VStack(spacing: 8) {
            ForEach(question.options, id: \.self) { option in
                Button { store.answer(cardID, with: option) } label: {
                    HStack(spacing: 10) {
                        Text(option).font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                            .multilineTextAlignment(.leading)
                        Spacer(minLength: 8)
                        Image(systemName: "arrow.up.circle.fill").font(.system(size: 18))
                            .foregroundStyle(Theme.needsYou)
                    }
                    .padding(.horizontal, 13).padding(.vertical, 11)
                    .background(Theme.needsYou.opacity(0.10), in: RoundedRectangle(cornerRadius: 11))
                    .overlay(RoundedRectangle(cornerRadius: 11).stroke(Theme.needsYou.opacity(0.30), lineWidth: 0.5))
                }
                .buttonStyle(.plain)
                .accessibilityHint("Sends this answer to the agent")
            }
        }
    }
}

/// "#170 · checks pass · +214 −38"
struct PRLine: View {
    let pr: PullRequest

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "arrow.triangle.pull").font(.system(size: 11, weight: .semibold))
            Text("#\(pr.number)").fontWeight(.semibold)
            Text("·")
            Image(systemName: pr.checksPass ? "checkmark.circle.fill" : "xmark.circle.fill")
                .foregroundStyle(pr.checksPass ? Theme.green : Theme.red)
            Text(pr.checksPass ? "checks pass" : "checks failing")
            Text("·")
            Text("+\(pr.additions) −\(pr.deletions)").font(.system(size: 12, design: .monospaced))
        }
        .font(.system(size: 12))
        .foregroundStyle(Theme.dim)
    }
}

private struct WorkingRow: View {
    @Environment(AppStore.self) private var store
    let item: WorkItem
    @State private var pulse = false

    var body: some View {
        Button { store.open(item) } label: {
            HStack(spacing: 12) {
                Circle().fill(Theme.working).frame(width: 8, height: 8)
                    .opacity(pulse ? 0.35 : 1)
                    .animation(.easeInOut(duration: 0.9).repeatForever(autoreverses: true), value: pulse)
                VStack(alignment: .leading, spacing: 2) {
                    Text(item.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                        .lineLimit(1)
                    Text(item.summary).font(.system(size: 12)).foregroundStyle(Theme.dim).lineLimit(1)
                }
                Spacer(minLength: 6)
                Text(item.runtime).font(.system(size: 11, weight: .medium)).foregroundStyle(Theme.label)
                Image(systemName: "chevron.right").font(.system(size: 11, weight: .semibold)).foregroundStyle(Theme.label)
            }
            .padding(.horizontal, 14).padding(.vertical, 12)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onAppear { pulse = true }
    }
}

/// The mate's canvas as a small tile: icon, title, what it explains. Tap for full screen.
private struct CanvasTile: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionLabel("Canvas")
            Button { store.showCanvas = true } label: {
                HStack(spacing: 12) {
                    Image(systemName: "doc.richtext").font(.system(size: 18)).foregroundStyle(Theme.accentText)
                        .frame(width: 40, height: 40)
                        .background(Theme.accent.opacity(0.13), in: RoundedRectangle(cornerRadius: 10))
                    VStack(alignment: .leading, spacing: 2) {
                        Text(MockData.canvasTitle).font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                        Text(MockData.canvasSubtitle).font(.system(size: 12)).foregroundStyle(Theme.dim)
                    }
                    Spacer()
                    Image(systemName: "arrow.up.left.and.arrow.down.right").font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(Theme.label)
                }
                .padding(12)
                .cardSurface()
            }
            .buttonStyle(.plain)
        }
    }
}

private struct MateChat: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel("Mate")
            ForEach(store.chat.suffix(6)) { ChatBubble(message: $0) }
        }
    }
}
