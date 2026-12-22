import SwiftUI

/// The row of tabs above the mate chat: the board's chat, each open mission, and, at the end, Crew (the board's
/// message board). Each mission's tab shows its own mate's chat once it has one (`MissionMates.chatRoute`); a mission
/// from before mission mates is handed to its own mate the first time its tab opens. See docs/missions.md.
struct MissionTabs: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var selected: UUID?
    /// The Crew section is open (no conversation tab is selected then).
    var matesOpen = false
    var select: (UUID?) -> Void
    var openMates: () -> Void = {}
    /// Sends to the board's captain: where Cancel mission's note goes when the mission has no mate of its own.
    var boardSend: (String) -> Void = { _ in }

    var body: some View {
        let missions = board.allMissions.filter { $0.isOpen && $0.phase != .proposed }
        let posts = board.mateMessages?.count ?? 0
        if !missions.isEmpty || posts > 0 {
            HStack(spacing: 0) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        chip("Board", color: nil, badge: nil, isSelected: selected == nil && !matesOpen, mission: nil) { select(nil) }
                        let progressByMission = store.summary(for: board.id).missionProgress
                        ForEach(missions) { m in
                            let p = progressByMission[m.id] ?? BoardSummary.MissionProgress(done: 0, total: 0)
                            chip(m.title, color: m.questions.isEmpty ? Theme.green : Theme.amber,
                                 badge: m.questions.isEmpty ? (p.total > 0 ? "\(p.done)/\(p.total)" : nil) : "asks",
                                 isSelected: selected == m.id && !matesOpen, mission: m.id) { select(m.id) }
                            .modifier(CancelMissionContextMenu(board: board, mission: m, boardSend: boardSend))
                        }
                    }
                    .padding(.leading, 12).padding(.trailing, 6).padding(.vertical, 6)
                }
                Rectangle().fill(Theme.hairline).frame(width: 1, height: 16)
                matesChip(count: posts).padding(.horizontal, 8)
            }
            Rectangle().fill(Theme.hairline).frame(height: 1)
        }
    }

    private func matesChip(count: Int) -> some View {
        Button(action: openMates) {
            HStack(spacing: 4) {
                Image(systemName: "bubble.left.and.bubble.right").dsFont(.micro)
                Text("Crew")
                if count > 0 {
                    Text("\(count)").dsFont(.micro, tabular: true).foregroundStyle(Theme.textFaint)
                }
            }
            .dsFont(.meta, weight: matesOpen ? .semibold : .medium)
            .foregroundStyle(matesOpen ? Theme.text : Theme.textDim)
            .padding(.horizontal, 8).padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(matesOpen ? Theme.selectionFill : Color.clear))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(matesOpen ? Theme.selectionBorder : Color.clear, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .fixedSize()
        .help("The message board: what the mission mates and the board's captain tell each other. You can write to any of them.")
    }

    /// ⌘-click on a mission's tab mentions it in the chat instead of switching to it.
    private func chip(_ title: String, color: Color?, badge: String?, isSelected: Bool, mission: UUID?,
                      action: @escaping () -> Void) -> some View {
        Button {
            if let mission, NSEvent.modifierFlags.contains(.command) {
                Navigator.mention(missionID: mission, boardID: board.id, store: store)
            } else {
                action()
            }
        } label: {
            HStack(spacing: 5) {
                if let color { StatusDot(color: color, size: 6) }
                Text(title).lineLimit(1)
                if let badge {
                    Text(badge).dsFont(.micro, tabular: true)
                        .foregroundStyle(badge == "asks" ? Theme.amberText : Theme.textDim)
                }
            }
            .dsFont(.meta, weight: isSelected ? .semibold : .medium)
            .foregroundStyle(isSelected ? Theme.text : Theme.textDim)
            .padding(.horizontal, 9).padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(isSelected ? Theme.selectionFill : Color.clear))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(isSelected ? Theme.selectionBorder : Color.clear, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .help(mission == nil ? "" : "⌘-click to mention this mission in the chat")
    }
}

/// The cards above the chat. On the Board tab: the mate's proposals. On a mission's tab: its one-line header (pinned)
/// and, unfolded, its overview, phase card and decisions in a scroll capped at `maxBodyHeight`, so the chat below keeps
/// most of the panel.
struct MissionTray: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission?
    /// Which conversation the chat below shows; its note ("handing off…") goes in the header.
    var route: MissionMates.ChatRoute = .board
    /// In the Shipping Yard "Show on board" goes back to the board.
    var inFullView = false
    /// The most the scrolling part may take (about a third of the panel).
    var maxBodyHeight: CGFloat = 300
    /// Switches the chat to a mission's tab (from a decision card on the Board tab).
    var openMission: (UUID) -> Void = { _ in }
    var send: (String) -> Void

    var body: some View {
        if let mission, mission.phase != .proposed {
            let folded = store.matePanel(for: board.id).missionCollapsed
            let send = missionSend(mission)
            VStack(spacing: 0) {
                MissionHeader(board: board, mission: mission, inFullView: inFullView, note: route.note, send: send)
                    .padding(.horizontal, 12).padding(.vertical, 7)
                if !folded {
                    ScrollView {
                        VStack(spacing: 8) {
                            MissionOverview(board: board, mission: mission)
                            if mission.phase == .approve { ApproveCard(board: board, mission: mission, send: send) }
                            if mission.phase == .build { BuildCard(board: board, mission: mission, send: send) }
                            if mission.phase == .checks { ChecksCard(board: board, mission: mission, send: send) }
                            ForEach(mission.questions) { q in
                                DecisionCard(board: board, mission: mission, question: q, send: send)
                            }
                        }
                        .padding(.horizontal, 12).padding(.bottom, 10)
                    }
                    .frame(maxHeight: maxBodyHeight)
                    .fixedSize(horizontal: false, vertical: true)
                }
                Rectangle().fill(Theme.hairline).frame(height: 1)
            }
        } else if mission == nil {
            // The Board tab: the mate's proposals, and every mission's waiting decision. The user is asked where they
            // are looking; the answer still goes to the mission's own mate.
            let proposals = board.allMissions.filter { $0.phase == .proposed }
            let asks = Missions.waitingAsks(on: board)
            let continues = Missions.continueAsks(on: board, cards: store.cards(in: board.id))
            if !proposals.isEmpty || !asks.isEmpty || !continues.isEmpty {
                ScrollView {
                    VStack(spacing: 8) {
                        ForEach(asks) { a in
                            let id = a.mission.id
                            DecisionCard(board: board, mission: a.mission, question: a.question,
                                         queueBadge: a.waiting > 1 ? "1 of \(a.waiting)" : nil,
                                         openMission: { openMission(id) }, send: missionSend(a.mission))
                        }
                        ForEach(continues) { c in
                            let id = c.mission.id
                            ContinueAskCard(board: board, ask: c, openMission: { openMission(id) }, send: missionSend(c.mission))
                        }
                        ForEach(proposals) { m in ProposalCard(board: board, mission: m, send: send) }
                    }
                    .padding(12)
                }
                .frame(maxHeight: maxBodyHeight)
                .fixedSize(horizontal: false, vertical: true)
                Rectangle().fill(Theme.hairline).frame(height: 1)
            }
        }
    }

    /// What the selected mission's cards send goes to the mission's own mate, else to the board's captain (`send`).
    private func missionSend(_ m: Mission) -> (String) -> Void {
        let boardSend = send, boardID = board.id, store = store, missionID = m.id
        return { text in
            Task { await MissionMates.send(text, missionID: missionID, boardID: boardID, store: store, fallback: { boardSend($0) }) }
        }
    }
}

/// Opens the mission's workbench in the Shipping Yard (live blueprint canvas + decision deck side-by-side).
/// Falls back to the docked Canvas tab when the board has no mate.
@MainActor
private func openMissionWorkbench(missionID: UUID, canvasID: String?, boardID: UUID, hasMate: Bool, store: AppStore) {
    withAnimation(Theme.snappy) {
        store.updateMatePanel(for: boardID) { state in
            if let canvasID { state.canvasID = canvasID }
            if hasMate {
                state.select(missionID: missionID)
                state.tab = .chat
                state.isOpen = true
                state.fullView = true
            } else if canvasID != nil {
                state.tab = .canvas
                state.isOpen = true
            }
        }
    }
}

/// "Start planning a mission?": nothing exists until the user says so.
private struct ProposalCard: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    var send: (String) -> Void
    @State private var autonomy: MissionAutonomy

    init(board: Board, mission: Mission, send: @escaping (String) -> Void) {
        self.board = board; self.mission = mission; self.send = send
        _autonomy = State(initialValue: mission.autonomy)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Start planning a mission?").dsFont(.title).foregroundStyle(Theme.text)
            label("GOAL"); Text(mission.goal).dsFont(.body, weight: .medium).foregroundStyle(Theme.text)
            if let ms = mission.milestone { label("LINEAR"); Text(ms).dsFont(.body).foregroundStyle(Theme.textDim) }
            label("HOW IT RUNS")
            VStack(alignment: .leading, spacing: 3) {
                step("1", "Plan", "I ask you one decision at a time. No cards yet.")
                step("2", "Approve", "You approve the plan; then the cards appear.")
                step("3", "Build", "One PR per card, each proven first.")
                step("4", "Closing checks", "Performance and bug sweeps must pass.")
            }
            label("AUTONOMY")
            Picker("", selection: $autonomy) {
                ForEach(MissionAutonomy.allCases, id: \.self) { Text($0.label).tag($0) }
            }
            .labelsHidden().pickerStyle(.segmented)
            Text("Merging is always your call, whichever you pick.").dsFont(.meta).foregroundStyle(Theme.textDim)
            HStack(spacing: 8) {
                Button("Start planning") { start() }.buttonStyle(ActionButtonStyle(tier: .primary))
                Button("Not now") { decline() }.buttonStyle(ActionButtonStyle(tier: .secondary))
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
    }

    private func label(_ t: String) -> some View {
        Text(t).dsFont(.micro).tracking(0.5).foregroundStyle(Theme.textFaint)
    }

    private func step(_ n: String, _ title: String, _ detail: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(n).dsFont(.mono, weight: .semibold).foregroundStyle(Theme.textDim).frame(width: 12)
            Text(title).dsFont(.body, weight: .medium).foregroundStyle(Theme.text)
            Text(detail).dsFont(.meta).foregroundStyle(Theme.textDim)
        }
    }

    /// The mission gets its own mate, which is told the user started it (the board's captain is, if it can't start).
    private func start() {
        let boardSend = send, boardID = board.id, missionID = mission.id, autonomy = autonomy, store = store
        Task {
            await MissionMates.startPlanning(boardID: boardID, missionID: missionID, store: store, autonomy: autonomy,
                                             fallback: { boardSend($0) })
        }
    }

    private func decline() {
        store.updateMissions(boardID: board.id) { list in
            guard let i = list.firstIndex(where: { $0.id == mission.id }), list[i].phase == .proposed else { return }
            list[i].phase = .cancelled
            list[i].updatedAt = .now
        }
        send(Missions.declinedMessage(mission))
    }
}

