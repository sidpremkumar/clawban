import SwiftUI

/// The Shipping Yard: header, board chips, canvas, what's going on, and the mate chat.
struct HomeView: View {
    @Environment(AppStore.self) private var store
    /// On a wide screen the canvas lives in its own pane, so the card is left out here.
    var showsCanvasCard = true
    /// Safe-area insets the parent ignored (RootView). Leading pads the whole column (a landscape phone's camera
    /// side); trailing only pads the header, the one row beside the Duo's status-bar column.
    var leadingInset: CGFloat = 0
    var trailingInset: CGFloat = 0
    @State private var draft = ""

    var body: some View {
        VStack(spacing: 0) {
            HeaderBar(trailingInset: trailingInset)
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 18) {
                        BoardChips()
                        if showsCanvasCard { CanvasCard().padding(.horizontal, 16) }
                        WhatsGoingOn()
                        MateChat().id("chat")
                    }
                    .padding(.vertical, 12)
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
        .padding(.leading, leadingInset)
        .background(Theme.background)
    }
}

private struct HeaderBar: View {
    @Environment(AppStore.self) private var store
    var trailingInset: CGFloat = 0

    var body: some View {
        HStack(spacing: 10) {
            Button { store.showSwitcher = true } label: {
                HStack(spacing: 8) {
                    RoundedRectangle(cornerRadius: 7).fill(store.board.color).frame(width: 26, height: 26)
                    Text(store.board.name).font(.system(size: 20, weight: .bold)).foregroundStyle(Theme.text)
                    Image(systemName: "chevron.down").font(.system(size: 12, weight: .bold)).foregroundStyle(Theme.dim)
                }
            }
            .accessibilityLabel("Switch board")
            Spacer()
            if store.totalWaiting > 0 {
                Text("\(store.totalWaiting) need you")
                    .font(.system(size: 12, weight: .bold))
                    .foregroundStyle(Theme.needsYou)
                    .padding(.horizontal, 10).padding(.vertical, 5)
                    .background(Theme.needsYou.opacity(0.13), in: Capsule())
                    .overlay(Capsule().stroke(Theme.needsYou.opacity(0.35), lineWidth: 0.5))
            }
            Button { store.showSettings = true } label: {
                Image(systemName: "gearshape").font(.system(size: 17)).foregroundStyle(Theme.dim)
                    .frame(width: 34, height: 34)
            }
            .accessibilityLabel("Settings")
        }
        .padding(.horizontal, 16).padding(.vertical, 8)
        .padding(.trailing, trailingInset)
        .background(Theme.bar)
    }
}

private struct BoardChips: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(store.boards) { board in
                    let selected = board.id == store.currentBoardID
                    Button { store.currentBoardID = board.id } label: {
                        HStack(spacing: 7) {
                            Text(board.name).font(.system(size: 13, weight: .semibold))
                            if board.waitingCount > 0 {
                                Circle().fill(Theme.needsYou).frame(width: 7, height: 7)
                            } else if board.workingCount > 0 {
                                Circle().fill(Theme.working).frame(width: 7, height: 7)
                            }
                        }
                        .foregroundStyle(selected ? Theme.text : Theme.dim)
                        .padding(.horizontal, 13).padding(.vertical, 8)
                        .cardSurface(selected ? Theme.cardSelected : Theme.card, radius: Theme.chipRadius + 2)
                    }
                }
            }
            .padding(.horizontal, 16)
        }
    }
}

private struct WhatsGoingOn: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel("What's going on")
            if store.board.items.isEmpty {
                Text("Nothing running on this board.").font(.system(size: 14)).foregroundStyle(Theme.dim)
                    .padding(.vertical, 6)
            }
            ForEach(store.board.items) { item in
                ItemRow(item: item)
            }
        }
        .padding(.horizontal, 16)
    }
}

private struct ItemRow: View {
    @Environment(AppStore.self) private var store
    let item: WorkItem
    @State private var pulse = false

    private var waiting: Bool { item.state == .waiting }

    var body: some View {
        HStack(spacing: 11) {
            Circle().fill(waiting ? Theme.needsYou : Theme.working)
                .frame(width: 9, height: 9)
                .opacity(waiting || !pulse ? 1 : 0.35)
                .animation(waiting ? nil : .easeInOut(duration: 0.9).repeatForever(autoreverses: true), value: pulse)
            VStack(alignment: .leading, spacing: 2) {
                Text(item.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text).lineLimit(1)
                Text("\(item.id) · \(waiting ? item.summary : "Working: \(item.summary)")")
                    .font(.system(size: 12)).foregroundStyle(Theme.dim).lineLimit(1)
            }
            Spacer(minLength: 6)
            if waiting {
                Button { store.selectedItem = item } label: {
                    TintChip(text: item.actionLabel, tint: Theme.needsYou)
                }
            }
        }
        .padding(12)
        .cardSurface()
        .onAppear { pulse = true }
    }
}

private struct MateChat: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel("Mate")
            ForEach(store.chat.suffix(6)) { message in
                HStack {
                    if message.fromUser { Spacer(minLength: 40) }
                    Text(message.text)
                        .font(.system(size: 14)).foregroundStyle(Theme.text)
                        .padding(.horizontal, 12).padding(.vertical, 9)
                        .background(message.fromUser ? Theme.userBubble : Theme.card,
                                    in: RoundedRectangle(cornerRadius: 14))
                        .overlay(RoundedRectangle(cornerRadius: 14)
                            .stroke(message.fromUser ? .clear : Theme.border, lineWidth: 0.5))
                    if !message.fromUser { Spacer(minLength: 40) }
                }
            }
        }
        .padding(.horizontal, 16)
    }
}
