import SwiftUI
import AppKit

/// Full-view split studio for a single Mission (Blueprint canvas on the left, focused Decision Deck + collapsible
/// mission mate chat on the right, and an overhead gantry claw that delivers locked decisions & approvals to the
/// Mate Bay).
struct MissionWorkbenchView: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var board: Board
    var boardMate: MateLink
    var mission: Mission
    @Binding var sidebarVisible: Bool
    var close: () -> Void

    @State private var dispatcher = MissionClawDispatcher()
    @State private var railWidth: CGFloat = 410
    @State private var liveRailWidth: CGFloat?
    @State private var dragStartRailWidth: CGFloat?
    /// Nil follows the smart default (collapsed while a decision/approval awaits you; open otherwise).
    @State private var userChatExpanded: Bool?
    @State private var activeQuestionID: UUID?
    @State private var keyMonitor: Any?

    private var route: MissionMates.ChatRoute { MissionMates.chatRoute(for: mission) }
    private var shownLink: MateLink { route.missionMate ?? boardMate }

    private var chat: MateChat {
        MateChat.forAgent(shownLink.threadID, runtime: shownLink.effectiveRuntime, rex: shownLink.rex,
                          workspaceRoot: board.rex?.repoPath, rexRuntime: agents.rexRuntime)
    }

    private var boardChat: MateChat {
        MateChat.forAgent(boardMate.threadID, runtime: boardMate.effectiveRuntime, rex: boardMate.rex,
                          workspaceRoot: board.rex?.repoPath, rexRuntime: agents.rexRuntime)
    }

    private var activeQuestion: MissionQuestion? {
        if let id = activeQuestionID, let match = mission.questions.first(where: { $0.id == id }) {
            return match
        }
        return mission.questions.first
    }

    private var hasFocusedCard: Bool {
        !mission.questions.isEmpty || mission.phase == .approve || !mission.pendingAmendments.isEmpty
            || (mission.phase == .build && (!mission.allAcceptance.isEmpty || !mission.allAmendments.isEmpty))
    }

    private var chatExpanded: Bool {
        userChatExpanded ?? !hasFocusedCard
    }

    private func sendToMission(_ text: String) {
        let boardID = board.id, missionID = mission.id, store = store, boardChat = boardChat
        Task {
            await MissionMates.send(text, missionID: missionID, boardID: boardID, store: store) { fallbackText in
                Task { _ = await boardChat.send(fallbackText, images: []) }
            }
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            WorkbenchHeader(board: board, mission: mission, mateLink: shownLink, chat: chat,
                            note: route.note, dispatcher: dispatcher,
                            sidebarVisible: $sidebarVisible, close: close,
                            boardSend: { [boardChat] text in Task { _ = await boardChat.send(text, images: []) } })
            GeometryReader { geo in
                let clampedRail = clampRail(liveRailWidth ?? railWidth, totalWidth: geo.size.width)
                HStack(spacing: 0) {
                    MissionBlueprintPane(board: board, mission: mission, mateLink: shownLink, chat: chat, send: sendToMission)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                    WorkbenchDivider(currentWidth: clampedRail, totalWidth: geo.size.width,
                                     liveWidth: $liveRailWidth, dragStartWidth: $dragStartRailWidth) { finalWidth in
                        railWidth = finalWidth
                    }
                    actionRail(height: geo.size.height)
                        .frame(width: clampedRail, height: geo.size.height)
                }
            }
        }
        .background(Theme.column)
        .coordinateSpace(name: MissionClawSpace.name)
        .overlay { MissionClawOverlay(dispatcher: dispatcher) }
        .modifier(MateThreadPolling(boardID: board.id, mateLink: route.missionMate,
                                    workspaceRoot: board.rex?.repoPath, updateMateLink: false))
        .onChange(of: mission.id) { _, _ in
            dispatcher.cancel()
            dispatcher.optionCenters = [:]
            activeQuestionID = nil
            userChatExpanded = nil
        }
        // A mention is waiting (⌘-click in the sidebar): the drawer's composer takes it once the chat is open.
        .onChange(of: store.mateMentionRequest, initial: true) { _, request in
            if request != nil, !chatExpanded { withAnimation(Theme.snappy) { userChatExpanded = true } }
        }
        .onAppear { installNumberKeyShortcuts() }
        .onDisappear {
            removeNumberKeyShortcuts()
            dispatcher.cancel()
        }
    }

    private func clampRail(_ proposed: CGFloat, totalWidth: CGFloat) -> CGFloat {
        let maxRail = max(330, min(560, totalWidth * 0.48))
        return min(max(proposed, 330), maxRail)
    }

    @ViewBuilder
    private func actionRail(height: CGFloat) -> some View {
        let drawerMaxHeight = hasFocusedCard ? max(height * 0.44, 210) : max(height * 0.68, 260)
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    if let q = activeQuestion {
                        if mission.questions.count > 1 {
                            questionSwitcher
                        }
                        DecisionCard(board: board, mission: mission, question: q,
                                     queueBadge: mission.questions.count > 1
                                         ? "\(questionPosition(of: q)) of \(mission.questions.count)" : nil,
                                     clawSpaceName: MissionClawSpace.name,
                                     onOptionCenter: { idx, pt in dispatcher.optionCenters[idx] = pt },
                                     onDispatch: { crate, source in
                                         dispatcher.dispatch(crate, from: source, reduceMotion: reduceMotion)
                                     },
                                     send: sendToMission)
                        if !q.options.isEmpty {
                            Text("Press 1–\(min(q.options.count, 4)) to lock an option, or expand chat below to ask the mate first.")
                                .dsFont(.meta)
                                .foregroundStyle(Theme.textFaint)
                                .padding(.horizontal, 2)
                        }
                    } else if mission.phase == .approve {
                        ApproveCard(board: board, mission: mission, hidesPlanLink: true,
                                    clawSpaceName: MissionClawSpace.name,
                                    onDispatch: { crate, source in
                                        dispatcher.dispatch(crate, from: source, reduceMotion: reduceMotion)
                                    },
                                    send: sendToMission)
                    } else if mission.phase == .build {
                        BuildCard(board: board, mission: mission, send: sendToMission)
                    } else if mission.phase == .checks {
                        ChecksCard(board: board, mission: mission, send: sendToMission)
                    } else {
                        MissionCaughtUpCard(mission: mission, chat: chat, hasCanvas: missionCanvas != nil,
                                            requestCanvas: { sendToMission(Missions.canvasRequest(mission)) })
                    }
                }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            Rectangle().fill(Theme.hairline).frame(height: 1)

            // Collapsible Mission Mate Chat Drawer
            VStack(spacing: 0) {
                chatDrawerHeader
                if chatExpanded {
                    Rectangle().fill(Theme.hairline).frame(height: 1)
                    MateConversation(board: board, chat: chat, openCanvas: {},
                                     who: route.missionMate == nil ? "captain" : "mission mate",
                                     mateLink: route.missionMate,
                                     missionID: route.missionMate != nil ? mission.id : nil,
                                     compactCanvases: true)
                        .id(shownLink.threadID)
                        .frame(height: drawerMaxHeight)
                }
            }
            .background(Theme.column)
        }
        .background(Theme.column)
    }

    private var missionCanvas: MateCanvas? {
        mission.canvasID.flatMap { id in board.boardCanvases.first { $0.id == id } }
    }

    private func questionPosition(of q: MissionQuestion) -> Int {
        (mission.questions.firstIndex(where: { $0.id == q.id }) ?? 0) + 1
    }

    private var questionSwitcher: some View {
        HStack(spacing: 5) {
            Text("QUEUED DECISIONS")
                .dsFont(.micro)
                .tracking(0.5)
                .foregroundStyle(Theme.textFaint)
            ForEach(Array(mission.questions.enumerated()), id: \.element.id) { idx, q in
                let selected = activeQuestion?.id == q.id
                Button {
                    withAnimation(Theme.snappy) { activeQuestionID = q.id }
                } label: {
                    Text("D\(mission.nextDecisionNumber + idx)")
                        .dsFont(.mono, weight: .semibold)
                        .foregroundStyle(selected ? Theme.text : Theme.textDim)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm)
                            .fill(selected ? Theme.selectionFill : Theme.card))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm)
                            .strokeBorder(selected ? Theme.selectionBorder : Theme.hairline, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }
            Spacer(minLength: 0)
        }
    }

    private var chatDrawerHeader: some View {
        Button {
            withAnimation(Theme.snappy) { userChatExpanded = !chatExpanded }
        } label: {
            HStack(spacing: 7) {
                Image(systemName: "bubble.left.and.text.bubble.right")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                Text(route.missionMate == nil ? "Board captain chat" : "Mission mate chat")
                    .dsFont(.meta, weight: .semibold)
                    .foregroundStyle(Theme.text)
                if let preview = latestChatSummary {
                    Text("· \(preview)")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                Spacer(minLength: 4)
                HStack(spacing: 3) {
                    Text(chatExpanded ? "Hide" : "Expand")
                        .dsFont(.meta)
                    Image(systemName: chatExpanded ? "chevron.down" : "chevron.up")
                        .dsFont(.micro, weight: .bold)
                }
                .foregroundStyle(Theme.textDim)
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .background(Theme.card.opacity(0.5))
    }

    private var latestChatSummary: String? {
        for item in chat.items.reversed() {
            if case .message(_, let text, _, _) = item.kind {
                let clean = text.trimmingCharacters(in: .whitespacesAndNewlines)
                    .replacingOccurrences(of: "\\s+", with: " ", options: .regularExpression)
                if !clean.isEmpty { return clean }
            }
        }
        return nil
    }

    // MARK: 1–4 Keyboard shortcuts for active decision options

    private func installNumberKeyShortcuts() {
        removeNumberKeyShortcuts()
        let store = store
        let boardID = board.id
        let dispatcher = dispatcher
        let boardChat = boardChat
        keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [self] event in
            let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
            guard mods.isEmpty,
                  event.window?.isKeyWindow == true,
                  event.window?.attachedSheet == nil,
                  !(event.window?.firstResponder is NSTextView),
                  !(event.window?.firstResponder is NSTextField),
                  let chars = event.charactersIgnoringModifiers,
                  chars.count == 1,
                  let digit = Int(chars),
                  (1...4).contains(digit)
            else { return event }

            // Read live mission state from store so switching missions or answering D1 -> D2 never uses stale data.
            guard let liveBoard = store.board(boardID),
                  let selectedID = store.matePanel(for: boardID).missionID,
                  let liveMission = liveBoard.allMissions.first(where: { $0.id == selectedID }),
                  let q = (activeQuestionID.flatMap { id in liveMission.questions.first { $0.id == id } } ?? liveMission.questions.first),
                  q.options.indices.contains(digit - 1)
            else { return event }

            let chosen = q.options[digit - 1]
            let tag = "D\(liveMission.nextDecisionNumber)"
            let crate = MissionCrate(tag: tag, summary: MissionClawPlan.summary(from: chosen), kind: .decision)
            var made: MissionDecision?
            var updated = liveMission
            store.updateMissions(boardID: boardID) { list in
                guard let i = list.firstIndex(where: { $0.id == liveMission.id }) else { return }
                made = list[i].answer(q.id, with: chosen)
                updated = list[i]
            }
            if let made {
                let source = dispatcher.optionCenters[digit - 1]
                    ?? CGPoint(x: max(dispatcher.mateBayCenter.x, 520), y: 260)
                dispatcher.dispatch(crate, from: source, reduceMotion: reduceMotion)
                let message = Missions.answerMessage(updated, made)
                Task {
                    await MissionMates.send(message, missionID: liveMission.id, boardID: boardID, store: store) { fallbackText in
                        Task { _ = await boardChat.send(fallbackText, images: []) }
                    }
                }
            }
            return nil
        }
    }

    private func removeNumberKeyShortcuts() {
        if let monitor = keyMonitor {
            NSEvent.removeMonitor(monitor)
            keyMonitor = nil
        }
    }
}

// MARK: Header

private struct WorkbenchHeader: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    var mateLink: MateLink
    var chat: MateChat
    var note: String?
    var dispatcher: MissionClawDispatcher
    @Binding var sidebarVisible: Bool
    var close: () -> Void
    /// Sends to the board's captain: where Cancel mission's note goes for a mission without a mate of its own.
    var boardSend: (String) -> Void

    var body: some View {
        let targetRole: SessionRecycler.TargetRole = mission.mate?.threadID == mateLink.threadID
            ? .missionMate(mission.id) : .mate
        WorkspaceHeader {
            HStack(spacing: 8) {
                Button {
                    withAnimation(Theme.snappy) { sidebarVisible.toggle() }
                } label: {
                    Image(systemName: "sidebar.left")
                        .dsFont(.meta, weight: .semibold)
                }
                .buttonStyle(ActionButtonStyle(tier: .icon, isSelected: sidebarVisible))
                .help(sidebarVisible ? "Hide missions sidebar" : "Show missions sidebar")

                Text(mission.title)
                    .dsFont(.title)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .layoutPriority(1)

                PhaseStepper(current: mission.shownPhase)

                if let note {
                    Text(note)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                        .fixedSize()
                }
            }
        } trailing: {
            HStack(spacing: 6) {
                ObligationsPill(boardID: board.id)
                ContextPressurePill(boardID: board.id, targetRole: targetRole, mateLink: mateLink, chat: chat)
                MateBayPill(chat: chat, mission: mission, dispatcher: dispatcher)
                ShowOnBoardToggle(board: board, mission: mission, inFullView: true, compact: true)

                // ⌘-click mentions the board in the mission chat (the mission mate can then read its cards and canvases)
                // instead of going back to it.
                Button {
                    if NSEvent.modifierFlags.contains(.command) {
                        Navigator.mention(text: BoardMentions.reference(for: board), boardID: board.id, store: store)
                    } else {
                        close()
                    }
                } label: {
                    HStack(spacing: 4) {
                        Text("Board")
                        Text("⎋")
                            .dsFont(.micro, tabular: true)
                            .foregroundStyle(Theme.textFaint)
                    }
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .modifier(MateMentionHint(active: true, cornerRadius: DS.Radius.md))
                .keyboardShortcut(sidebarVisible ? nil : KeyboardShortcut(.escape, modifiers: []))
                .help("Back to the board (Esc). ⌘-click to mention the board in the chat")

                MissionActionsMenu(board: board, mission: mission, boardSend: boardSend)
            }
        }
    }
}

private struct PhaseStepper: View {
    var current: MissionPhase

    private var currentIndex: Int {
        MissionPhase.steps.firstIndex(of: current) ?? (current == .done ? MissionPhase.steps.count : 0)
    }

    var body: some View {
        HStack(spacing: 3) {
            ForEach(Array(MissionPhase.steps.enumerated()), id: \.element) { idx, step in
                let isDone = idx < currentIndex
                let isActive = idx == currentIndex
                HStack(spacing: 3) {
                    if isDone {
                        Image(systemName: "checkmark").dsFont(.micro, weight: .bold)
                    }
                    Text(step.label)
                }
                .dsFont(.micro, weight: isActive ? .semibold : .medium)
                .foregroundStyle(isActive ? Theme.text : (isDone ? Theme.green : Theme.textFaint))
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(
                    RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .fill(isActive ? Theme.selectionFill : (isDone ? Theme.green.opacity(0.11) : .clear))
                )
                .overlay(
                    RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .strokeBorder(isActive ? Theme.selectionBorder : .clear, lineWidth: 1)
                )
                if idx < MissionPhase.steps.count - 1 {
                    Image(systemName: "chevron.right")
                        .dsFont(.micro)
                        .foregroundStyle(Theme.textFaint.opacity(0.55))
                }
            }
        }
        .fixedSize()
    }
}

// MARK: Left Blueprint Pane

private struct MissionBlueprintPane: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.uiTextScale) private var textScale
    @AppStorage(Missions.maxParallelStagesKey) private var parallelStages = Missions.defaultMaxParallelStages
    var board: Board
    var mission: Mission
    var mateLink: MateLink
    var chat: MateChat
    var send: (String) -> Void
    @State private var inspectedDecision: MissionDecision?
    @State private var showAssumptions = false
    @State private var showMissionInfo = false

    private var canvas: MateCanvas? {
        mission.canvasID.flatMap { id in board.boardCanvases.first { $0.id == id } }
    }

    private func staleDiff(for stage: MissionStage) -> String? {
        let stageCard = stage.cardID.flatMap { store.card($0) }.flatMap { $0.pendingArchive ? nil : $0 }
        let prState = Missions.proofPRState(for: stage, card: stageCard, details: { agents.prs.details($0) })
        return stage.staleSHADiff(currentHeadSHA: prState.currentHeadSHA, prIsOpen: prState.prIsOpen)
    }

    private var staleProofStages: [(tag: String, stage: MissionStage, diff: String)] {
        guard mission.phase == .build else { return [] }
        return mission.stages.enumerated().compactMap { idx, st in
            guard let diff = staleDiff(for: st) else { return nil }
            return (Mission.stageTag(idx), st, diff)
        }
    }

    private var staleACDiffs: [String: String] {
        Missions.staleAcceptanceDiffs(
            for: mission,
            cardLookup: { store.card($0) },
            details: { agents.prs.details($0) }
        )
    }

    private var progressLabel: String {
        let p = store.summary(for: board.id).missionProgress[mission.id] ?? BoardSummary.MissionProgress(done: 0, total: 0)
        if p.total > 0 { return "\(p.done)/\(p.total) cards" }
        let decided = mission.decisions.count
        let total = decided + mission.questions.count
        if total > 0 { return "\(decided)/\(total) decided" }
        return mission.shownPhase.label
    }

    var body: some View {
        VStack(spacing: 0) {
            blueprintStrip
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if let canvas {
                MateCanvasSurface(board: board, preferredID: canvas.id, showsPicker: false)
                    .id(canvas.id)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                blueprintFallback
            }
        }
        .background(Theme.canvas)
    }

    private var blueprintStrip: some View {
        HStack(spacing: 8) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 5) {
                    ForEach(mission.decisions) { d in
                        decisionPill(d)
                    }
                    ForEach(Array(mission.questions.enumerated()), id: \.element.id) { idx, q in
                        HStack(spacing: 4) {
                            StatusDot(color: Theme.amber, size: 5)
                            Text("D\(mission.nextDecisionNumber + idx)")
                        }
                        .dsFont(.mono, weight: .semibold)
                        .foregroundStyle(Theme.amberText)
                        .padding(.horizontal, 6).padding(.vertical, 2)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.12 : 0.10)))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm)
                            .strokeBorder(Theme.amber.opacity(0.65), style: StrokeStyle(lineWidth: 0.9, dash: [3, 2])))
                        .help("Waiting on you: \(q.question)")
                    }
                    if mission.decisions.isEmpty && mission.questions.isEmpty {
                        Text("No decisions locked yet")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                    }
                    ForEach(staleProofStages, id: \.stage.id) { item in
                        StageProofBadge(stage: item.stage, tag: item.tag, staleDiff: "\(item.tag) · \(item.diff)")
                    }
                    if mission.isFrozen {
                        MissionDigestChip(mission: mission)
                    }
                    if let r = mission.review, mission.hasCompletedReviewForCurrentRevision || r.effectiveVerdict == .blocked {
                        let v = r.effectiveVerdict
                        let fillTint: Color = v == .pass ? Theme.green : v == .needsWork ? Theme.amber : Theme.red
                        let textTint: Color = v == .pass ? Theme.green : v == .needsWork ? Theme.amberText : Theme.redText
                        Text((r.isStructuredFiveLens ? "5-lens · " : "Review · ") + v.label)
                            .dsFont(.micro, tabular: true)
                            .foregroundStyle(textTint)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(fillTint.opacity(Theme.isDark ? 0.14 : 0.11)))
                            .help("Effective review verdict: \(v.label) — \(r.summary)")
                        if !r.allDisagreements.isEmpty {
                            Text("\(r.allDisagreements.count) disagreement\(r.allDisagreements.count == 1 ? "" : "s")")
                                .dsFont(.micro, tabular: true)
                                .foregroundStyle(Theme.amberText)
                                .padding(.horizontal, 6).padding(.vertical, 2)
                                .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11)))
                                .help(r.allDisagreements.joined(separator: "\n"))
                        }
                    } else if mission.isWaitingForMinionReview(hasMinion: board.minion != nil) {
                        Text("Awaiting 5-lens review")
                            .dsFont(.micro)
                            .foregroundStyle(Theme.amberText)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11)))
                            .help("Waiting for the minion to complete the 5-lens plan review for rev \(mission.planRevision ?? 1)")
                    }
                    if !mission.allAcceptance.isEmpty {
                        let staleDiffs = staleACDiffs
                        let active = mission.allAcceptance.filter { $0.status != .superseded }
                        let staleCount = active.filter { $0.status == .passing && staleDiffs[$0.id.uppercased()] != nil }.count
                        let freshPassing = active.filter { $0.status == .passing && staleDiffs[$0.id.uppercased()] == nil }.count
                        let allGreen = !active.isEmpty && freshPassing == active.count && staleCount == 0
                        let hasStale = staleCount > 0
                        let fg: Color = hasStale ? Theme.amberText : (allGreen ? Theme.green : Theme.textDim)
                        let bg: Color = hasStale ? Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11) : (allGreen ? Theme.green.opacity(0.13) : Theme.cardHover)
                        Text(hasStale ? "AC \(freshPassing)/\(active.count) · \(staleCount) stale" : "AC \(freshPassing)/\(active.count)")
                            .dsFont(.mono, weight: .semibold)
                            .foregroundStyle(fg)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(bg))
                            .help(hasStale
                                  ? "\(freshPassing) of \(active.count) active acceptance criteria verified at current HEAD; \(staleCount) stale after new PR commits"
                                  : "\(freshPassing) of \(active.count) active acceptance criteria passing")
                    }
                    if !mission.pendingAmendments.isEmpty {
                        Text("\(mission.pendingAmendments.count) amendment\(mission.pendingAmendments.count == 1 ? "" : "s")")
                            .dsFont(.micro, tabular: true)
                            .foregroundStyle(Theme.amberText)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11)))
                            .help("Pending plan amendment awaiting your approval in the right rail")
                    }
                    if Missions.hasParallelWaves(mission) {
                        let waveCount = Missions.waveGroups(of: mission).count
                        Text("\(waveCount) waves · parallel")
                            .dsFont(.mono, weight: .semibold)
                            .foregroundStyle(Theme.textDim)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
                            .help("Stages are grouped into \(waveCount) Waves (up to \(Missions.maxParallelStages(chosen: parallelStages)) non-overlapping stages in parallel)")
                    }
                    if !mission.agentDefaults.isEmpty {
                        Button { showAssumptions.toggle() } label: {
                            Text("\(mission.agentDefaults.count) assumed")
                                .dsFont(.micro, tabular: true)
                                .foregroundStyle(Theme.textDim)
                                .padding(.horizontal, 6).padding(.vertical, 2)
                                .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
                        }
                        .buttonStyle(.plain)
                        .popover(isPresented: $showAssumptions, arrowEdge: .bottom) {
                            VStack(alignment: .leading, spacing: 6) {
                                Text("ASSUMED BY MATE · NOT YET DECIDED")
                                    .dsFont(.micro)
                                    .tracking(0.5)
                                    .foregroundStyle(Theme.textFaint)
                                ForEach(mission.agentDefaults, id: \.self) { item in
                                    Text("•  \(item)")
                                        .dsFont(.body)
                                        .foregroundStyle(Theme.text)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                            }
                            .padding(12)
                            .frame(width: 320, alignment: .leading)
                        }
                    }
                }
            }

            Spacer(minLength: 4)

            Text(progressLabel)
                .dsFont(.mono)
                .foregroundStyle(Theme.textDim)
                .fixedSize()

            Button { showMissionInfo.toggle() } label: {
                Image(systemName: "slider.horizontal.3")
                    .dsFont(.meta)
            }
            .buttonStyle(ActionButtonStyle(tier: .icon))
            .help("Mission goal, autonomy, Linear sync, external thread, and blueprint refresh")
            .popover(isPresented: $showMissionInfo, arrowEdge: .bottom) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("MISSION DETAILS")
                        .dsFont(.micro)
                        .tracking(0.5)
                        .foregroundStyle(Theme.textFaint)
                    Text(mission.goal)
                        .dsFont(.body)
                        .foregroundStyle(Theme.text)
                        .fixedSize(horizontal: false, vertical: true)
                    Text(mission.autonomy.label + (mission.milestone.map { " · \($0)" } ?? "") + " · merging stays your call")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                    MissionLinearRow(board: board, mission: mission)
                    Rectangle().fill(Theme.hairline).frame(height: 1)
                    HStack(spacing: 8) {
                        Button {
                            showMissionInfo = false
                            send(Missions.canvasRequest(mission))
                        } label: {
                            Label(canvas == nil ? "Draw blueprint canvas" : "Refresh blueprint",
                                  systemImage: "arrow.triangle.2.circlepath")
                        }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))

                        if AgentOpener.canOpen(mate: mateLink, fallbackLink: chat.snapshot?.link) {
                            Button {
                                showMissionInfo = false
                                let fallback = chat.snapshot?.link
                                Task { @MainActor in _ = await AgentOpener.open(mate: mateLink, fallbackLink: fallback, store: store) }
                            } label: {
                                AgentOpenLabel(runtime: mateLink.effectiveRuntime)
                            }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                        }
                    }
                }
                .padding(12)
                .frame(width: 360, alignment: .leading)
            }
        }
        .padding(.horizontal, 12)
        .frame(minHeight: DS.BarHeight.telemetryStrip(scale: textScale))
        .background(Theme.column.opacity(0.65))
    }

    private func decisionPill(_ d: MissionDecision) -> some View {
        Button {
            inspectedDecision = d
        } label: {
            HStack(spacing: 3) {
                Text(d.tag)
                Image(systemName: "checkmark").dsFont(.micro, weight: .bold)
            }
            .dsFont(.mono, weight: .semibold)
            .foregroundStyle(Theme.green)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.green.opacity(0.12)))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.green.opacity(0.32), lineWidth: 0.75))
        }
        .buttonStyle(.plain)
        .help("\(d.tag): \(d.answer)")
        .popover(isPresented: Binding(
            get: { inspectedDecision?.id == d.id },
            set: { if !$0 { inspectedDecision = nil } }
        ), arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 6) {
                Text("\(d.tag) · LOCKED DECISION")
                    .dsFont(.micro)
                    .tracking(0.5)
                    .foregroundStyle(Theme.green)
                Text(d.question)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                    .fixedSize(horizontal: false, vertical: true)
                Text(d.answer)
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(Theme.text)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(12)
            .frame(width: 340, alignment: .leading)
        }
    }

    /// Clean structured overview when the mission doesn't have an HTML canvas yet.
    private var blueprintFallback: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                VStack(alignment: .leading, spacing: 5) {
                    Text("GOAL")
                        .dsFont(.micro)
                        .tracking(0.5)
                        .foregroundStyle(Theme.textFaint)
                    Text(mission.goal)
                        .dsFont(.title)
                        .foregroundStyle(Theme.text)
                        .textSelection(.enabled)
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))

                if !mission.decisions.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("LOCKED DECISIONS")
                            .dsFont(.micro)
                            .tracking(0.5)
                            .foregroundStyle(Theme.textFaint)
                        ForEach(mission.decisions) { d in
                            VStack(alignment: .leading, spacing: 3) {
                                HStack(spacing: 6) {
                                    Text(d.tag)
                                        .dsFont(.mono, weight: .semibold)
                                        .foregroundStyle(Theme.green)
                                    Text(d.question)
                                        .dsFont(.meta)
                                        .foregroundStyle(Theme.textDim)
                                        .lineLimit(1)
                                }
                                Text(d.answer)
                                    .dsFont(.body, weight: .medium)
                                    .foregroundStyle(Theme.text)
                                    .textSelection(.enabled)
                            }
                            .padding(10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
                            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
                        }
                    }
                }

                if let r = mission.review, mission.hasCompletedReviewForCurrentRevision || r.effectiveVerdict == .blocked {
                    MissionFiveLensReviewView(review: r, planRevision: mission.planRevision, missionID: mission.id)
                        .padding(12)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
                }

                if !mission.allScoping.isEmpty {
                    MissionScopingStrip(scoping: mission.allScoping)
                        .padding(12)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
                }

                if !mission.allAcceptance.isEmpty {
                    MissionAcceptanceChecklist(items: mission.allAcceptance, staleDiffsByACID: staleACDiffs)
                        .padding(12)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
                }

                if !mission.stages.isEmpty {
                    let groups = Missions.waveGroups(of: mission)
                    let showDAG = Missions.hasDAGMetadata(mission)
                    let showParallel = Missions.hasParallelWaves(mission)
                    VStack(alignment: .leading, spacing: showParallel ? 10 : 6) {
                        Text(showParallel ? "STAGES · \(groups.count) WAVES" : "STAGES")
                            .dsFont(.micro)
                            .tracking(0.5)
                            .foregroundStyle(Theme.textFaint)
                        ForEach(groups, id: \.wave) { group in
                            VStack(alignment: .leading, spacing: 6) {
                                if showParallel {
                                    StageWaveHeader(wave: group.wave, stageCount: group.indices.count)
                                }
                                ForEach(group.indices, id: \.self) { idx in
                                    let st = mission.stages[idx]
                                    let deps = Missions.dependencyTags(of: idx, in: mission)
                                    VStack(alignment: .leading, spacing: 4) {
                                        HStack(spacing: 8) {
                                            if showDAG { StageWavePill(wave: group.wave) }
                                            Text(Mission.stageTag(idx))
                                                .dsFont(.mono, weight: .semibold)
                                                .foregroundStyle(Theme.textDim)
                                                .frame(width: 24, alignment: .leading)
                                            Text(st.title)
                                                .dsFont(.body)
                                                .foregroundStyle(Theme.text)
                                            Spacer(minLength: 4)
                                            if let size = st.size, !size.isEmpty {
                                                StageSizeChip(size: size)
                                            }
                                            if let diff = staleDiff(for: st) {
                                                StageProofBadge(stage: st, tag: Mission.stageTag(idx), staleDiff: diff)
                                            }
                                        }
                                        if !deps.isEmpty || !(st.writeScopes ?? []).isEmpty {
                                            StageDAGChips(deps: deps, writeScopes: st.writeScopes)
                                                .padding(.leading, showDAG ? 58 : 32)
                                        }
                                    }
                                    .padding(.horizontal, 10).padding(.vertical, 7)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
                                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
                                }
                            }
                        }
                    }
                }

                VStack(alignment: .leading, spacing: 8) {
                    Text("No visual blueprint canvas yet")
                        .dsFont(.body, weight: .semibold)
                        .foregroundStyle(Theme.text)
                    Text("Ask the mission mate to publish a live HTML diagram of the system boundary, decisions, and stages here.")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                    Button {
                        send(Missions.canvasRequest(mission))
                    } label: {
                        Label("Draw Blueprint Canvas", systemImage: "rectangle.badge.plus")
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card.opacity(0.6)))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg)
                    .strokeBorder(Theme.hairlineStrong, style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
            }
            .padding(18)
        }
    }
}