/// The selected mission, pinned in one line: fold chevron, phase, title, progress, a "needs you" badge, the note while
/// it is still on the board's captain, and "Open plan" (its canvas). Folding hides everything below the line.
private struct MissionHeader: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    var inFullView = false
    /// "handing off…" or "with board captain" while the mission has no mate of its own.
    var note: String?
    var send: (String) -> Void

    var body: some View {
        let cards = store.cards(in: board.id)
        let progress = Missions.progress(of: mission, cards: cards, board: board)
        let folded = store.matePanel(for: board.id).missionCollapsed
        HStack(spacing: 7) {
            Button { setFolded(!folded) } label: {
                HStack(spacing: 7) {
                    Image(systemName: folded ? "chevron.right" : "chevron.down")
                        .dsFont(.micro, weight: .bold).foregroundStyle(Theme.textFaint).frame(width: 10)
                    Text(mission.shownPhase.label).dsFont(.micro)
                        .foregroundStyle(Theme.text)
                        .padding(.horizontal, 6).padding(.vertical, 1.5)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.selectionFill))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.selectionBorder, lineWidth: 1))
                        .fixedSize()
                    Text(mission.title).dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
                        .lineLimit(1).truncationMode(.tail).layoutPriority(1)
                    if progress.total > 0 {
                        Text("\(progress.done)/\(progress.total)").dsFont(.mono)
                            .foregroundStyle(Theme.textDim)
                            .fixedSize()
                            .help("\(progress.done) of \(progress.total) cards done")
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(folded ? "Show the mission" : "Fold the mission away")
            if !mission.questions.isEmpty {
                Button { setFolded(false) } label: {
                    Text(mission.questions.count == 1 ? "needs you" : "\(mission.questions.count) need you")
                        .dsFont(.micro, tabular: true).foregroundStyle(Theme.amberText)
                        .padding(.horizontal, 6).padding(.vertical, 1.5)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11)))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.amber.opacity(0.32), lineWidth: 0.75))
                }
                .buttonStyle(.plain).fixedSize()
                .help("The mate is waiting on a decision from you")
            }
            if let note {
                Text(note).dsFont(.micro).foregroundStyle(Theme.textFaint).lineLimit(1).truncationMode(.tail).layoutPriority(-1)
                    .help(note == "handing off…"
                          ? "This mission is getting its own mate, briefed from its plan and decisions. Until then the board's captain has it."
                          : "This mission has no mate of its own yet, so the board's captain runs it. Opening its tab again tries in a few minutes.")
            }
            Spacer(minLength: 4)
            if folded { foldedAction(cards: cards).fixedSize() }
            planButton.fixedSize()
            ShowOnBoardToggle(board: board, mission: mission, inFullView: inFullView, compact: true)
            // `send` already goes to the mission's own mate, else to the board's captain.
            MissionActionsMenu(board: board, mission: mission, boardSend: send)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func setFolded(_ folded: Bool) {
        withAnimation(Theme.snappy) { store.updateMatePanel(for: board.id) { $0.missionCollapsed = folded } }
    }

    private var canvas: MateCanvas? {
        mission.canvasID.flatMap { id in board.boardCanvases.first { $0.id == id } }
    }

    /// "Workbench" / "Open plan": opens the split-view Mission Workbench (blueprint + decisions side-by-side),
    /// or asks the mate to draw a canvas when none exists yet.
    @ViewBuilder private var planButton: some View {
        if let canvas {
            Button {
                openMissionWorkbench(missionID: mission.id, canvasID: canvas.id, boardID: board.id,
                                     hasMate: board.mate != nil, store: store)
            } label: {
                Label("Workbench", systemImage: "rectangle.split.2x1")
                    .labelStyle(CompactLabelStyle(iconOnly: false))
            }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
            .help("Open its workbench in the Shipping Yard: \"\(canvas.title)\" and decisions side by side")
        } else {
            Button { send(Missions.canvasRequest(mission)) } label: {
                Label("Make plan canvas", systemImage: "rectangle.badge.plus")
                    .labelStyle(CompactLabelStyle(iconOnly: true))
            }
            .buttonStyle(ActionButtonStyle(tier: .icon))
            .help("Ask the mate to draw this mission's plan on a canvas")
        }
    }

    /// Folded, the one thing the mission needs from the user stays in reach (strictly one primary CTA).
    @ViewBuilder private func foldedAction(cards: [Card]) -> some View {
        if mission.phase == .approve {
            Button("Review plan") { setFolded(false) }
                .buttonStyle(ActionButtonStyle(tier: .primary))
        } else if mission.phase == .build, !mission.isReplanning,
                  let cw = Missions.continuableWave(mission, cards: cards, board: board), cw.needsContinue {
            Button(cw.isMultiStage ? "Continue W\(cw.wave)" : "Continue \(Mission.stageTag(cw.primaryStageIndex))") {
                if let message = store.continueMission(mission.id, boardID: board.id) { send(message) }
            }
            .buttonStyle(ActionButtonStyle(tier: .primary))
        }
    }
}

/// The unfolded mission's first lines: its goal and a Details disclosure (decisions, assumptions, how it runs, Linear).
private struct MissionOverview: View {
    var board: Board
    var mission: Mission
    @State private var showDetails = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(mission.goal).dsFont(.meta).foregroundStyle(Theme.textDim).lineLimit(2)
                .help(mission.goal)
            Button { withAnimation(Theme.snappy) { showDetails.toggle() } } label: {
                Label(detailsLabel, systemImage: showDetails ? "chevron.down" : "chevron.right")
                    .dsFont(.meta)
            }
            .buttonStyle(.plain).foregroundStyle(Theme.textFaint)
            if showDetails { details }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var detailsLabel: String {
        var parts = ["Details"]
        if !mission.decisions.isEmpty { parts.append("\(mission.decisions.count) decision\(mission.decisions.count == 1 ? "" : "s")") }
        if !mission.agentDefaults.isEmpty { parts.append("\(mission.agentDefaults.count) assumed") }
        return parts.joined(separator: " · ")
    }

    private var details: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(mission.autonomy.label + (mission.milestone.map { " · \($0)" } ?? "") + " · merging stays your call")
                .dsFont(.meta).foregroundStyle(Theme.textFaint)
            MissionLinearRow(board: board, mission: mission)
            ForEach(mission.decisions) { d in
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(d.tag).dsFont(.mono, weight: .semibold).foregroundStyle(Theme.green)
                    Text(d.answer).dsFont(.body).foregroundStyle(Theme.text)
                }
                .help(d.question)
            }
            if !mission.agentDefaults.isEmpty {
                Text("ASSUMED, NOT DECIDED").dsFont(.micro).tracking(0.5).foregroundStyle(Theme.textFaint)
                    .padding(.top, 2)
                ForEach(mission.agentDefaults, id: \.self) { d in
                    Text("•  \(d)").dsFont(.meta).foregroundStyle(Theme.textDim)
                }
            }
        }
    }
}

/// Opt-in mirroring of the mission to a Linear milestone (docs/missions.md, "Linear"). Nothing on a board without Linear.
struct MissionLinearRow: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission

    var body: some View {
        if let link = board.linear {
            if link.projectID == nil {
                Text("Pick a Linear project for this board to sync missions")
                    .dsFont(.meta).foregroundStyle(Theme.textFaint)
            } else {
                HStack(spacing: 8) {
                    Toggle("Sync to Linear", isOn: Binding(
                        get: { mission.syncToLinear },
                        set: { store.setMissionLinearSync(boardID: board.id, missionID: mission.id, on: $0) }))
                        .toggleStyle(.switch).controlSize(.mini)
                        .dsFont(.meta).foregroundStyle(Theme.textDim)
                        .help("Mirror this mission's title and goal to a milestone in the board's Linear project, with its cards' issues in it. Phase, stages and checks stay in Clawban.")
                    status
                    Spacer(minLength: 0)
                }
            }
        }
    }

    @ViewBuilder private var status: some View {
        if mission.syncToLinear, let ml = mission.linear {
            if let s = ml.url, URL(string: s) != nil {
                Button { LinearOpener.open(url: s) } label: {
                    Text("Linear milestone: \(ml.pushedName) ↗").dsFont(.meta).foregroundStyle(Theme.accent)
                }
                .buttonStyle(.plain).help("Open the project in Linear")
            } else {
                Text("Linear milestone: \(ml.pushedName)").dsFont(.meta).foregroundStyle(Theme.textDim)
            }
        } else if mission.syncToLinear {
            Text("Not synced yet").dsFont(.meta).foregroundStyle(Theme.textFaint)
                .help("The milestone is made once the mission reaches Build")
        } else {
            Text(mission.linearNote ?? "Sync is off").dsFont(.meta)
                .foregroundStyle(mission.linearNote == nil ? Theme.textFaint : Theme.amberText)
                .lineLimit(2)
        }
    }
}

/// Cancels `missionID` (`AppStore.cancelMission`) and tells its mate, or the board's captain when it has none
/// (`boardSend`), what happened. Returns false when the mission wasn't open any more.
@MainActor
@discardableResult
func cancelMission(_ missionID: UUID, board: Board, deleteUnstarted: Bool, store: AppStore,
                   boardSend: @escaping (String) -> Void) -> Bool {
    guard let before = store.board(board.id)?.allMissions.first(where: { $0.id == missionID }),
          let live = store.board(board.id) else { return false }
    let preview = Missions.cancelPreview(before, cards: store.cards(in: board.id), board: live)
    guard store.cancelMission(missionID, boardID: board.id, deleteUnstartedCards: deleteUnstarted) != nil else { return false }
    let message = Missions.cancelledMessage(before, deletedCards: deleteUnstarted ? preview.unstartedIDs.count : 0,
                                            keptCards: preview.runningTitles)
    let boardID = board.id
    Task {
        await MissionMates.send(message, missionID: missionID, boardID: boardID, store: store, fallback: { boardSend($0) })
    }
    // Its tab is gone: the chat that showed it goes back to the Board tab. (The board filter is already dropped.)
    withAnimation(Theme.snappy) {
        store.updateMatePanel(for: boardID) { if $0.missionID == missionID { $0.select(missionID: nil) } }
    }
    return true
}

