import SwiftUI

/// The Chat tab under the mission tabs, docked or in the Shipping Yard: the Crew section when it is open, else the
/// selected tab's tray and conversation. A mission with its own mate shows that mate's chat (the composer talks to it);
/// the Board tab, and a mission still on the board's captain, show the board's captain (`MissionMates.chatRoute`).
struct MissionChatArea: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    /// The board's captain.
    var mate: MateLink
    /// The selected mission; nil is the Board tab.
    var mission: Mission?
    var inFullView = false
    /// How wide the tray and transcript may get (the Shipping Yard keeps lines readable); nil fills the panel.
    var readableWidth: CGFloat?
    var openCanvas: () -> Void

    var body: some View {
        if store.matePanel(for: board.id).matesOpen {
            MateMessageBoard(board: board)
                .frame(maxWidth: readableWidth)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            let route = MissionMates.chatRoute(for: mission)
            let boardChat = chat(for: mate)
            let shownLink = route.missionMate ?? mate
            GeometryReader { geo in
                let needsRoom = mission.map { !$0.questions.isEmpty || $0.phase == .approve }
                    ?? (!Missions.waitingAsks(on: board).isEmpty
                        || !Missions.continueAsks(on: board, cards: store.cards(in: board.id)).isEmpty)
                let trayCap = max(geo.size.height * (needsRoom ? 0.54 : 0.34), 140)
                VStack(spacing: 0) {
                    MissionTray(board: board, mission: mission, route: route, inFullView: inFullView,
                                maxBodyHeight: trayCap,
                                openMission: { store.switchMission($0, board: board, chat: boardChat) }) { text in
                        Task { _ = await boardChat.send(text, images: []) }
                    }
                    .frame(maxWidth: readableWidth)
                    .frame(maxWidth: .infinity)
                    MateConversation(board: board, chat: chat(for: shownLink), openCanvas: openCanvas,
                                     who: route.missionMate == nil ? "captain" : "mission mate",
                                     mateLink: route.missionMate,
                                     missionID: route.missionMate != nil ? mission?.id : nil)
                        .id(shownLink.threadID)
                        .frame(maxWidth: readableWidth)
                        .frame(maxWidth: .infinity)
                        // The board's captain is polled by the panel; a mission's own mate only while its chat is on show.
                        .modifier(MateThreadPolling(boardID: board.id, mateLink: route.missionMate,
                                                    workspaceRoot: board.rex?.repoPath, updateMateLink: false))
                }
                .frame(width: geo.size.width, height: geo.size.height)
            }
        }
    }

    private func chat(for link: MateLink) -> MateChat {
        MateChat.forAgent(link.threadID, runtime: link.effectiveRuntime, rex: link.rex,
                          workspaceRoot: board.rex?.repoPath, rexRuntime: agents.rexRuntime)
    }
}

/// Crew: the board's message board (`Board.mateMessages`), oldest first. Mission mates post to the board's captain
/// (`clawban_post_to_board`), the board's captain writes to a mission's mate (`clawban_tell_mission_mate`), and the user
/// can write to any of them from the composer at the bottom (`MateBoardPost`).
struct MateMessageBoard: View {
    var board: Board
    @State private var window = MateMessageWindow()

    var body: some View {
        let messages = board.mateMessages ?? []
        let hidden = window.start(in: messages)
        let visible = messages[hidden...]
        let titles = Dictionary(board.allMissions.map { ($0.id, $0.title) }, uniquingKeysWith: { a, _ in a })
        VStack(spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        if messages.isEmpty {
                            Text("Nothing on the message board yet. Each mission's mate posts here when the board's captain "
                                 + "should know something, and the board's captain writes back to them here.")
                                .dsFont(.body).foregroundStyle(Theme.textFaint)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        if hidden > 0 {
                            Button {
                                guard let anchor = window.showEarlier(in: messages) else { return }
                                DispatchQueue.main.async { proxy.scrollTo(anchor, anchor: .top) }
                            } label: {
                                Label("Show earlier messages (\(hidden) hidden)", systemImage: "chevron.up")
                                    .dsFont(.mono).foregroundStyle(Theme.textDim)
                                    .frame(maxWidth: .infinity).padding(.vertical, 5)
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                        ForEach(visible) { m in
                            MateMessageRow(message: m, missionTitle: m.missionID.flatMap { titles[$0] }).id(m.id)
                        }
                        Color.clear.frame(height: 1).id(Self.bottom)
                    }
                    .padding(12)
                }
                .onAppear { proxy.scrollTo(Self.bottom, anchor: .bottom) }
                .onChange(of: board.id) { _, _ in
                    window = MateMessageWindow()
                    proxy.scrollTo(Self.bottom, anchor: .bottom)
                }
                .onChange(of: messages.last?.id) { _, _ in
                    withAnimation(Theme.snappy) { proxy.scrollTo(Self.bottom, anchor: .bottom) }
                }
            }
            Rectangle().fill(Theme.hairline).frame(height: 1)
            MateMessageBoardComposer(board: board)
        }
        .background(Theme.column)
    }