// MARK: Caught-up state in right rail

private struct MissionCaughtUpCard: View {
    var mission: Mission
    var chat: MateChat
    var hasCanvas: Bool
    var requestCanvas: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                AgentClaw(working: chat.isActive, color: chat.isActive ? Theme.working : Theme.green, size: 15)
                Text(chat.isActive ? "Mate is updating the plan…" : "All caught up on decisions")
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(Theme.text)
            }
            Text(chat.isActive
                 ? "The mission mate is incorporating your locked decisions and preparing the next question or blueprint update."
                 : "No open decisions right now. Use the chat below to steer the mate or add constraints.")
                .dsFont(.meta)
                .foregroundStyle(Theme.textDim)
                .fixedSize(horizontal: false, vertical: true)
            if !hasCanvas {
                Button("Draw blueprint canvas", action: requestCanvas)
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
    }
}

// MARK: Resizable split divider

struct WorkbenchDivider: View {
    var currentWidth: CGFloat
    var totalWidth: CGFloat
    @Binding var liveWidth: CGFloat?
    @Binding var dragStartWidth: CGFloat?
    var commit: (CGFloat) -> Void
    @State private var hovering = false
    @State private var cursorPushed = false

    var body: some View {
        Rectangle()
            .fill(hovering || dragStartWidth != nil ? Theme.selectionBorder : Theme.hairlineStrong)
            .frame(width: 1)
            .overlay {
                Color.clear
                    .frame(width: 9)
                    .contentShape(Rectangle())
                    .onHover { inside in
                        hovering = inside
                        syncCursor()
                    }
                    .onDisappear {
                        hovering = false
                        dragStartWidth = nil
                        syncCursor()
                    }
                    .gesture(
                        DragGesture(minimumDistance: 1, coordinateSpace: .global)
                            .onChanged { value in
                                let start = dragStartWidth ?? currentWidth
                                if dragStartWidth == nil { dragStartWidth = start; syncCursor() }
                                let proposed = start - value.translation.width
                                let maxRail = max(330, min(560, totalWidth * 0.48))
                                liveWidth = min(max(proposed, 330), maxRail)
                            }
                            .onEnded { _ in
                                if let w = liveWidth { commit(w) }
                                liveWidth = nil
                                dragStartWidth = nil
                                syncCursor()
                            }
                    )
            }
    }

    private func syncCursor() {
        let want = hovering || dragStartWidth != nil
        if want && !cursorPushed { NSCursor.resizeLeftRight.push(); cursorPushed = true }
        else if !want && cursorPushed { NSCursor.pop(); cursorPushed = false }
    }
}