/// The mission's "…" menu, for every open phase past Proposed (which has Not now): in the docked panel's mission
/// header and in the Shipping Yard's workbench header. Holds Cancel mission… and its confirmation.
struct MissionActionsMenu: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    /// Sends to the board's captain, for a mission without a mate of its own.
    var boardSend: (String) -> Void
    @State private var confirmCancel = false

    var body: some View {
        Menu {
            Button("Cancel mission…", role: .destructive) { confirmCancel = true }
        } label: {
            Image(systemName: "ellipsis")
                .dsFont(.meta, weight: .bold)
                .foregroundStyle(Theme.textDim)
                .frame(width: 24, height: 22)
                .background(Theme.ink.opacity(0.05), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                .contentShape(Rectangle())
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .help("More: cancel mission…")
        .accessibilityLabel("Mission actions")
        .modifier(CancelMissionConfirmation(board: board, mission: mission, isPresented: $confirmCancel, boardSend: boardSend))
    }
}

/// Cancel mission… in the context menu of a mission's tab (docked panel) or row (Shipping Yard).
struct CancelMissionContextMenu: ViewModifier {
    var board: Board
    var mission: Mission
    var boardSend: (String) -> Void
    @State private var confirmCancel = false

    func body(content: Content) -> some View {
        content
            .contextMenu { Button("Cancel mission…", role: .destructive) { confirmCancel = true } }
            .modifier(CancelMissionConfirmation(board: board, mission: mission, isPresented: $confirmCancel, boardSend: boardSend))
    }
}

/// Presents `CancelMissionSheet` and cancels on confirm.
private struct CancelMissionConfirmation: ViewModifier {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    @Binding var isPresented: Bool
    var boardSend: (String) -> Void

    func body(content: Content) -> some View {
        content.sheet(isPresented: $isPresented) {
            CancelMissionSheet(board: board, mission: mission) { deleteUnstarted in
                cancelMission(mission.id, board: board, deleteUnstarted: deleteUnstarted, store: store, boardSend: boardSend)
            }
        }
    }
}

/// The confirmation for Cancel mission…: what cancelling does, the agents and PRs it leaves alone, and whether to
/// delete the cards nothing was started on (on by default).
struct CancelMissionSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var board: Board
    var mission: Mission
    var confirm: (_ deleteUnstarted: Bool) -> Void
    @State private var deleteUnstarted = true

    var body: some View {
        let preview = Missions.cancelPreview(mission, cards: store.cards(in: board.id), board: board)
        let unstarted = preview.unstartedIDs.count
        SheetChrome(
            title: "Cancel \"\(mission.title)\"?",
            cancelTitle: "Keep mission",
            cancelShortcut: .cancelAction,
            onCancel: { dismiss() },
            primaryTitle: "Cancel mission",
            primaryTint: Theme.red,
            onPrimary: {
                confirm(unstarted > 0 && deleteUnstarted)
                dismiss()
            }
        ) {
            VStack(alignment: .leading, spacing: 10) {
                Text("The mission closes and its tab goes away. Its cards stay on the board, no longer part of a mission, "
                     + "and its mate is told to stop.")
                    .dsFont(.body).foregroundStyle(Theme.text)
                    .fixedSize(horizontal: false, vertical: true)
                if preview.runningAgents > 0 || preview.openPRs > 0 {
                    Label(leftAlone(preview), systemImage: "exclamationmark.triangle.fill")
                        .dsFont(.meta).foregroundStyle(Theme.amberText)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if unstarted > 0 {
                    VStack(alignment: .leading, spacing: 3) {
                        Toggle("Delete \(unstarted) unstarted card\(unstarted == 1 ? "" : "s")", isOn: $deleteUnstarted)
                            .toggleStyle(.checkbox)
                            .dsFont(.body)
                        Text("Cards no agent has worked on. Cards with an agent, a branch or a PR, hands-off cards and "
                             + "Done cards are never deleted."
                             + (preview.unstartedLinear > 0 ? " Deleting archives their Linear issues." : ""))
                            .dsFont(.meta).foregroundStyle(Theme.textDim)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.leading, 20)
                    }
                }
            }
            .padding(16)
        }
        .frame(width: 440)
    }

    private func leftAlone(_ p: Missions.CancelPreview) -> String {
        var parts: [String] = []
        if p.runningAgents > 0 { parts.append("\(p.runningAgents) agent\(p.runningAgents == 1 ? " is" : "s are") running") }
        if p.openPRs > 0 { parts.append("\(p.openPRs) PR\(p.openPRs == 1 ? " is" : "s are") open") }
        let them = p.runningAgents + p.openPRs == 1 ? "it" : "them"
        let verb = p.runningAgents == 0 ? "close" : p.openPRs == 0 ? "stop" : "stop or close"
        return parts.joined(separator: " and ") + " on its cards. Cancelling leaves \(them) alone; \(verb) \(them) yourself."
    }
}

/// "Show on board": filters the board to the mission's cards, or stops. In the Shipping Yard it also goes back to the
/// board, to show them.
struct ShowOnBoardToggle: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    var inFullView: Bool
    /// Icon only, for the mission's one-line header.
    var compact = false

    var body: some View {
        let on = store.matePanel(for: board.id).filterMissionID == mission.id
        Button {
            withAnimation(Theme.snappy) {
                store.updateMatePanel(for: board.id) { state in
                    if inFullView {
                        state.filterMissionID = mission.id
                        state.fullView = false
                    } else {
                        state.filterMissionID = on ? nil : mission.id
                    }
                }
            }
        } label: {
            Label(on && !inFullView ? "Showing on board" : "Show on board",
                  systemImage: on ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease.circle")
                .labelStyle(CompactLabelStyle(iconOnly: compact))
        }
        .buttonStyle(ActionButtonStyle(tier: compact ? .icon : .secondary, tint: on ? Theme.green : nil))
        .help(inFullView ? "Back to the board, showing only this mission's cards"
              : on ? "The board shows only this mission's cards. Click to show them all." : "Show only this mission's cards on the board")
    }
}

/// A paused mission's next Wave, waiting on the user's Continue: asked on the Board tab where the user is looking, so
/// the mate never has to say "I'd press Continue". Pressing it authorizes the entire Wave and tells the mission's mate.
struct ContinueAskCard: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    var ask: Missions.ContinueAsk
    var openMission: () -> Void
    var send: (String) -> Void

    var body: some View {
        let m = ask.mission
        let targetTags = ask.stageIndices.map { Mission.stageTag($0) }.joined(separator: ", ")
        let prereqTags = ask.prerequisiteIndices.map { Mission.stageTag($0) }.joined(separator: ", ")
        let headlineTarget = ask.isMultiStage ? "Wave \(ask.wave) (\(targetTags))" : Mission.stageTag(ask.stageIndex)
        let prereqPrefix = prereqTags.isEmpty ? "The previous wave" : prereqTags
        let prereqVerb = ask.prerequisiteIndices.count > 1 ? "are" : "is"
        VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 6) {
                Image(systemName: "flag.fill").dsFont(.micro).foregroundStyle(Theme.amberText)
                Text(m.title).dsFont(.meta, weight: .semibold).foregroundStyle(Theme.text).lineLimit(1)
                Text("is paused").dsFont(.meta).foregroundStyle(Theme.textDim)
                Spacer(minLength: 4)
                Button("Open mission", action: openMission)
                    .buttonStyle(.plain)
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
                    .help("Switch to the mission's own chat, to talk it through with its mate")
            }
            Text("\(prereqPrefix) \(prereqVerb) \(ask.previousMerged ? "merged" : "up for review"). Continue to \(headlineTarget)?")
                .dsFont(.title).foregroundStyle(Theme.text)
            VStack(alignment: .leading, spacing: 3) {
                ForEach(ask.stageIndices, id: \.self) { idx in
                    HStack(alignment: .firstTextBaseline, spacing: 5) {
                        if ask.isMultiStage {
                            StageWavePill(wave: ask.wave)
                        }
                        Text("\(Mission.stageTag(idx)): \(m.stages[idx].title)")
                            .dsFont(.body).foregroundStyle(Theme.textDim)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            if !ask.previousMerged && !prereqTags.isEmpty {
                Text("\(headlineTarget) depends on \(prereqTags), so dependent agents start once \(ask.prerequisiteIndices.count > 1 ? "those PRs merge" : "\(prereqTags)'s PR is merged"). Merging stays your call.")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Button(ask.isMultiStage ? "Continue to Wave \(ask.wave)" : "Continue to \(Mission.stageTag(ask.stageIndex))") {
                if let message = store.continueMission(m.id, boardID: board.id, startingCardIDs: agents.startingCardIDs) { send(message) }
            }
            .buttonStyle(ActionButtonStyle(tier: .primary))
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
    }
}

/// One decision the mate is waiting on: full-width stacked option rows (scannable, keyboard-numbered) or the user's
/// own words. Long background context folds cleanly behind a disclosure so options stay immediately reachable.
/// Answering numbers it (D1, D2, ...), optionally launches the workbench claw crate, and tells the mate.
struct DecisionCard: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    var question: MissionQuestion
    /// Optional "1 of 2" badge shown when several decisions are queued in the workbench.
    var queueBadge: String? = nil
    /// Set on the Board tab, where any mission's decision may show: the mission it's for, with a way to open it.
    var openMission: (() -> Void)? = nil
    /// Coordinate space used to capture the tapped option's center for the claw pick-up (nil outside Workbench).
    var clawSpaceName: String? = nil
    /// Reports each option row's center in `clawSpaceName` so keyboard 1–4 picks launch the claw from the exact button.
    var onOptionCenter: ((Int, CGPoint) -> Void)? = nil
    /// Called with the crate and pick-up center right before recording the answer.
    var onDispatch: ((MissionCrate, CGPoint?) -> Void)? = nil
    var send: (String) -> Void
    @State private var typed = ""
    @State private var showFullContext = false
    @State private var optionCenters: [Int: CGPoint] = [:]
    @State private var customRowCenter: CGPoint = .zero

    private var hasLongContext: Bool {
        (question.context?.count ?? 0) > MissionClawPlan.longContextThreshold
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            if let openMission { missionLine(openMission) }
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text("DECISION D\(mission.nextDecisionNumber)" + (question.blocks.map { " · blocks \($0)" } ?? ""))
                    .dsFont(.micro, weight: .bold).tracking(0.5).foregroundStyle(Theme.amberText)
                    .lineLimit(2)
                Spacer(minLength: 4)
                if let queueBadge {
                    Text(queueBadge)
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                        .fixedSize()
                }
            }
            Text(question.question)
                .dsFont(.title).foregroundStyle(Theme.text)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            if let c = question.context, !c.isEmpty {
                contextBlock(c)
            }
            if !question.options.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(question.options.enumerated()), id: \.offset) { idx, raw in
                        optionRow(index: idx, raw: raw)
                    }
                }
            }
            HStack(spacing: 6) {
                TextField("Or reply in your own words…", text: $typed)
                    .dsFont(.body)
                    .panelField()
                    .onSubmit { answer(typed, source: customRowCenter) }
                Button("Send") { answer(typed, source: customRowCenter) }
                    .buttonStyle(ActionButtonStyle(tier: .primary))
                    .disabled(typed.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            .background {
                if let space = clawSpaceName {
                    Color.clear.onGeometryChange(for: CGPoint.self) { proxy in
                        let f = proxy.frame(in: .named(space))
                        return CGPoint(x: f.midX, y: f.midY)
                    } action: { customRowCenter = $0 }
                }
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.amber.opacity(Theme.isDark ? 0.08 : 0.06)))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.amber.opacity(0.42), lineWidth: 1))
        .onChange(of: question.id) { _, _ in
            showFullContext = false
            typed = ""
            optionCenters = [:]
        }
    }

    /// "Mission <title> asks", and Open: on the Board tab the card says which mission it's for.
    private func missionLine(_ open: @escaping () -> Void) -> some View {
        HStack(spacing: 6) {
            Image(systemName: "flag.fill").dsFont(.micro).foregroundStyle(Theme.amberText)
            Text(mission.title).dsFont(.meta, weight: .semibold).foregroundStyle(Theme.text).lineLimit(1)
            Text("asks").dsFont(.meta).foregroundStyle(Theme.textDim)
            Spacer(minLength: 4)
            Button("Open mission", action: open)
                .buttonStyle(.plain)
                .dsFont(.meta).foregroundStyle(Theme.textDim)
                .help("Switch to the mission's own chat, to talk it through with its mate")
        }
    }

    @ViewBuilder
    private func contextBlock(_ context: String) -> some View {
        if hasLongContext {
            VStack(alignment: .leading, spacing: 4) {
                Button {
                    withAnimation(Theme.snappy) { showFullContext.toggle() }
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: showFullContext ? "chevron.down" : "chevron.right")
                            .dsFont(.micro, weight: .bold)
                        Text(showFullContext ? "Hide background" : "Why this matters & concrete example")
                    }
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                }
                .buttonStyle(.plain)
                if showFullContext {
                    Text(context)
                        .dsFont(.meta).foregroundStyle(Theme.textDim)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 9).padding(.vertical, 7)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(Theme.column.opacity(0.75)))
                        .overlay(alignment: .leading) {
                            Capsule().fill(Theme.amber.opacity(0.7)).frame(width: 2)
                                .padding(.vertical, 4)
                        }
                } else {
                    Text(context)
                        .dsFont(.meta).foregroundStyle(Theme.textFaint)
                        .lineLimit(2)
                        .truncationMode(.tail)
                }
            }
        } else {
            Text(context)
                .dsFont(.meta).foregroundStyle(Theme.textDim)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func optionRow(index: Int, raw: String) -> some View {
        let parsed = MissionClawPlan.parseOption(raw)
        return DecisionOptionButton(index: index, parsed: parsed, spaceName: clawSpaceName,
                                    onCenter: { pt in
                                        optionCenters[index] = pt
                                        onOptionCenter?(index, pt)
                                    }) {
            answer(raw, source: optionCenters[index])
        }
    }

    private func answer(_ text: String, source: CGPoint?) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        let tag = "D\(mission.nextDecisionNumber)"
        let crate = MissionCrate(tag: tag, summary: MissionClawPlan.summary(from: trimmed), kind: .decision)
        var made: MissionDecision?
        var updated = mission
        store.updateMissions(boardID: board.id) { list in
            guard let i = list.firstIndex(where: { $0.id == mission.id }) else { return }
            made = list[i].answer(question.id, with: trimmed)
            updated = list[i]
        }
        guard let made else { return }
        typed = ""
        onDispatch?(crate, source)
        send(Missions.answerMessage(updated, made))
    }
}