    private static let bottom = "mates-bottom"
}

/// Isolated composer so typing a draft does not re-render every `MateMessageRow`.
private struct MateMessageBoardComposer: View {
    @Environment(AppStore.self) private var store
    var board: Board
    @State private var draft = ""
    @State private var recipientID = MateBoardPost.boardID
    @State private var sending = false
    @FocusState private var draftFocused: Bool

    var body: some View {
        let recipients = MateBoardPost.recipients(board: board)
        let chosen = recipients.first { $0.id == recipientID } ?? recipients.first
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text("To").dsFont(.meta).foregroundStyle(Theme.textFaint)
                Picker("", selection: Binding(get: { chosen?.id ?? MateBoardPost.boardID }, set: { recipientID = $0 })) {
                    ForEach(recipients) { r in
                        Text(r.missionID == nil ? r.label : "Mission: \(r.label)").tag(r.id)
                    }
                }
                .labelsHidden().pickerStyle(.menu).controlSize(.small).fixedSize()
                .disabled(recipients.isEmpty)
                Spacer(minLength: 0)
            }
            HStack(alignment: .bottom, spacing: 6) {
                TextField(chosen.map { "Write to the \($0.missionID == nil ? "board's captain" : "mate of \"\($0.label)\"")…" }
                          ?? "No one to write to", text: $draft, axis: .vertical)
                    .dsFont(.body).lineLimit(1...5)
                    .focused($draftFocused)
                    .panelField(focused: draftFocused, fill: Theme.card)
                    .onSubmit { post(to: chosen) }
                Button("Send") { post(to: chosen) }
                    .buttonStyle(ActionButtonStyle(tier: .primary))
                    .disabled(sending || chosen == nil || draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 9)
    }

    private func post(to recipient: MateBoardPost.Recipient?) {
        guard let recipient, !sending else { return }
        let text = draft
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        draft = ""
        sending = true
        let boardID = board.id, store = store
        Task {
            if let err = await MateBoardPost.send(text, to: recipient, boardID: boardID, store: store) {
                if draft.isEmpty { draft = text }
                let role: ChatRecoveryRole = recipient.missionID.map(ChatRecoveryRole.missionMate) ?? .captain
                let pres = ChatErrorRecovery.presentation(
                    for: err,
                    role: role,
                    hasPendingDraft: false,
                    canStartFreshSession: false,
                    canSwitchThread: false
                )
                store.toasts.show(ToastItem(
                    dedupKey: "crew-board-error:\(boardID.uuidString)",
                    tone: pres.tone,
                    title: pres.title,
                    detail: pres.detail,
                    rawDetail: pres.rawDetail,
                    duration: .seconds(6)
                ))
            }
            sending = false
        }
    }
}

/// One message on the board: who to whom, the mission it is about, when, and the text (selectable).
private struct MateMessageRow: View {
    var message: MateMessage
    var missionTitle: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 5) {
                Text(MateBoardPost.shortName(message.from, tagged: missionTitle != nil))
                    .foregroundStyle(message.from == MateMessage.user ? Theme.accent : Theme.text)
                Image(systemName: "arrow.right").dsFont(.micro).foregroundStyle(Theme.textFaint)
                Text(MateBoardPost.shortName(message.to, tagged: missionTitle != nil)).foregroundStyle(Theme.textDim)
                if let missionTitle {
                    Text(missionTitle).dsFont(.micro).foregroundStyle(Theme.textDim)
                        .lineLimit(1).truncationMode(.tail)
                        .padding(.horizontal, 5).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
                }
                Spacer(minLength: 4)
                Text(message.createdAt.formatted(.relative(presentation: .named)))
                    .dsFont(.mono).foregroundStyle(Theme.textFaint).fixedSize()
                    .help(message.createdAt.formatted(date: .abbreviated, time: .shortened))
            }
            .dsFont(.meta, weight: .semibold)
            .lineLimit(1)
            Text(message.text).dsFont(.body).foregroundStyle(Theme.text)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, 10).padding(.vertical, 8)
        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
    }
}
