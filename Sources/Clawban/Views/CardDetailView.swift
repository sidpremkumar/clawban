import SwiftUI

struct CardDetailView: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var cardID: UUID
    @State private var extraInstructions = ""
    @State private var useWorktree = true
    @State private var followUp = ""
    @State private var sending = false

    var body: some View {
        if let card = store.card(cardID), let board = store.board(card.boardID) {
            Form {
                Section {
                    TextField("", text: binding(card, \.title), prompt: Text("Title"), axis: .vertical)
                        .labelsHidden()
                        .font(.title3.weight(.semibold))
                        .textFieldStyle(.plain)
                        .multilineTextAlignment(.leading)
                        .lineLimit(1...4)
                    Picker("Status", selection: binding(card, \.columnID)) {
                        ForEach(board.columns) { col in
                            Label { Text(col.name) } icon: {
                                Image(systemName: "circle.fill").foregroundStyle(Color(hex: col.colorHex) ?? .gray)
                            }.tag(col.id)
                        }
                    }
                    Picker("Priority", selection: binding(card, \.priority)) {
                        ForEach(Priority.allCases) { p in Label(p.label, systemImage: p.symbol).tag(p) }
                    }
                    dueRow(card)
                    if !card.labels.isEmpty {
                        LabeledContent("Labels") { Text(card.labels.joined(separator: ", ")) }
                    }
                }

                Section("Notes") {
                    GrowingTextEditor(text: binding(card, \.notes), minHeight: 140)
                }

                if board.isLinear { linearSection(card) }
                agentSection(card, board)

                Section {
                    Button(card.linear != nil ? "Delete Card (archives the Linear issue)" : "Delete Card", role: .destructive) {
                        store.deleteCard(card.id)
                    }
                }
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)
            .background(Theme.sidebar)
            .toolbar {
                ToolbarItem {
                    Button { store.selectedCardID = nil } label: { Label("Close", systemImage: "sidebar.trailing") }
                        .help("Close inspector")
                }
            }
        } else {
            ContentUnavailableView("No card selected", systemImage: "rectangle.on.rectangle")
        }
    }

    private func binding<T>(_ card: Card, _ key: WritableKeyPath<Card, T>) -> Binding<T> {
        Binding(
            get: { store.card(cardID)?[keyPath: key] ?? card[keyPath: key] },
            set: { value in
                guard var c = store.card(cardID) else { return }
                c[keyPath: key] = value
                store.updateCard(c)
            })
    }

    @ViewBuilder
    private func dueRow(_ card: Card) -> some View {
        let hasDue = Binding(
            get: { store.card(cardID)?.dueDate != nil },
            set: { on in
                guard var c = store.card(cardID) else { return }
                c.dueDate = on ? Calendar.current.date(bySettingHour: 12, minute: 0, second: 0, of: .now) : nil
                store.updateCard(c)
            })
        Toggle("Due date", isOn: hasDue)
        if card.dueDate != nil {
            DatePicker("Due", selection: Binding(
                get: { store.card(cardID)?.dueDate ?? .now },
                set: { d in guard var c = store.card(cardID) else { return }; c.dueDate = d; store.updateCard(c) }),
                displayedComponents: .date)
        }
    }

    @ViewBuilder
    private func linearSection(_ card: Card) -> some View {
        Section("Linear") {
            if let l = card.linear {
                LabeledContent("Issue") {
                    if let url = URL(string: l.url) { Link(l.identifier, destination: url) } else { Text(l.identifier) }
                }
                if card.dirty {
                    Label("Local changes waiting to sync", systemImage: "icloud.and.arrow.up").foregroundStyle(.secondary)
                }
            } else {
                Label("Will be created in Linear on the next sync", systemImage: "icloud.and.arrow.up")
                    .foregroundStyle(.secondary)
            }
        }
    }

    @ViewBuilder
    private func agentSection(_ card: Card, _ board: Board) -> some View {
        Section("Agent (T3 Code)") {
            if board.t3 == nil {
                Text("Link a T3 Code project in Board Settings to hand cards to an agent.")
                    .foregroundStyle(.secondary)
            } else if let a = card.agent {
                LabeledContent("Status") { AgentPill(agent: a) }
                if let branch = a.branch {
                    LabeledContent("Branch") { Text(branch).font(.caption.monospaced()).textSelection(.enabled) }
                }
                ForEach(a.pullRequests, id: \.url) { pr in
                    LabeledContent("PR #\(pr.number)") {
                        HStack {
                            Text(pr.state ?? "").foregroundStyle(.secondary)
                            if let url = URL(string: pr.url) { Link("Open", destination: url) }
                        }
                    }
                }
                if let msg = a.lastMessage, !msg.isEmpty {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Latest reply").font(.caption).foregroundStyle(.secondary)
                        ScrollView {
                            Text(msg).font(.callout).textSelection(.enabled)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .frame(maxHeight: 180)
                    }
                }
                HStack {
                    Button("Open in T3 Code") { T3Client.open(link: a.link) }
                        .buttonStyle(.borderedProminent)
                    if let path = a.worktreePath {
                        Button("Reveal Worktree") {
                            NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
                        }
                    }
                    Spacer()
                    Button { Task { await agents.refresh(cardID: card.id) } } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .help("Refresh status")
                }
                TextField("Send a follow-up to the agent…", text: $followUp, axis: .vertical)
                    .lineLimit(1...5)
                    .disabled(sending)
                    .onSubmit(sendFollowUp)
                HStack {
                    Spacer()
                    Button("Send", action: sendFollowUp)
                        .disabled(followUp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || sending)
                }
                Button("Detach Thread", role: .destructive) { agents.detach(cardID: card.id) }
                    .help("Forget this thread here. The thread stays in T3 Code.")
            } else {
                TextField("Extra instructions (optional)", text: $extraInstructions, axis: .vertical)
                    .lineLimit(2...6)
                Toggle("Work in a new worktree off \(board.t3?.baseBranch ?? "main")", isOn: $useWorktree)
                if agents.startingCardIDs.contains(card.id) {
                    HStack { ProgressView().controlSize(.small); Text("Starting thread…") }
                } else {
                    Button {
                        let extra = extraInstructions
                        Task { await agents.startAgent(cardID: card.id, extraInstructions: extra, useWorktree: useWorktree) }
                    } label: {
                        Label("Start Agent", systemImage: "play.fill")
                    }
                    .buttonStyle(.borderedProminent)
                }
                Text("Starts a T3 Code thread with the card's title and notes as the prompt. The card follows the thread: In Progress while it runs, In Review when a PR opens, Done when it merges.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    private func sendFollowUp() {
        let text = followUp.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        sending = true
        Task {
            await agents.send(cardID: cardID, message: text)
            followUp = ""
            sending = false
        }
    }
}

/// A TextEditor that grows with its text instead of scrolling inside the inspector, so the
/// inspector has a single scroll bar. A hidden Text with the same font sets the height.
struct GrowingTextEditor: View {
    @Binding var text: String
    var minHeight: CGFloat = 80

    var body: some View {
        ZStack(alignment: .topLeading) {
            Text(text.isEmpty ? " " : text + "\n")
                .font(.body)
                .padding(.horizontal, 5)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .hidden()
            TextEditor(text: $text)
                .font(.body)
                .scrollContentBackground(.hidden)
                .scrollDisabled(true)
                .scrollIndicators(.never)
        }
        .frame(minHeight: minHeight, alignment: .topLeading)
    }
}