private struct DecisionOptionButton: View {
    var index: Int
    var parsed: ParsedDecisionOption
    var spaceName: String?
    var onCenter: (CGPoint) -> Void
    var action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text("\(index + 1)")
                    .dsFont(.mono, weight: .semibold)
                    .foregroundStyle(hovering ? Theme.text : Theme.textDim)
                    .frame(width: 19, height: 19)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .fill(hovering ? Theme.selectionFill : Theme.cardHover))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .strokeBorder(hovering ? Theme.selectionBorder : Theme.hairlineStrong, lineWidth: 1))
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(parsed.title)
                            .dsFont(.body, weight: .semibold)
                            .foregroundStyle(Theme.text)
                            .multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)
                        if parsed.recommended {
                            Text("Recommended")
                                .dsFont(.micro)
                                .foregroundStyle(Theme.green)
                                .padding(.horizontal, 5).padding(.vertical, 1)
                                .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.green.opacity(0.14)))
                                .fixedSize()
                        }
                    }
                    if let detail = parsed.detail {
                        Text(detail)
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                            .multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 10).padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: DS.Radius.lg)
                .fill(hovering ? Theme.selectionFill : Theme.card))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg)
                .strokeBorder(hovering ? Theme.selectionBorder : Theme.hairlineStrong, lineWidth: 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .background {
            if let spaceName {
                Color.clear.onGeometryChange(for: CGPoint.self) { proxy in
                    let f = proxy.frame(in: .named(spaceName))
                    return CGPoint(x: f.midX, y: f.midY)
                } action: { onCenter($0) }
            }
        }
    }
}

/// Approve: the plan as stages, the vet pass's verdict and the closing checks. Approving makes one card per stage;
/// Keep planning sends it back to the mate.
struct ApproveCard: View {
    @Environment(AppStore.self) private var store
    @AppStorage(Missions.maxParallelStagesKey) private var parallelStages = Missions.defaultMaxParallelStages
    var board: Board
    var mission: Mission
    /// Hide the "Open plan" link when the Workbench already shows the canvas beside this card.
    var hidesPlanLink = false
    var clawSpaceName: String? = nil
    var onDispatch: ((MissionCrate, CGPoint?) -> Void)? = nil
    var send: (String) -> Void
    @State private var note = ""
    @State private var showWholePlan = false
    @State private var confirmApproveAnyway = false
    @State private var approveCenter: CGPoint = .zero

    private var hasMinion: Bool { board.minion != nil }
    private var canPrimaryApprove: Bool { mission.canApprove(hasMinion: hasMinion, overridePendingReview: false) }
    private var canApproveAnyway: Bool { mission.canApproveAnyway(hasMinion: hasMinion) }
    private var waitingOnMinionReview: Bool { mission.isWaitingForMinionReview(hasMinion: hasMinion) }
    private var effectiveVerdict: MissionVerdict? { mission.review?.effectiveVerdict }

    private var canvas: MateCanvas? {
        mission.canvasID.flatMap { id in board.boardCanvases.first { $0.id == id } }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 6) {
                Text("Approve the plan?").dsFont(.title).foregroundStyle(Theme.text)
                if let rev = mission.planRevision {
                    Text("rev \(rev)")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                        .padding(.horizontal, 5).padding(.vertical, 1.5)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
                }
                Spacer()
                verdictChip
            }
            if let plan = mission.plan, !plan.isEmpty {
                Text(plan).dsFont(.body).foregroundStyle(Theme.textDim)
                    .lineLimit(showWholePlan ? nil : 3).textSelection(.enabled)
                HStack(spacing: 10) {
                    if !hidesPlanLink, let canvas {
                        Button("Open Workbench") {
                            openMissionWorkbench(missionID: mission.id, canvasID: canvas.id, boardID: board.id,
                                                 hasMate: board.mate != nil, store: store)
                        }
                            .buttonStyle(.plain).dsFont(.meta).foregroundStyle(Theme.accent)
                            .help("Open \"\(canvas.title)\" in Mission Workbench")
                    }
                    Button(showWholePlan ? "Less" : "Show all") { showWholePlan.toggle() }
                        .buttonStyle(.plain).dsFont(.meta).foregroundStyle(Theme.textFaint)
                }
            }
            if let r = mission.review, mission.hasCompletedReviewForCurrentRevision || r.effectiveVerdict == .blocked {
                MissionFiveLensReviewView(review: r, planRevision: mission.planRevision, missionID: mission.id)
            } else if waitingOnMinionReview {
                pendingReviewBanner
            }
            let groups = Missions.waveGroups(of: mission)
            let showDAG = Missions.hasDAGMetadata(mission)
            let showParallel = Missions.hasParallelWaves(mission)
            Text(showParallel
                 ? "STAGES · \(groups.count) WAVES · UP TO \(Missions.maxParallelStages(chosen: parallelStages)) IN PARALLEL"
                 : "STAGES · ONE CARD AND ONE PR EACH")
                .dsFont(.micro).tracking(0.5).foregroundStyle(Theme.textFaint)
            VStack(alignment: .leading, spacing: showParallel ? 8 : 4) {
                ForEach(groups, id: \.wave) { group in
                    VStack(alignment: .leading, spacing: 4) {
                        if showParallel {
                            StageWaveHeader(wave: group.wave, stageCount: group.indices.count)
                        }
                        ForEach(group.indices, id: \.self) { i in
                            let st = mission.stages[i]
                            let deps = Missions.dependencyTags(of: i, in: mission)
                            VStack(alignment: .leading, spacing: 3) {
                                HStack(alignment: .firstTextBaseline, spacing: 6) {
                                    if showDAG {
                                        StageWavePill(wave: group.wave)
                                    }
                                    Text(Mission.stageTag(i)).dsFont(.mono, weight: .semibold).foregroundStyle(Theme.textDim)
                                        .frame(width: 24, alignment: .leading)
                                    Text(st.title).dsFont(.body).foregroundStyle(Theme.text)
                                    Spacer(minLength: 4)
                                    if let size = st.size, !size.isEmpty {
                                        StageSizeChip(size: size)
                                    }
                                }
                                if !deps.isEmpty || !(st.writeScopes ?? []).isEmpty {
                                    StageDAGChips(deps: deps, writeScopes: st.writeScopes)
                                        .padding(.leading, showDAG ? 56 : 30)
                                }
                            }
                            .help(st.brief)
                        }
                    }
                }
            }
            if !mission.allScoping.isEmpty {
                MissionScopingStrip(scoping: mission.allScoping)
            }
            if !mission.allAcceptance.isEmpty {
                MissionAcceptanceChecklist(items: mission.allAcceptance)
            }
            Text("THEN CLOSING CHECKS").dsFont(.micro).tracking(0.5).foregroundStyle(Theme.textFaint)
            Text(Missions.closingChecks.joined(separator: " · ")).dsFont(.meta).foregroundStyle(Theme.textDim)
            if !mission.agentDefaults.isEmpty {
                Text("\(mission.agentDefaults.count) thing\(mission.agentDefaults.count == 1 ? " is" : "s are") still assumed, not decided. "
                     + "Approving accepts them.")
                    .dsFont(.meta).foregroundStyle(Theme.amberText)
            }
            TextField("What's missing? (for Keep planning)", text: $note)
                .dsFont(.body)
                .panelField()
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    Button(approveTitle) { approve(overridePendingReview: false) }
                        .buttonStyle(ActionButtonStyle(tier: .primary))
                        .disabled(!canPrimaryApprove)
                        .help(effectiveVerdict == .blocked
                              ? "Blocked by plan review. Keep planning to resolve."
                              : (waitingOnMinionReview
                                 ? "Waiting for the minion's 5-lens review on rev \(mission.planRevision ?? 1)."
                                 : approveTitle))
                        .background {
                            if let space = clawSpaceName {
                                Color.clear.onGeometryChange(for: CGPoint.self) { proxy in
                                    let f = proxy.frame(in: .named(space))
                                    return CGPoint(x: f.midX, y: f.midY)
                                } action: { approveCenter = $0 }
                            }
                        }
                    Button("Keep planning") { keepPlanning() }.buttonStyle(ActionButtonStyle(tier: .secondary))
                }
                if canApproveAnyway {
                    HStack(spacing: 8) {
                        Button("Approve anyway") { confirmApproveAnyway = true }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                        Text("Skip waiting for rev \(mission.planRevision ?? 1) review")
                            .dsFont(.meta).foregroundStyle(Theme.textFaint)
                    }
                }
            }
            Text(footnote).dsFont(.meta).foregroundStyle(Theme.textDim)
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
        .confirmationDialog(
            "Approve \"\(mission.title)\" before the 5-lens review finishes?",
            isPresented: $confirmApproveAnyway
        ) {
            Button("Approve anyway") { approve(overridePendingReview: true) }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("The minion hasn't finished vetting rev \(mission.planRevision ?? 1) yet. Approving now creates \(mission.stages.count) stage card\(mission.stages.count == 1 ? "" : "s") and freezes the plan without waiting for the 5-lens verdict.")
        }
    }

    private var approveTitle: String {
        "Approve and make \(mission.stages.count) card\(mission.stages.count == 1 ? "" : "s")"
    }

    private var footnote: String {
        if effectiveVerdict == .blocked { return "The review blocked this plan. Keep planning to fix it." }
        if waitingOnMinionReview {
            return "Waiting for the minion's 5-lens review to unlock Approve, or use Approve anyway to proceed now."
        }
        return board.isLinear ? "The cards sync to Linear as issues. Merging stays your call." : "Merging stays your call."
    }

    private var pendingReviewBanner: some View {
        let rev = mission.planRevision ?? 1
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Image(systemName: mission.reviewRequestedAt != nil ? "hourglass" : "clock.badge.exclamationmark")
                    .dsFont(.micro)
                    .foregroundStyle(Theme.amberText)
                Text(mission.reviewRequestedAt != nil
                     ? "Waiting for the minion's 5-lens review (rev \(rev))…"
                     : "Minion review pending for rev \(rev)")
                    .dsFont(.meta, weight: .semibold)
                    .foregroundStyle(Theme.amberText)
            }
            Text("Primary Approve unlocks automatically once Product, Arch, Design, DevEx, and Security report. Use Approve anyway below if you want to skip waiting.")
                .dsFont(.meta)
                .foregroundStyle(Theme.textDim)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(Theme.amber.opacity(Theme.isDark ? 0.09 : 0.07)))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.amber.opacity(0.35), lineWidth: 1))
    }

    @ViewBuilder private var verdictChip: some View {
        if let verdict = effectiveVerdict, mission.hasCompletedReviewForCurrentRevision || verdict == .blocked {
            let fillColor = verdict == .pass ? Theme.green : verdict == .needsWork ? Theme.amber : Theme.red
            let textColor = verdict == .pass ? Theme.green : verdict == .needsWork ? Theme.amberText : Theme.redText
            Text(verdict.label).dsFont(.micro, weight: .bold).foregroundStyle(textColor)
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(fillColor.opacity(Theme.isDark ? 0.14 : 0.11)))
        } else if waitingOnMinionReview {
            Text(mission.reviewRequestedAt != nil ? "Review running…" : "Awaiting review")
                .dsFont(.micro).foregroundStyle(Theme.amberText)
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11)))
        } else {
            Text(mission.reviewRequestedAt != nil ? "Review running…" : "Not reviewed")
                .dsFont(.micro).foregroundStyle(Theme.textFaint)
        }
    }

    private func approve(overridePendingReview: Bool) {
        guard let done = store.approveMission(mission.id, boardID: board.id, overridePendingReview: overridePendingReview) else { return }
        let count = done.cards.count
        let crate = MissionCrate(tag: "Approve", summary: "\(count) stage card\(count == 1 ? "" : "s") created", kind: .approval)
        onDispatch?(crate, approveCenter == .zero ? nil : approveCenter)
        send(Missions.approvedMessage(done.mission, cards: done.cards))
    }

    private func keepPlanning() {
        guard let back = store.keepPlanning(mission.id, boardID: board.id) else { return }
        let text = note.trimmingCharacters(in: .whitespacesAndNewlines)
        note = ""
        send(Missions.keepPlanningMessage(back, note: text.isEmpty ? nil : text))
    }
}


/// A stage's proof on the Build card: "proof" when fresh (or merged), or an amber "Proof stale" pill with short SHAs
/// (`abc1234 → def5678`) while an open PR has commits past the proof SHA. Hover shows the text; a click opens a popover.
struct StageProofBadge: View {
    var stage: MissionStage
    var tag: String
    var staleDiff: String? = nil
    @State private var showing = false

    private var sourceSubtitle: String {
        var s = stage.proofFromPR ? "from the PR description" : "recorded by the mate"
        if let sha = stage.proofHeadSHA, !sha.isEmpty { s += " · \(MissionStage.shortSHA(sha))" }
        return s
    }

    var body: some View {
        Button { showing.toggle() } label: {
            if let diff = staleDiff {
                HStack(spacing: 4) {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .dsFont(.micro)
                    Text("Proof stale")
                        .dsFont(.micro)
                    Text(diff)
                        .dsFont(.mono)
                }
                .foregroundStyle(Theme.amberText)
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11)))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.amber.opacity(0.42), lineWidth: 0.75))
            } else {
                Label("proof", systemImage: "checkmark")
                    .dsFont(.micro).foregroundStyle(Theme.green)
            }
        }
        .buttonStyle(.plain)
        .help(((staleDiff.map { "Proof stale (\($0)): commits were pushed after proof was recorded. " })
               ?? (stage.proofFromPR ? "From the PR description. " : "Recorded by the mate. "))
              + (stage.proof ?? ""))
        .popover(isPresented: $showing, arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 6) {
                Text("\(tag) proof · \(sourceSubtitle)")
                    .dsFont(.meta, weight: .semibold).foregroundStyle(Theme.textDim)
                if let diff = staleDiff {
                    HStack(spacing: 5) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .dsFont(.micro)
                        Text("Proof stale (\(diff)) — commits pushed after proof was recorded.")
                            .dsFont(.meta)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .foregroundStyle(Theme.amberText)
                    .padding(.horizontal, 8).padding(.vertical, 5)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(Theme.amber.opacity(Theme.isDark ? 0.12 : 0.09)))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.amber.opacity(0.35), lineWidth: 0.75))
                }
                ScrollView {
                    Text(stage.proof ?? "").dsFont(.body).foregroundStyle(Theme.text)
                        .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(maxHeight: 260)
            }
            .padding(12)
            .frame(width: 360)
        }
    }
}

/// Build: each stage with where its card stands, whether its proof is recorded and its PR. With "pause after each stage"
/// the user presses Continue to start the next stage once the one before it has its PR up; merging stays theirs.
struct BuildCard: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @AppStorage(Missions.maxParallelStagesKey) private var parallelStages = Missions.defaultMaxParallelStages
    var board: Board
    var mission: Mission
    var send: (String) -> Void

    var body: some View {
        // Look up only the stage cards (<= 12) instead of tracking every card on the board.
        var stageCardsByID: [UUID: Card] = [:]
        stageCardsByID.reserveCapacity(mission.stages.count)
        for st in mission.stages {
            if let cid = st.cardID, let c = store.card(cid), !c.pendingArchive {
                stageCardsByID[cid] = c
            }
        }
        let statuses = Missions.statuses(of: mission, cardsByID: stageCardsByID, doneColumns: store.doneColumnIDs(for: board.id))
        let nextWave = Missions.continuableWave(mission, statuses: statuses)
        let groups = Missions.waveGroups(of: mission)
        let showDAG = Missions.hasDAGMetadata(mission)
        let showParallel = Missions.hasParallelWaves(mission)
        let hasPendingAmendments = !mission.pendingAmendments.isEmpty
        return VStack(alignment: .leading, spacing: 8) {
            if mission.isFrozen {
                HStack(spacing: 6) {
                    MissionDigestChip(mission: mission)
                    Spacer(minLength: 4)
                    if hasPendingAmendments {
                        Text("\(mission.pendingAmendments.count) amendment\(mission.pendingAmendments.count == 1 ? "" : "s") pending")
                            .dsFont(.micro, tabular: true)
                            .foregroundStyle(Theme.amberText)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11)))
                    }
                }
            }
            if !mission.allScoping.isEmpty {
                MissionScopingStrip(scoping: mission.allScoping)
            }
            VStack(alignment: .leading, spacing: showParallel ? 8 : 5) {
                ForEach(groups, id: \.wave) { group in
                    VStack(alignment: .leading, spacing: 5) {
                        if showParallel {
                            StageWaveHeader(wave: group.wave, stageCount: group.indices.count)
                        }
                        ForEach(group.indices, id: \.self) { i in
                            let st = mission.stages[i]
                            let stageCard = st.cardID.flatMap { stageCardsByID[$0] }
                            let prState = Missions.proofPRState(for: st, card: stageCard, details: { agents.prs.details($0) })
                            let staleDiff = st.staleSHADiff(currentHeadSHA: prState.currentHeadSHA, prIsOpen: prState.prIsOpen)
                            row(i, st, wave: showDAG ? group.wave : nil, status: statuses[i],
                                pr: Missions.pullRequest(of: stageCard), staleDiff: staleDiff)
                        }
                    }
                }
            }
            if !mission.allAcceptance.isEmpty {
                let staleACDiffs = Missions.staleAcceptanceDiffs(
                    for: mission,
                    cardLookup: { stageCardsByID[$0] },
                    details: { agents.prs.details($0) }
                )
                MissionAcceptanceChecklist(items: mission.allAcceptance, staleDiffsByACID: staleACDiffs)
            }
            if !mission.allAmendments.isEmpty || !mission.allEscapes.isEmpty {
                MissionAmendmentsDrawer(board: board, mission: mission, send: send)
            }
            if mission.isReplanning {
                Label("Waiting on your decision", systemImage: "questionmark.bubble")
                    .dsFont(.meta, weight: .medium).foregroundStyle(Theme.amberText)
            } else if let cw = nextWave {
                continueRow(cw, statuses: statuses, allowPrimary: !hasPendingAmendments)
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
    }

    private func row(_ i: Int, _ st: MissionStage, wave: Int?, status: StageStatus, pr: PullRequestRef?, staleDiff: String?) -> some View {
        let deps = Missions.dependencyTags(of: i, in: mission)
        return VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                if let wave {
                    StageWavePill(wave: wave)
                }
                Text(Mission.stageTag(i)).dsFont(.mono, weight: .semibold).foregroundStyle(Theme.textDim)
                    .frame(width: 24, alignment: .leading)
                Text(st.title).dsFont(.body).foregroundStyle(Theme.text).lineLimit(1)
                Spacer(minLength: 4)
                if let size = st.size, !size.isEmpty {
                    StageSizeChip(size: size)
                }
                if let pr {
                    Button { PRActions.open(pr.url) } label: {
                        HStack(spacing: 2) {
                            Text(verbatim: PRLogic.numberLabel(pr.number))
                            Image(systemName: "arrow.up.right").dsFont(.micro)
                        }
                        .dsFont(.mono)
                        .foregroundStyle(Theme.accent)
                    }
                    .buttonStyle(.plain)
                    .pointerStyle(.link)
                    .help("Open PR \(PRLogic.numberLabel(pr.number))\n\(pr.url)")
                    .contextMenu { PRRowContextMenu(ref: pr) }
                }
                if st.hasProof && staleDiff == nil {
                    StageProofBadge(stage: st, tag: Mission.stageTag(i))
                } else if !st.hasProof && (status == .prOpen || status == .merged) {
                    Text("no proof").dsFont(.micro).foregroundStyle(Theme.redText)
                }
                chip(status)
            }
            if !deps.isEmpty || !(st.writeScopes ?? []).isEmpty {
                StageDAGChips(deps: deps, writeScopes: st.writeScopes)
                    .padding(.leading, wave != nil ? 56 : 30)
            }
            if let staleDiff {
                StageProofBadge(stage: st, tag: Mission.stageTag(i), staleDiff: staleDiff)
                    .padding(.leading, wave != nil ? 56 : 30)
            }
        }
        .help(st.brief)
    }

    private func chip(_ status: StageStatus) -> some View {
        let (fillColor, textColor): (Color, Color) = switch status {
        case .merged: (Theme.green, Theme.green)
        case .prOpen: (Theme.accent, Theme.accent)
        case .working: (Theme.amber, Theme.amberText)
        case .notStarted: (Theme.textFaint, Theme.textFaint)
        }
        return Text(status.label).dsFont(.micro).foregroundStyle(textColor)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(fillColor.opacity(Theme.isDark ? 0.14 : 0.11)))
    }

    @ViewBuilder private func continueRow(_ cw: Missions.ContinuableWave, statuses: [StageStatus], allowPrimary: Bool) -> some View {
        let unmergedPrereqs = cw.prerequisiteIndices.filter { statuses[$0] != .merged }
        let unmergedTags = unmergedPrereqs.map { Mission.stageTag($0) }.joined(separator: ", ")
        let readyNow = cw.stageIndices.filter { idx in
            Missions.prerequisites(of: idx, in: mission).allSatisfy { statuses[$0] == .merged }
        }
        if !cw.needsContinue {
            if cw.isMultiStage {
                let statusText: String = if unmergedPrereqs.isEmpty {
                    "Authorized Wave \(cw.wave) (\(cw.stageTagsLabel)) — up to \(Missions.maxParallelStages(chosen: parallelStages)) run in parallel; remaining slots refill as siblings merge."
                } else if !readyNow.isEmpty {
                    "Authorized Wave \(cw.wave) (\(cw.stageTagsLabel)) — \(readyNow.map { Mission.stageTag($0) }.joined(separator: ", ")) can start now; remaining stages wait on \(unmergedTags) to merge."
                } else {
                    "Authorized Wave \(cw.wave) (\(cw.stageTagsLabel)); starts after \(unmergedTags) \(unmergedPrereqs.count > 1 ? "merge" : "merges")."
                }
                Text(statusText).dsFont(.meta).foregroundStyle(Theme.textDim)
            } else {
                let tag = Mission.stageTag(cw.primaryStageIndex)
                Text("Asked the mate to start \(tag)"
                     + (unmergedPrereqs.isEmpty ? "." : "; it starts after \(unmergedTags) \(unmergedPrereqs.count > 1 ? "merge" : "merges")."))
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            }
        } else {
            VStack(alignment: .leading, spacing: 4) {
                Button(cw.isMultiStage ? "Continue to Wave \(cw.wave) (\(cw.stageTagsLabel))" : "Continue to \(Mission.stageTag(cw.primaryStageIndex))") {
                    if let message = store.continueMission(mission.id, boardID: board.id, startingCardIDs: agents.startingCardIDs) { send(message) }
                }
                .buttonStyle(ActionButtonStyle(tier: allowPrimary ? .primary : .secondary))
                if !unmergedPrereqs.isEmpty {
                    if cw.isMultiStage && !readyNow.isEmpty {
                        let readyTags = readyNow.map { Mission.stageTag($0) }.joined(separator: ", ")
                        let waitTags = cw.stageIndices.filter { !readyNow.contains($0) }.map { Mission.stageTag($0) }.joined(separator: ", ")
                        Text("One Continue authorizes all of Wave \(cw.wave): \(readyTags) starts immediately; \(waitTags) starts once \(unmergedTags) merges.")
                            .dsFont(.meta).foregroundStyle(Theme.textDim)
                    } else if cw.isMultiStage {
                        Text("One Continue authorizes all of Wave \(cw.wave) (\(cw.stageTagsLabel)); starts once \(unmergedTags) \(unmergedPrereqs.count > 1 ? "merge" : "merges").")
                            .dsFont(.meta).foregroundStyle(Theme.textDim)
                    } else {
                        Text("\(Mission.stageTag(cw.primaryStageIndex)) builds on \(unmergedTags), so it starts once \(unmergedPrereqs.count > 1 ? "those PRs merge" : "that PR is merged").")
                            .dsFont(.meta).foregroundStyle(Theme.textDim)
                    }
                }
            }
        }
    }
}

/// Checks: the performance sweep and the bug sweep, each with its state, summary and findings and who ran it. They are
/// checks, not PRs. After fix cards merge the user runs them again; Finish anyway closes the mission with a check failed or
/// still running. The mission is done when both pass.
struct ChecksCard: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    var mission: Mission
    var send: (String) -> Void
    @State private var confirmFinish = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Closing checks").dsFont(.title).foregroundStyle(Theme.text)
                Spacer()
                Text(runnerLabel).dsFont(.meta).foregroundStyle(Theme.textFaint)
            }
            VStack(alignment: .leading, spacing: 10) {
                ForEach(MissionCheckKind.allCases, id: \.self) { kind in row(kind, mission.check(kind)) }
            }
            HStack(spacing: 8) {
                Button("Run checks again") { rerun() }
                    .buttonStyle(ActionButtonStyle(tier: mission.anyCheckFailed ? .primary : .secondary))
                if mission.canFinishAnyway {
                    Button("Finish anyway") { confirmFinish = true }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
            }
            Text(footnote).dsFont(.meta).foregroundStyle(Theme.textFaint)
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
        .confirmationDialog("Finish \"\(mission.title)\" without every check passing?", isPresented: $confirmFinish) {
            Button("Finish anyway") { finish() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("The mission closes and its tab goes away. Nothing is merged.")
        }
    }

    private var runnerLabel: String { "Run by the \(mission.checks.first?.by.map(RunnerName.shown) ?? (board.minion != nil ? "minion" : "captain"))" }

    private var footnote: String {
        if mission.anyCheckFailed {
            return "A check failed: the mate proposes fixes as new cards. When their PRs have merged, run the checks again."
        }
        return "Done when both pass. Checks never open or merge anything."
    }

    private func row(_ kind: MissionCheckKind, _ check: MissionCheck?) -> some View {
        let state = check?.state ?? .pending
        return VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                Text(kind.label).dsFont(.body, weight: .medium).foregroundStyle(Theme.text)
                Spacer(minLength: 4)
                if let by = check?.by, state == .passed || state == .failed {
                    Text("by the \(RunnerName.shown(by))").dsFont(.meta).foregroundStyle(Theme.textFaint)
                }
                chip(state)
            }
            if let c = check, !c.summary.isEmpty {
                Text(c.summary).dsFont(.meta, weight: .medium).foregroundStyle(Theme.text)
            }
            if let c = check {
                ForEach(c.findings, id: \.self) { f in
                    Text("•  \(f)").dsFont(.meta).foregroundStyle(Theme.textDim)
                }
            }
        }
    }

    private func chip(_ state: MissionCheckState) -> some View {
        let (text, fillColor, textColor): (String, Color, Color) = switch state {
        case .pending: ("Starting…", Theme.textFaint, Theme.textFaint)
        case .running: ("Running…", Theme.amber, Theme.amberText)
        case .passed: ("PASS", Theme.green, Theme.green)
        case .failed: ("FAIL", Theme.red, Theme.redText)
        }
        return Text(text).dsFont(.micro, weight: .bold).foregroundStyle(textColor)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(fillColor.opacity(Theme.isDark ? 0.14 : 0.11)))
    }

    private func rerun() {
        guard let m = store.rerunChecks(mission.id, boardID: board.id) else { return }
        // With a minion the captain hears that it's running again; without one the request goes to the captain itself.
        if board.minion != nil { send(Missions.rerunMessage(m, runner: "minion")) }
        Task { await agents.deliverMissionChecks() }
    }

    private func finish() {
        guard let m = store.finishAnyway(mission.id, boardID: board.id) else { return }
        send(Missions.finishedAnywayMessage(m))
    }
}

/// A label that can drop its title (icon only) and keep it as the accessibility label.
private struct CompactLabelStyle: LabelStyle {
    var iconOnly: Bool
    func makeBody(configuration: Configuration) -> some View {
        if iconOnly {
            configuration.icon
        } else {
            HStack(spacing: 4) { configuration.icon; configuration.title }
        }
    }
}

// MARK: Stage DAG Wave / Dep / Write-Scope Badges

/// Compact Wave pill (`W1`, `W2`, …) shown on DAG stages in Approve, Build, and Workbench views.
struct StageWavePill: View {
    var wave: Int

    var body: some View {
        Text("W\(wave)")
            .dsFont(.mono, weight: .semibold)
            .foregroundStyle(Theme.textDim)
            .padding(.horizontal, 5).padding(.vertical, 1.5)
            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
            .fixedSize()
    }
}

/// Section header grouping stages in the same Wave (highlighting parallel waves).
struct StageWaveHeader: View {
    var wave: Int
    var stageCount: Int

    var body: some View {
        HStack(spacing: 6) {
            Text("Wave \(wave)")
                .dsFont(.micro, weight: .bold)
                .foregroundStyle(Theme.textDim)
            if stageCount > 1 {
                Text("\(stageCount) parallel")
                    .dsFont(.micro, tabular: true)
                    .foregroundStyle(Theme.green)
                    .padding(.horizontal, 5).padding(.vertical, 1)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.green.opacity(0.13)))
            }
            Rectangle().fill(Theme.hairline).frame(height: 1)
        }
    }
}

/// Optional size chip (`XS`, `S`, `M`, `L`, `XL`).
struct StageSizeChip: View {
    var size: String

    var body: some View {
        Text(size)
            .dsFont(.mono)
            .foregroundStyle(Theme.textFaint)
            .padding(.horizontal, 5).padding(.vertical, 1)
            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
            .fixedSize()
    }
}

/// Compact inline chips for explicit stage dependencies (`← S1, S2`) and `write_scopes` globs.
struct StageDAGChips: View {
    var deps: [String]
    var writeScopes: [String]?

    var body: some View {
        let scopes = writeScopes ?? []
        let shownScopes = Array(scopes.prefix(2))
        let overflow = max(0, scopes.count - shownScopes.count)
        HStack(spacing: 4) {
            if !deps.isEmpty {
                HStack(spacing: 3) {
                    Image(systemName: "arrow.turn.down.right")
                        .dsFont(.micro)
                    Text(deps.joined(separator: ", "))
                }
                .dsFont(.mono)
                .foregroundStyle(Theme.amberText)
                .padding(.horizontal, 5).padding(.vertical, 1.5)
                .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.12 : 0.09)))
                .fixedSize()
                .help("Depends on: \(deps.joined(separator: ", "))")
            }
            ForEach(shownScopes, id: \.self) { scope in
                Text(Self.shortScope(scope))
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textDim)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .padding(.horizontal, 5).padding(.vertical, 1.5)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
                    .help("Write scope: \(scope)")
            }
            if overflow > 0 {
                Text("+\(overflow)")
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textFaint)
                    .padding(.horizontal, 4).padding(.vertical, 1.5)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
                    .fixedSize()
                    .help("All write scopes:\n" + scopes.joined(separator: "\n"))
            }
        }
    }

    private static func shortScope(_ scope: String) -> String {
        guard scope.count > 34 else { return scope }
        let prefix = scope.prefix(16)
        let suffix = scope.suffix(15)
        return "\(prefix)…\(suffix)"
    }
}

// MARK: 4-Lens Scoping, Acceptance Chain, Plan Digest & Amendments/Escapes (S5)

/// Compact 4-lens blast-radius scoping strip shown in Approve, Build, and Workbench views.
struct MissionScopingStrip: View {
    var scoping: [MissionScopeCoverage]
    @State private var inspectedLens: MissionScopeLens?

    /// Safe deduplication that never traps when decoded data contains duplicate lenses (last entry wins).
    static func deduplicatedByLens(_ scoping: [MissionScopeCoverage]) -> [MissionScopeLens: MissionScopeCoverage] {
        Dictionary(scoping.map { ($0.lens, $0) }, uniquingKeysWith: { _, latest in latest })
    }

    private static func summaryText(for lensMap: [MissionScopeLens: MissionScopeCoverage]) -> String {
        let values = lensMap.values
        let covered = values.filter { $0.status == .covered }.count
        let empty = values.filter { $0.status == .nothingFound }.count
        let unsearched = values.filter { $0.status == .notSearched }.count
        var parts: [String] = []
        if covered > 0 { parts.append("\(covered) covered") }
        if empty > 0 { parts.append("\(empty) empty") }
        if unsearched > 0 { parts.append("\(unsearched) unsearched") }
        return parts.joined(separator: " · ")
    }

    var body: some View {
        let lensMap = Self.deduplicatedByLens(scoping)
        let summary = Self.summaryText(for: lensMap)
        let lenses = MissionScopeLens.allCases
        let topRow = Array(lenses.prefix(2))
        let bottomRow = Array(lenses.dropFirst(2))
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                Text("SCOPING · 4 LENSES")
                    .dsFont(.micro).tracking(0.5).foregroundStyle(Theme.textFaint)
                Spacer(minLength: 4)
                if !summary.isEmpty {
                    Text(summary)
                        .dsFont(.micro, tabular: true).foregroundStyle(Theme.textDim)
                }
            }
            // Non-lazy 2x2 grid (two HStack rows) avoids macOS 26 ScrollView + LazyVGrid + fixedSize freeze hazards.
            VStack(spacing: 5) {
                HStack(spacing: 5) {
                    ForEach(topRow, id: \.self) { lens in
                        lensPill(lens: lens, coverage: lensMap[lens])
                    }
                }
                HStack(spacing: 5) {
                    ForEach(bottomRow, id: \.self) { lens in
                        lensPill(lens: lens, coverage: lensMap[lens])
                    }
                }
            }
        }
        .onChange(of: scoping) { _, newScoping in
            if let current = inspectedLens, !newScoping.contains(where: { $0.lens == current }) {
                inspectedLens = nil
            }
        }
    }

    private func lensPill(lens: MissionScopeLens, coverage: MissionScopeCoverage?) -> some View {
        let status = coverage?.status
        let (icon, fillColor, textColor): (String, Color, Color) = switch status {
        case .covered: ("checkmark.circle.fill", Theme.green, Theme.green)
        case .nothingFound: ("minus.circle", Theme.textDim, Theme.textDim)
        case .notSearched: ("exclamationmark.triangle.fill", Theme.amber, Theme.amberText)
        case nil: ("circle.dashed", Theme.textFaint, Theme.textFaint)
        }
        let trailing: String = switch status {
        case .covered: "\(coverage?.citations.count ?? 0)"
        case .nothingFound: "none"
        case .notSearched: "gap"
        case nil: "—"
        }
        return Button {
            if coverage != nil { inspectedLens = lens }
        } label: {
            HStack(spacing: 5) {
                Image(systemName: icon)
                    .dsFont(.micro)
                    .foregroundStyle(textColor)
                Text(lens.shortLabel)
                    .dsFont(.meta)
                    .foregroundStyle(coverage == nil ? Theme.textFaint : Theme.text)
                    .lineLimit(1)
                Spacer(minLength: 2)
                Text(trailing)
                    .dsFont(.mono)
                    .foregroundStyle(textColor)
            }
            .padding(.horizontal, 7).padding(.vertical, 4)
            .frame(maxWidth: .infinity)
            .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(fillColor.opacity(coverage == nil ? 0.05 : 0.10)))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(fillColor.opacity(coverage == nil ? 0.18 : 0.30), lineWidth: 0.75))
        }
        .buttonStyle(.plain)
        .popover(isPresented: Binding(
            get: { inspectedLens == lens },
            set: { if !$0 { inspectedLens = nil } }
        ), arrowEdge: .bottom) {
            if let cov = coverage {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 6) {
                        Image(systemName: lens.systemImage).dsFont(.meta).foregroundStyle(textColor)
                        Text(lens.label).dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
                        Spacer()
                        Text(cov.status.label)
                            .dsFont(.micro, weight: .bold)
                            .foregroundStyle(textColor)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(fillColor.opacity(0.14)))
                    }
                    if let reason = cov.limitReason, !reason.isEmpty {
                        Text(reason)
                            .dsFont(.meta).foregroundStyle(Theme.amberText)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if !cov.citations.isEmpty {
                        Text("CITATIONS")
                            .dsFont(.micro).tracking(0.5).foregroundStyle(Theme.textFaint)
                        ForEach(cov.citations, id: \.self) { cite in
                            Text("•  \(cite)")
                                .dsFont(.mono)
                                .foregroundStyle(Theme.text)
                                .textSelection(.enabled)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    } else if cov.status == .nothingFound {
                        Text("Searched with no affected items found.")
                            .dsFont(.meta).foregroundStyle(Theme.textDim)
                    }
                }
                .padding(12)
                .frame(width: 340, alignment: .leading)
            }
        }
    }
}

/// Frozen original / effective plan digest badge with detail popover.
struct MissionDigestChip: View {
    var mission: Mission
    @State private var showing = false

    var body: some View {
        if let orig = mission.originalPlanDigest {
            let eff = mission.effectivePlanDigest ?? orig
            let amended = eff != orig
            let color: Color = amended ? Theme.accent : Theme.green
            Button { showing.toggle() } label: {
                HStack(spacing: 4) {
                    Image(systemName: amended ? "lock.trianglebadge.exclamationmark.fill" : "lock.fill")
                        .dsFont(.micro)
                    Text(amended ? "amended" : "frozen")
                        .dsFont(.micro)
                    Text(MissionPlanDigest.short(eff))
                        .dsFont(.mono, weight: .semibold)
                }
                .foregroundStyle(color)
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(color.opacity(0.12)))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(color.opacity(0.32), lineWidth: 0.75))
            }
            .buttonStyle(.plain)
            .fixedSize()
            .help("Plan frozen at approval. Click to inspect original and effective SHA-256 digests.")
            .popover(isPresented: $showing, arrowEdge: .bottom) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("FROZEN PLAN DIGESTS (v\(MissionPlanDigest.currentDigestVersion))")
                        .dsFont(.micro).tracking(0.5).foregroundStyle(Theme.textFaint)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Original (immutable)")
                            .dsFont(.micro).foregroundStyle(Theme.textDim)
                        Text(orig)
                            .dsFont(.mono).foregroundStyle(Theme.text)
                            .textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        let approvedCount = mission.allAmendments.filter { $0.status == .approved }.count
                        Text(amended
                             ? "Effective (\(approvedCount) approved amendment\(approvedCount == 1 ? "" : "s"))"
                             : "Effective (matches original)")
                            .dsFont(.micro).foregroundStyle(amended ? Theme.accent : Theme.green)
                        Text(eff)
                            .dsFont(.mono).foregroundStyle(Theme.text)
                            .textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if let frozenAt = mission.frozenAt {
                        Text("Frozen \(frozenAt.formatted(date: .abbreviated, time: .shortened))")
                            .dsFont(.meta).foregroundStyle(Theme.textFaint)
                    }
                }
                .padding(12)
                .frame(width: 380, alignment: .leading)
            }
        }
    }
}

/// Immutable `AC-1..N` acceptance checklist displaying failing / passing / superseded status,
/// explicit per-AC evidence, and pinned short proof SHA.
struct MissionAcceptanceChecklist: View {
    var items: [MissionAcceptanceItem]
    /// Uppercased AC id -> stale SHA diff (`abc1234 → def5678`) when the linked stage's open PR advanced past proof SHA.
    var staleDiffsByACID: [String: String] = [:]

    var body: some View {
        let activeCount = items.filter { $0.status != .superseded }.count
        let staleCount = items.filter { $0.status == .passing && staleDiffsByACID[$0.id.uppercased()] != nil }.count
        let freshPassingCount = items.filter { $0.status == .passing && staleDiffsByACID[$0.id.uppercased()] == nil }.count
        let supersededCount = items.filter { $0.status == .superseded }.count
        let headerColor: Color = staleCount > 0
            ? Theme.amberText
            : (freshPassingCount == activeCount && activeCount > 0 ? Theme.green : Theme.textDim)
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                Text("ACCEPTANCE CHAIN")
                    .dsFont(.micro).tracking(0.5).foregroundStyle(Theme.textFaint)
                Spacer(minLength: 4)
                Text("\(freshPassingCount)/\(activeCount) passing"
                     + (staleCount > 0 ? " · \(staleCount) stale" : "")
                     + (supersededCount > 0 ? " · \(supersededCount) superseded" : ""))
                    .dsFont(.mono, weight: .semibold)
                    .foregroundStyle(headerColor)
            }
            VStack(alignment: .leading, spacing: 5) {
                ForEach(items) { item in
                    acRow(item, staleDiff: item.status == .passing ? staleDiffsByACID[item.id.uppercased()] : nil)
                }
            }
        }
    }

    private func acRow(_ item: MissionAcceptanceItem, staleDiff: String?) -> some View {
        let isStale = item.status == .passing && staleDiff != nil
        let (icon, fillColor, textColor): (String, Color, Color) = switch item.status {
        case .passing:
            isStale ? ("exclamationmark.triangle.fill", Theme.amber, Theme.amberText) : ("checkmark.circle.fill", Theme.green, Theme.green)
        case .failing: ("circle", Theme.amber, Theme.amberText)
        case .superseded: ("arrow.uturn.right.circle", Theme.textFaint, Theme.textFaint)
        }
        return VStack(alignment: .leading, spacing: 2.5) {
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                Image(systemName: icon)
                    .dsFont(.micro)
                    .foregroundStyle(textColor)
                Text(item.id)
                    .dsFont(.mono, weight: .semibold)
                    .foregroundStyle(textColor)
                    .fixedSize()
                Text(item.stageTag)
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textDim)
                    .padding(.horizontal, 4).padding(.vertical, 1)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
                    .fixedSize()
                Text(item.text)
                    .dsFont(.meta)
                    .foregroundStyle(item.status == .superseded ? Theme.textFaint : Theme.text)
                    .strikethrough(item.status == .superseded)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 2)
                if let staleDiff, isStale {
                    Text("Stale · \(staleDiff)")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.amberText)
                        .padding(.horizontal, 5).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11)))
                        .fixedSize()
                        .help("PR HEAD advanced past verified proof SHA (\(staleDiff)) — re-verify \(item.id)")
                } else if item.status == .passing, let sha = item.proofHeadSHA, !sha.isEmpty {
                    Text(MissionStage.shortSHA(sha))
                        .dsFont(.mono)
                        .foregroundStyle(Theme.green)
                        .padding(.horizontal, 5).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.green.opacity(0.12)))
                        .fixedSize()
                        .help("Verified at commit \(sha)")
                } else if item.status == .superseded, let rep = item.supersededBy {
                    Text("→ \(rep)")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                        .padding(.horizontal, 5).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
                        .fixedSize()
                }
            }
            if item.status == .passing, let ev = item.evidence, !ev.isEmpty {
                Text(isStale ? "Stale proof: \(ev)" : ev)
                    .dsFont(.meta)
                    .foregroundStyle(isStale ? Theme.amberText : Theme.green)
                    .lineLimit(2)
                    .padding(.leading, 18)
            } else if item.status == .failing {
                Text("Proof: \(item.proofSignal)")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(2)
                    .padding(.leading, 18)
            }
        }
        .padding(.horizontal, 7).padding(.vertical, 5)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(isStale ? Theme.amber.opacity(0.06) : Theme.column.opacity(0.55)))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(
            isStale ? fillColor.opacity(0.42) : (item.status == .passing ? Theme.green.opacity(0.25) : Theme.hairline),
            lineWidth: 0.75
        ))
    }
}

/// Amendments & Escapes drawer with UI-only human Approve / Reject Amendment controls.
struct MissionAmendmentsDrawer: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    var send: (String) -> Void
    @State private var expanded: Bool

    init(board: Board, mission: Mission, send: @escaping (String) -> Void) {
        self.board = board
        self.mission = mission
        self.send = send
        _expanded = State(initialValue: !mission.pendingAmendments.isEmpty)
    }

    private var headerTitle: String {
        var parts: [String] = []
        if !mission.allAmendments.isEmpty {
            parts.append("Amendments (\(mission.allAmendments.count))")
        }
        if !mission.allEscapes.isEmpty {
            parts.append("Escapes (\(mission.allEscapes.count))")
        }
        return parts.joined(separator: " · ")
    }

    var body: some View {
        let firstPendingSeq = mission.pendingAmendments.first?.seq
        VStack(alignment: .leading, spacing: 6) {
            Button {
                withAnimation(Theme.snappy) { expanded.toggle() }
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: expanded ? "chevron.down" : "chevron.right")
                        .dsFont(.micro, weight: .bold)
                        .foregroundStyle(Theme.textFaint)
                    Text(headerTitle.uppercased())
                        .dsFont(.micro)
                        .tracking(0.5)
                        .foregroundStyle(Theme.textDim)
                    if !mission.pendingAmendments.isEmpty {
                        Text("\(mission.pendingAmendments.count) PENDING")
                            .dsFont(.micro, weight: .bold, tabular: true)
                            .foregroundStyle(Theme.amberText)
                            .padding(.horizontal, 5).padding(.vertical, 1)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.amber.opacity(Theme.isDark ? 0.14 : 0.11)))
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if expanded {
                ForEach(mission.allAmendments) { amendment in
                    amendmentCard(amendment, isPrimaryPending: amendment.status == .pending && amendment.seq == firstPendingSeq)
                }
                if !mission.allEscapes.isEmpty {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("ESCAPES")
                            .dsFont(.micro).tracking(0.5).foregroundStyle(Theme.textFaint)
                        ForEach(mission.allEscapes) { esc in
                            let escFill = escapeFillColor(esc.kind)
                            let escText = escapeTextColor(esc.kind)
                            HStack(alignment: .firstTextBaseline, spacing: 5) {
                                Text(esc.stageTag)
                                    .dsFont(.mono, weight: .semibold)
                                    .foregroundStyle(Theme.textDim)
                                Text(esc.kind.label.uppercased())
                                    .dsFont(.micro, weight: .bold)
                                    .foregroundStyle(escText)
                                    .padding(.horizontal, 5).padding(.vertical, 1)
                                    .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(escFill.opacity(Theme.isDark ? 0.14 : 0.11)))
                                Text(esc.description)
                                    .dsFont(.meta)
                                    .foregroundStyle(Theme.textDim)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            .padding(.horizontal, 7).padding(.vertical, 4)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(Theme.column.opacity(0.5)))
                        }
                    }
                }
            }
        }
        .onChange(of: mission.pendingAmendments.count) { oldCount, newCount in
            if newCount > oldCount { expanded = true }
        }
    }

    private func escapeFillColor(_ kind: MissionEscapeKind) -> Color {
        switch kind {
        case .scope: Theme.amber
        case .design: Theme.accent
        case .plan: Theme.red
        }
    }

    private func escapeTextColor(_ kind: MissionEscapeKind) -> Color {
        switch kind {
        case .scope: Theme.amberText
        case .design: Theme.accent
        case .plan: Theme.redText
        }
    }

    private func amendmentCard(_ a: MissionAmendment, isPrimaryPending: Bool) -> some View {
        let (fillColor, textColor): (Color, Color) = switch a.status {
        case .pending: (Theme.amber, Theme.amberText)
        case .approved: (Theme.green, Theme.green)
        case .rejected: (Theme.red, Theme.redText)
        }
        return VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 5) {
                Text("AMENDMENT #\(a.seq)")
                    .dsFont(.mono, weight: .semibold)
                    .foregroundStyle(textColor)
                ForEach(a.affectedStages, id: \.self) { tag in
                    Text(tag)
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textDim)
                        .padding(.horizontal, 4).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
                }
                Spacer(minLength: 4)
                Text(a.status.label.uppercased())
                    .dsFont(.micro, weight: .bold)
                    .foregroundStyle(textColor)
                    .padding(.horizontal, 5).padding(.vertical, 1.5)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(fillColor.opacity(Theme.isDark ? 0.14 : 0.11)))
            }
            Text(a.summary)
                .dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
                .fixedSize(horizontal: false, vertical: true)
            Text(a.reason)
                .dsFont(.meta).foregroundStyle(Theme.textDim)
                .fixedSize(horizontal: false, vertical: true)
            if let supersedes = a.supersedesAC, !supersedes.isEmpty {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(supersedes) { s in
                        HStack(alignment: .firstTextBaseline, spacing: 4) {
                            Text("\(s.id) → \(s.replacementID)")
                                .dsFont(.mono, weight: .semibold)
                                .foregroundStyle(Theme.accent)
                            Text("(\(s.stageTag)) \(s.replacementText)")
                                .dsFont(.meta).foregroundStyle(Theme.textDim)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
                .padding(.horizontal, 6).padding(.vertical, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(Theme.cardHover.opacity(0.7)))
            }
            if let briefs = a.updatedBriefs, !briefs.isEmpty {
                let tags = briefs.map(\.stageTag).joined(separator: ", ")
                Text("Updates frozen brief for: \(tags)")
                    .dsFont(.meta, weight: .medium).foregroundStyle(Theme.textDim)
            }
            if a.status == .pending {
                HStack(spacing: 6) {
                    Button("Approve Amendment") {
                        resolve(seq: a.seq, approved: true)
                    }
                    .buttonStyle(ActionButtonStyle(tier: isPrimaryPending ? .primary : .secondary))
                    Button("Reject") {
                        resolve(seq: a.seq, approved: false)
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
                .padding(.top, 2)
            }
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(fillColor.opacity(a.status == .pending ? 0.08 : 0.05)))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(fillColor.opacity(a.status == .pending ? 0.42 : 0.25), lineWidth: 1))
    }

    private func resolve(seq: Int, approved: Bool) {
        guard let resolved = store.resolveMissionAmendment(seq, approved: approved, missionID: mission.id, boardID: board.id) else {
            return
        }
        send(Missions.amendmentResolvedMessage(resolved.mission, resolved.amendment))
    }
}

// MARK: 5-Lens Plan Review & Disagreement Matrix (S6)

/// Structured 5-lens plan review view: overall summary, 5 clickable lens status chips
/// (`Product`, `Arch`, `Design`, `DevEx`, `Security`) with expandable per-lens findings,
/// and a highlighted Lens Disagreements callout. Degrades cleanly for legacy flat reviews.
struct MissionFiveLensReviewView: View {
    var review: MissionReview
    var planRevision: Int? = nil
    var missionID: UUID? = nil
    @State private var selectedLens: MissionReviewLens?

    init(review: MissionReview, planRevision: Int? = nil, missionID: UUID? = nil) {
        self.review = review
        self.planRevision = planRevision
        self.missionID = missionID
        _selectedLens = State(initialValue: Self.defaultSelectedLens(for: review))
    }

    /// Safe canonical ordering that never traps when decoded data contains duplicate lenses (last entry wins).
    static func orderedLenses(from lenses: [MissionLensVerdict]) -> [MissionLensVerdict] {
        let byLens = Dictionary(lenses.map { ($0.lens, $0) }, uniquingKeysWith: { _, latest in latest })
        return MissionReviewLens.allCases.compactMap { byLens[$0] }
    }

    /// Default-expand the highest-severity non-passing lens so issues are immediately readable.
    static func defaultSelectedLens(for review: MissionReview) -> MissionReviewLens? {
        orderedLenses(from: review.allLenses)
            .filter { $0.verdict != .pass }
            .max(by: { $0.verdict.severity < $1.verdict.severity })?
            .lens
    }

    private func verdictFillColor(_ verdict: MissionVerdict) -> Color {
        switch verdict {
        case .pass: Theme.green
        case .needsWork: Theme.amber
        case .blocked: Theme.red
        }
    }

    private func verdictTextColor(_ verdict: MissionVerdict) -> Color {
        switch verdict {
        case .pass: Theme.green
        case .needsWork: Theme.amberText
        case .blocked: Theme.redText
        }
    }

    private func verdictIcon(_ verdict: MissionVerdict) -> String {
        switch verdict {
        case .pass: "checkmark.circle.fill"
        case .needsWork: "exclamationmark.triangle.fill"
        case .blocked: "xmark.octagon.fill"
        }
    }

    var body: some View {
        let lenses = Self.orderedLenses(from: review.allLenses)
        VStack(alignment: .leading, spacing: 7) {
            HStack(spacing: 6) {
                let rev = review.planRevision ?? planRevision
                Text("REVIEW BY THE \(RunnerName.shown(review.by).uppercased())"
                     + (rev.map { " · REV \($0)" } ?? ""))
                    .dsFont(.micro)
                    .tracking(0.5)
                    .foregroundStyle(Theme.textFaint)
                Spacer(minLength: 4)
                if review.effectiveVerdict != review.verdict {
                    let fillColor = verdictFillColor(review.effectiveVerdict)
                    let textColor = verdictTextColor(review.effectiveVerdict)
                    Text("rolled up from \(review.verdict.label)")
                        .dsFont(.micro)
                        .foregroundStyle(textColor)
                        .padding(.horizontal, 5).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(fillColor.opacity(Theme.isDark ? 0.14 : 0.11)))
                }
            }

            Text(review.summary)
                .dsFont(.body, weight: .medium)
                .foregroundStyle(Theme.text)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)

            if !lenses.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 4) {
                        ForEach(lenses) { item in
                            lensChip(item)
                        }
                    }

                    if let lens = selectedLens, let detail = lenses.first(where: { $0.lens == lens }) {
                        lensDetailBox(detail)
                    } else {
                        Text("Click any lens chip to inspect its summary and findings.")
                            .dsFont(.micro)
                            .foregroundStyle(Theme.textFaint)
                    }
                }
            }

            if !review.allDisagreements.isEmpty {
                disagreementsCallout(review.allDisagreements)
            }

            if !review.findings.isEmpty {
                VStack(alignment: .leading, spacing: 3) {
                    if !lenses.isEmpty {
                        Text("GENERAL FINDINGS")
                            .dsFont(.micro)
                            .tracking(0.5)
                            .foregroundStyle(Theme.textFaint)
                    }
                    ForEach(review.findings, id: \.self) { finding in
                        Text("•  \(finding)")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                }
            }
        }
        .onChange(of: review) { _, newReview in
            selectedLens = Self.defaultSelectedLens(for: newReview)
        }
        .onChange(of: missionID) { _, _ in
            selectedLens = Self.defaultSelectedLens(for: review)
        }
    }

    private func lensChip(_ item: MissionLensVerdict) -> some View {
        let fillColor = verdictFillColor(item.verdict)
        let textColor = verdictTextColor(item.verdict)
        let isSelected = selectedLens == item.lens
        return Button {
            withAnimation(Theme.snappy) {
                selectedLens = isSelected ? nil : item.lens
            }
        } label: {
            HStack(spacing: 3) {
                Image(systemName: verdictIcon(item.verdict))
                    .dsFont(.micro)
                    .foregroundStyle(textColor)
                Text(item.lens.shortLabel)
                    .dsFont(.micro, weight: isSelected ? .bold : .semibold)
                    .foregroundStyle(isSelected ? Theme.text : textColor)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
            .padding(.horizontal, 5).padding(.vertical, 4)
            .frame(maxWidth: .infinity)
            .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(fillColor.opacity(isSelected ? 0.20 : 0.10)))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(
                isSelected ? Theme.selectionBorder : fillColor.opacity(0.32),
                lineWidth: isSelected ? 1.25 : 0.75
            ))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help("\(item.lens.label): \(item.verdict.label) — \(item.summary)")
    }

    private func lensDetailBox(_ detail: MissionLensVerdict) -> some View {
        let fillColor = verdictFillColor(detail.verdict)
        let textColor = verdictTextColor(detail.verdict)
        return VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                Image(systemName: detail.lens.systemImage)
                    .dsFont(.micro)
                    .foregroundStyle(textColor)
                Text(detail.lens.label)
                    .dsFont(.meta, weight: .semibold)
                    .foregroundStyle(Theme.text)
                Text(detail.verdict.label)
                    .dsFont(.micro, weight: .bold)
                    .foregroundStyle(textColor)
                    .padding(.horizontal, 5).padding(.vertical, 1.5)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(fillColor.opacity(Theme.isDark ? 0.14 : 0.11)))
                Spacer(minLength: 4)
                Button {
                    withAnimation(Theme.snappy) { selectedLens = nil }
                } label: {
                    Image(systemName: "xmark")
                        .dsFont(.micro, weight: .bold)
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Collapse lens findings")
            }
            Text(detail.summary)
                .dsFont(.meta, weight: .medium)
                .foregroundStyle(Theme.text)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
            if !detail.findings.isEmpty {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(detail.findings, id: \.self) { finding in
                        Text("•  \(finding)")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                }
            } else {
                Text("No issues raised for this lens.")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textFaint)
            }
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(fillColor.opacity(0.08)))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(fillColor.opacity(0.35), lineWidth: 1))
    }

    private func disagreementsCallout(_ items: [String]) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 5) {
                Image(systemName: "arrow.left.arrow.right")
                    .dsFont(.micro, weight: .bold)
                    .foregroundStyle(Theme.amberText)
                Text("LENS DISAGREEMENTS · \(items.count)")
                    .dsFont(.micro, weight: .bold, tabular: true)
                    .tracking(0.5)
                    .foregroundStyle(Theme.amberText)
            }
            ForEach(items, id: \.self) { item in
                Text("•  \(item)")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.text)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(Theme.amber.opacity(Theme.isDark ? 0.10 : 0.08)))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.amber.opacity(0.42), lineWidth: 1))
    }
}
