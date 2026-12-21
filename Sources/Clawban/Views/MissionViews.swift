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
                Image(systemName: "bubble.left.and.bubble.right").uiFont(size: 10)
                Text("Crew")
                if count > 0 {
                    Text("\(count)").uiFont(size: 10, weight: .semibold).foregroundStyle(Theme.textFaint).monospacedDigit()
                }
            }
            .uiFont(size: 11.5, weight: matesOpen ? .semibold : .regular)
            .foregroundStyle(matesOpen ? Theme.text : Theme.textDim)
            .padding(.horizontal, 8).padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: 6).fill(matesOpen ? Theme.cardHover : Color.clear))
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
                if let color { Circle().fill(color).frame(width: 6, height: 6) }
                Text(title).lineLimit(1)
                if let badge {
                    Text(badge).uiFont(size: 10, weight: .semibold)
                        .foregroundStyle(badge == "asks" ? Theme.amber : Theme.textDim)
                }
            }
            .uiFont(size: 11.5, weight: isSelected ? .semibold : .regular)
            .foregroundStyle(isSelected ? Theme.text : Theme.textDim)
            .padding(.horizontal, 9).padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: 6).fill(isSelected ? Theme.cardHover : Color.clear))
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
            Text("Start planning a mission?").uiFont(size: 13, weight: .semibold).foregroundStyle(Theme.text)
            label("GOAL"); Text(mission.goal).uiFont(size: 12.5, weight: .medium).foregroundStyle(Theme.text)
            if let ms = mission.milestone { label("LINEAR"); Text(ms).uiFont(size: 12).foregroundStyle(Theme.textDim) }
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
            Text("Merging is always your call, whichever you pick.").uiFont(size: 11).foregroundStyle(Theme.textDim)
            HStack(spacing: 8) {
                Button("Start planning") { start() }.buttonStyle(CardButtonStyle(prominent: true))
                Button("Not now") { decline() }.buttonStyle(CardButtonStyle())
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.accent.opacity(0.6)))
    }

    private func label(_ t: String) -> some View {
        Text(t).uiFont(size: 9.5, weight: .semibold).foregroundStyle(Theme.textFaint)
    }

    private func step(_ n: String, _ title: String, _ detail: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(n).uiFont(size: 10, weight: .bold).foregroundStyle(Theme.textDim).frame(width: 12)
            Text(title).uiFont(size: 12, weight: .medium).foregroundStyle(Theme.text)
            Text(detail).uiFont(size: 11).foregroundStyle(Theme.textDim)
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
                        .font(.system(size: 9, weight: .bold)).foregroundStyle(Theme.textFaint).frame(width: 10)
                    Text(mission.shownPhase.label).uiFont(size: 10, weight: .semibold)
                        .foregroundStyle(Theme.accentForeground)
                        .padding(.horizontal, 6).padding(.vertical, 1.5)
                        .background(RoundedRectangle(cornerRadius: 4).fill(Theme.accent))
                    Text(mission.title).uiFont(size: 12.5, weight: .semibold).foregroundStyle(Theme.text)
                        .lineLimit(1).truncationMode(.tail).layoutPriority(1)
                    if progress.total > 0 {
                        Text("\(progress.done)/\(progress.total)").uiFont(size: 11, weight: .medium)
                            .foregroundStyle(Theme.textDim).monospacedDigit()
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
                        .uiFont(size: 10, weight: .semibold).foregroundStyle(Theme.amber)
                        .padding(.horizontal, 6).padding(.vertical, 1.5)
                        .background(RoundedRectangle(cornerRadius: 4).fill(Theme.amber.opacity(0.15)))
                }
                .buttonStyle(.plain).fixedSize()
                .help("The mate is waiting on a decision from you")
            }
            if let note {
                Text(note).uiFont(size: 10, weight: .medium).foregroundStyle(Theme.textFaint).fixedSize()
                    .help(note == "handing off…"
                          ? "This mission is getting its own mate, briefed from its plan and decisions. Until then the board's captain has it."
                          : "This mission has no mate of its own yet, so the board's captain runs it. Opening its tab again tries in a few minutes.")
            }
            Spacer(minLength: 4)
            if folded { foldedAction(cards: cards).fixedSize() }
            planButton.fixedSize()
            ShowOnBoardToggle(board: board, mission: mission, inFullView: inFullView, compact: true)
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
                    .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.accent)
                    .padding(.horizontal, 7).padding(.vertical, 2)
                    .background(RoundedRectangle(cornerRadius: 5).fill(Theme.accent.opacity(0.12)))
            }
            .buttonStyle(.plain)
            .help("Open its workbench in the Shipping Yard: \"\(canvas.title)\" and decisions side by side")
        } else {
            Button { send(Missions.canvasRequest(mission)) } label: {
                Label("Make plan canvas", systemImage: "rectangle.badge.plus")
                    .labelStyle(CompactLabelStyle(iconOnly: true))
                    .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.textDim)
                    .padding(.horizontal, 7).padding(.vertical, 2)
                    .background(RoundedRectangle(cornerRadius: 5).fill(Theme.cardHover))
            }
            .buttonStyle(.plain)
            .help("Ask the mate to draw this mission's plan on a canvas")
        }
    }

    /// Folded, the one thing the mission needs from the user stays in reach.
    @ViewBuilder private func foldedAction(cards: [Card]) -> some View {
        if mission.phase == .approve {
            Button("Review plan") { setFolded(false) }
                .buttonStyle(CardButtonStyle(prominent: true)).controlSize(.small)
        } else if mission.phase == .build, !mission.isReplanning,
                  let cw = Missions.continuableWave(mission, cards: cards, board: board), cw.needsContinue {
            Button(cw.isMultiStage ? "Continue W\(cw.wave)" : "Continue \(Mission.stageTag(cw.primaryStageIndex))") {
                if let message = store.continueMission(mission.id, boardID: board.id) { send(message) }
            }
            .buttonStyle(CardButtonStyle(prominent: true)).controlSize(.small)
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
            Text(mission.goal).uiFont(size: 11.5).foregroundStyle(Theme.textDim).lineLimit(2)
                .help(mission.goal)
            Button { withAnimation(Theme.snappy) { showDetails.toggle() } } label: {
                Label(detailsLabel, systemImage: showDetails ? "chevron.down" : "chevron.right")
                    .uiFont(size: 11, weight: .medium)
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
            Text(mission.autonomy.label + (mission.milestone.map { "  ·  \($0)" } ?? "") + "  ·  merging stays your call")
                .uiFont(size: 11).foregroundStyle(Theme.textFaint)
            MissionLinearRow(board: board, mission: mission)
            ForEach(mission.decisions) { d in
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(d.tag).uiFont(size: 10, weight: .bold, design: .monospaced).foregroundStyle(Theme.accent)
                    Text(d.answer).uiFont(size: 12).foregroundStyle(Theme.text)
                }
                .help(d.question)
            }
            if !mission.agentDefaults.isEmpty {
                Text("ASSUMED, NOT DECIDED").uiFont(size: 9.5, weight: .semibold).foregroundStyle(Theme.textFaint)
                    .padding(.top, 2)
                ForEach(mission.agentDefaults, id: \.self) { d in
                    Text("•  \(d)").uiFont(size: 11.5).foregroundStyle(Theme.textDim)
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
                    .uiFont(size: 11).foregroundStyle(Theme.textFaint)
            } else {
                HStack(spacing: 8) {
                    Toggle("Sync to Linear", isOn: Binding(
                        get: { mission.syncToLinear },
                        set: { store.setMissionLinearSync(boardID: board.id, missionID: mission.id, on: $0) }))
                        .toggleStyle(.switch).controlSize(.mini)
                        .uiFont(size: 11).foregroundStyle(Theme.textDim)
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
                    Text("Linear milestone: \(ml.pushedName) ↗").uiFont(size: 11).foregroundStyle(Theme.accent)
                }
                .buttonStyle(.plain).help("Open the project in Linear")
            } else {
                Text("Linear milestone: \(ml.pushedName)").uiFont(size: 11).foregroundStyle(Theme.textDim)
            }
        } else if mission.syncToLinear {
            Text("Not synced yet").uiFont(size: 11).foregroundStyle(Theme.textFaint)
                .help("The milestone is made once the mission reaches Build")
        } else {
            Text(mission.linearNote ?? "Sync is off").uiFont(size: 11)
                .foregroundStyle(mission.linearNote == nil ? Theme.textFaint : Theme.amber)
                .lineLimit(2)
        }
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
                .uiFont(size: 10.5, weight: .medium)
                .foregroundStyle(on ? Theme.green : Theme.textDim)
                .padding(.horizontal, 7).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: 5).fill(on ? Theme.green.opacity(0.12) : Theme.cardHover))
        }
        .buttonStyle(.plain)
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
                Image(systemName: "flag.fill").uiFont(size: 9).foregroundStyle(Theme.accent)
                Text(m.title).uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.text).lineLimit(1)
                Text("is paused").uiFont(size: 11).foregroundStyle(Theme.textDim)
                Spacer(minLength: 4)
                Button("Open mission", action: openMission)
                    .buttonStyle(.plain)
                    .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.textDim)
                    .help("Switch to the mission's own chat, to talk it through with its mate")
            }
            Text("\(prereqPrefix) \(prereqVerb) \(ask.previousMerged ? "merged" : "up for review"). Continue to \(headlineTarget)?")
                .uiFont(size: 13, weight: .semibold).foregroundStyle(Theme.text)
            VStack(alignment: .leading, spacing: 3) {
                ForEach(ask.stageIndices, id: \.self) { idx in
                    HStack(alignment: .firstTextBaseline, spacing: 5) {
                        if ask.isMultiStage {
                            StageWavePill(wave: ask.wave)
                        }
                        Text("\(Mission.stageTag(idx)): \(m.stages[idx].title)")
                            .uiFont(size: 12).foregroundStyle(Theme.textDim)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            if !ask.previousMerged && !prereqTags.isEmpty {
                Text("\(headlineTarget) depends on \(prereqTags), so dependent agents start once \(ask.prerequisiteIndices.count > 1 ? "those PRs merge" : "\(prereqTags)'s PR is merged"). Merging stays your call.")
                    .uiFont(size: 11).foregroundStyle(Theme.textDim)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Button(ask.isMultiStage ? "Continue to Wave \(ask.wave)" : "Continue to \(Mission.stageTag(ask.stageIndex))") {
                if let message = store.continueMission(m.id, boardID: board.id, startingCardIDs: agents.startingCardIDs) { send(message) }
            }
            .buttonStyle(CardButtonStyle(prominent: true))
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.accent.opacity(0.08)))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.accent.opacity(0.45), lineWidth: 1))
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
                Text("DECISION D\(mission.nextDecisionNumber)" + (question.blocks.map { "  ·  blocks \($0)" } ?? ""))
                    .uiFont(size: 9.5, weight: .bold).foregroundStyle(Theme.amber)
                    .lineLimit(2)
                Spacer(minLength: 4)
                if let queueBadge {
                    Text(queueBadge)
                        .uiFont(size: 9.5, weight: .semibold, design: .monospaced)
                        .foregroundStyle(Theme.textFaint)
                        .fixedSize()
                }
            }
            Text(question.question)
                .uiFont(size: 13, weight: .semibold).foregroundStyle(Theme.text)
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
                    .textFieldStyle(.roundedBorder).uiFont(size: 12)
                    .onSubmit { answer(typed, source: customRowCenter) }
                Button("Send") { answer(typed, source: customRowCenter) }
                    .buttonStyle(CardButtonStyle(prominent: true))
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
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.amber.opacity(0.08)))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.amber.opacity(0.45), lineWidth: 1))
        .onChange(of: question.id) { _, _ in
            showFullContext = false
            typed = ""
            optionCenters = [:]
        }
    }

    /// "Mission <title> asks", and Open: on the Board tab the card says which mission it's for.
    private func missionLine(_ open: @escaping () -> Void) -> some View {
        HStack(spacing: 6) {
            Image(systemName: "flag.fill").uiFont(size: 9).foregroundStyle(Theme.amber)
            Text(mission.title).uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.text).lineLimit(1)
            Text("asks").uiFont(size: 11).foregroundStyle(Theme.textDim)
            Spacer(minLength: 4)
            Button("Open mission", action: open)
                .buttonStyle(.plain)
                .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.textDim)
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
                            .font(.system(size: 8.5, weight: .bold))
                        Text(showFullContext ? "Hide background" : "Why this matters & concrete example")
                    }
                    .uiFont(size: 11, weight: .medium)
                    .foregroundStyle(Theme.textDim)
                }
                .buttonStyle(.plain)
                if showFullContext {
                    Text(context)
                        .uiFont(size: 11.5).foregroundStyle(Theme.textDim)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 9).padding(.vertical, 7)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(RoundedRectangle(cornerRadius: 7).fill(Theme.column.opacity(0.75)))
                        .overlay(alignment: .leading) {
                            RoundedRectangle(cornerRadius: 1).fill(Theme.amber.opacity(0.7)).frame(width: 2)
                                .padding(.vertical, 4)
                        }
                } else {
                    Text(context)
                        .uiFont(size: 11).foregroundStyle(Theme.textFaint)
                        .lineLimit(2)
                        .truncationMode(.tail)
                }
            }
        } else {
            Text(context)
                .uiFont(size: 11.5).foregroundStyle(Theme.textDim)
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
                    .uiFont(size: 10, weight: .bold, design: .monospaced)
                    .foregroundStyle(hovering ? Theme.amber : Theme.textDim)
                    .frame(width: 19, height: 19)
                    .background(RoundedRectangle(cornerRadius: 4.5)
                        .fill(hovering ? Theme.amber.opacity(0.18) : Theme.cardHover))
                    .overlay(RoundedRectangle(cornerRadius: 4.5)
                        .strokeBorder(hovering ? Theme.amber.opacity(0.6) : Theme.hairlineStrong, lineWidth: 0.75))
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(parsed.title)
                            .uiFont(size: 12, weight: .semibold)
                            .foregroundStyle(Theme.text)
                            .multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)
                        if parsed.recommended {
                            Text("Recommended")
                                .uiFont(size: 9.5, weight: .bold)
                                .foregroundStyle(Theme.green)
                                .padding(.horizontal, 5).padding(.vertical, 1)
                                .background(RoundedRectangle(cornerRadius: 4).fill(Theme.green.opacity(0.15)))
                                .fixedSize()
                        }
                    }
                    if let detail = parsed.detail {
                        Text(detail)
                            .uiFont(size: 11)
                            .foregroundStyle(Theme.textDim)
                            .multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 10).padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 8)
                .fill(hovering ? Theme.amber.opacity(0.11) : Theme.card))
            .overlay(RoundedRectangle(cornerRadius: 8)
                .strokeBorder(hovering ? Theme.amber.opacity(0.75) : Theme.hairlineStrong, lineWidth: 0.9))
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
                Text("Approve the plan?").uiFont(size: 13, weight: .semibold).foregroundStyle(Theme.text)
                if let rev = mission.planRevision {
                    Text("rev \(rev)")
                        .uiFont(size: 9.5, weight: .semibold, design: .monospaced)
                        .foregroundStyle(Theme.textFaint)
                        .padding(.horizontal, 5).padding(.vertical, 1.5)
                        .background(RoundedRectangle(cornerRadius: 4).fill(Theme.cardHover))
                }
                Spacer()
                verdictChip
            }
            if let plan = mission.plan, !plan.isEmpty {
                Text(plan).uiFont(size: 12).foregroundStyle(Theme.textDim)
                    .lineLimit(showWholePlan ? nil : 3).textSelection(.enabled)
                HStack(spacing: 10) {
                    if !hidesPlanLink, let canvas {
                        Button("Open Workbench") {
                            openMissionWorkbench(missionID: mission.id, canvasID: canvas.id, boardID: board.id,
                                                 hasMate: board.mate != nil, store: store)
                        }
                            .buttonStyle(.plain).uiFont(size: 11, weight: .medium).foregroundStyle(Theme.accent)
                            .help("Open \"\(canvas.title)\" in Mission Workbench")
                    }
                    Button(showWholePlan ? "Less" : "Show all") { showWholePlan.toggle() }
                        .buttonStyle(.plain).uiFont(size: 11, weight: .medium).foregroundStyle(Theme.textFaint)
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
                 ? "STAGES  ·  \(groups.count) WAVES  ·  UP TO \(Missions.maxParallelStages) IN PARALLEL"
                 : "STAGES  ·  ONE CARD AND ONE PR EACH")
                .uiFont(size: 9.5, weight: .semibold).foregroundStyle(Theme.textFaint)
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
                                    Text(Mission.stageTag(i)).uiFont(size: 10, weight: .bold, design: .monospaced).foregroundStyle(Theme.accent)
                                        .frame(width: 22, alignment: .leading)
                                    Text(st.title).uiFont(size: 12).foregroundStyle(Theme.text)
                                    Spacer(minLength: 4)
                                    if let size = st.size, !size.isEmpty {
                                        StageSizeChip(size: size)
                                    }
                                }
                                if !deps.isEmpty || !(st.writeScopes ?? []).isEmpty {
                                    StageDAGChips(deps: deps, writeScopes: st.writeScopes)
                                        .padding(.leading, showDAG ? 56 : 28)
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
            Text("THEN CLOSING CHECKS").uiFont(size: 9.5, weight: .semibold).foregroundStyle(Theme.textFaint)
            Text(Missions.closingChecks.joined(separator: "  ·  ")).uiFont(size: 11.5).foregroundStyle(Theme.textDim)
            if !mission.agentDefaults.isEmpty {
                Text("\(mission.agentDefaults.count) thing\(mission.agentDefaults.count == 1 ? " is" : "s are") still assumed, not decided. "
                     + "Approving accepts them.")
                    .uiFont(size: 11).foregroundStyle(Theme.amber)
            }
            TextField("What's missing? (for Keep planning)", text: $note)
                .textFieldStyle(.roundedBorder).uiFont(size: 12)
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    Button(approveTitle) { approve(overridePendingReview: false) }
                        .buttonStyle(CardButtonStyle(prominent: true))
                        .opacity(canPrimaryApprove ? 1 : 0.42)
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
                    Button("Keep planning") { keepPlanning() }.buttonStyle(CardButtonStyle())
                }
                if canApproveAnyway {
                    HStack(spacing: 8) {
                        Button("Approve anyway") { confirmApproveAnyway = true }
                            .buttonStyle(CardButtonStyle())
                        Text("Skip waiting for rev \(mission.planRevision ?? 1) review")
                            .uiFont(size: 10.5).foregroundStyle(Theme.textFaint)
                    }
                }
            }
            Text(footnote).uiFont(size: 11).foregroundStyle(Theme.textDim)
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.accent.opacity(0.6)))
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
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(Theme.amber)
                Text(mission.reviewRequestedAt != nil
                     ? "Waiting for the minion's 5-lens review (rev \(rev))…"
                     : "Minion review pending for rev \(rev)")
                    .uiFont(size: 11.5, weight: .semibold)
                    .foregroundStyle(Theme.amber)
            }
            Text("Primary Approve unlocks automatically once Product, Arch, Design, DevEx, and Security report. Use Approve anyway below if you want to skip waiting.")
                .uiFont(size: 11)
                .foregroundStyle(Theme.textDim)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 7).fill(Theme.amber.opacity(0.09)))
        .overlay(RoundedRectangle(cornerRadius: 7).strokeBorder(Theme.amber.opacity(0.38), lineWidth: 0.8))
    }

    @ViewBuilder private var verdictChip: some View {
        if let verdict = effectiveVerdict, mission.hasCompletedReviewForCurrentRevision || verdict == .blocked {
            let color = verdict == .pass ? Theme.green : verdict == .needsWork ? Theme.amber : Theme.red
            Text(verdict.label).uiFont(size: 10, weight: .bold).foregroundStyle(color)
                .padding(.horizontal, 7).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: 5).fill(color.opacity(0.15)))
        } else if waitingOnMinionReview {
            Text(mission.reviewRequestedAt != nil ? "Review running…" : "Awaiting review")
                .uiFont(size: 10, weight: .semibold).foregroundStyle(Theme.amber)
                .padding(.horizontal, 7).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: 5).fill(Theme.amber.opacity(0.14)))
        } else {
            Text(mission.reviewRequestedAt != nil ? "Review running…" : "Not reviewed")
                .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.textFaint)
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
                        .font(.system(size: 8.5, weight: .semibold))
                    Text("Proof stale")
                        .uiFont(size: 10, weight: .semibold)
                    Text(diff)
                        .uiFont(size: 9.5, weight: .medium, design: .monospaced)
                }
                .foregroundStyle(Theme.amber)
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: 5).fill(Theme.amber.opacity(0.15)))
                .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(Theme.amber.opacity(0.45), lineWidth: 0.75))
            } else {
                Label("proof", systemImage: "checkmark")
                    .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.green)
            }
        }
        .buttonStyle(.plain)
        .help(((staleDiff.map { "Proof stale (\($0)): commits were pushed after proof was recorded. " })
               ?? (stage.proofFromPR ? "From the PR description. " : "Recorded by the mate. "))
              + (stage.proof ?? ""))
        .popover(isPresented: $showing, arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 6) {
                Text("\(tag) proof · \(sourceSubtitle)")
                    .uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.textDim)
                if let diff = staleDiff {
                    HStack(spacing: 5) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .font(.system(size: 10, weight: .semibold))
                        Text("Proof stale (\(diff)) — commits pushed after proof was recorded.")
                            .uiFont(size: 11, weight: .medium)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .foregroundStyle(Theme.amber)
                    .padding(.horizontal, 8).padding(.vertical, 5)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: 6).fill(Theme.amber.opacity(0.12)))
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.amber.opacity(0.35), lineWidth: 0.75))
                }
                ScrollView {
                    Text(stage.proof ?? "").uiFont(size: 12).foregroundStyle(Theme.text)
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
        return VStack(alignment: .leading, spacing: 8) {
            if mission.isFrozen {
                HStack(spacing: 6) {
                    MissionDigestChip(mission: mission)
                    Spacer(minLength: 4)
                    if !mission.pendingAmendments.isEmpty {
                        Text("\(mission.pendingAmendments.count) amendment\(mission.pendingAmendments.count == 1 ? "" : "s") pending")
                            .uiFont(size: 9.5, weight: .semibold)
                            .foregroundStyle(Theme.amber)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: 4.5).fill(Theme.amber.opacity(0.14)))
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
                    .uiFont(size: 11.5, weight: .medium).foregroundStyle(Theme.amber)
            } else if let cw = nextWave {
                continueRow(cw, statuses: statuses)
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.accent.opacity(0.6)))
    }

    private func row(_ i: Int, _ st: MissionStage, wave: Int?, status: StageStatus, pr: PullRequestRef?, staleDiff: String?) -> some View {
        let deps = Missions.dependencyTags(of: i, in: mission)
        return VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                if let wave {
                    StageWavePill(wave: wave)
                }
                Text(Mission.stageTag(i)).uiFont(size: 10, weight: .bold, design: .monospaced).foregroundStyle(Theme.accent)
                    .frame(width: 22, alignment: .leading)
                Text(st.title).uiFont(size: 12).foregroundStyle(Theme.text).lineLimit(1)
                Spacer(minLength: 4)
                if let size = st.size, !size.isEmpty {
                    StageSizeChip(size: size)
                }
                if let pr {
                    Button { PRActions.open(pr.url) } label: {
                        HStack(spacing: 2) {
                            Text(verbatim: PRLogic.numberLabel(pr.number))
                            Image(systemName: "arrow.up.right").uiFont(size: 8, weight: .semibold)
                        }
                        .uiFont(size: 10.5, design: .monospaced)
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
                    Text("no proof").uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.red)
                }
                chip(status)
            }
            if !deps.isEmpty || !(st.writeScopes ?? []).isEmpty {
                StageDAGChips(deps: deps, writeScopes: st.writeScopes)
                    .padding(.leading, wave != nil ? 56 : 28)
            }
            if let staleDiff {
                StageProofBadge(stage: st, tag: Mission.stageTag(i), staleDiff: staleDiff)
                    .padding(.leading, wave != nil ? 56 : 28)
            }
        }
        .help(st.brief)
    }

    private func chip(_ status: StageStatus) -> some View {
        let color: Color = switch status {
        case .merged: Theme.green
        case .prOpen: Theme.accent
        case .working: Theme.amber
        case .notStarted: Theme.textFaint
        }
        return Text(status.label).uiFont(size: 10, weight: .semibold).foregroundStyle(color)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: 5).fill(color.opacity(0.15)))
    }

    @ViewBuilder private func continueRow(_ cw: Missions.ContinuableWave, statuses: [StageStatus]) -> some View {
        let unmergedPrereqs = cw.prerequisiteIndices.filter { statuses[$0] != .merged }
        let unmergedTags = unmergedPrereqs.map { Mission.stageTag($0) }.joined(separator: ", ")
        let readyNow = cw.stageIndices.filter { idx in
            Missions.prerequisites(of: idx, in: mission).allSatisfy { statuses[$0] == .merged }
        }
        if !cw.needsContinue {
            if cw.isMultiStage {
                let statusText: String = if unmergedPrereqs.isEmpty {
                    "Authorized Wave \(cw.wave) (\(cw.stageTagsLabel)) — up to \(Missions.maxParallelStages) run in parallel; remaining slots refill as siblings merge."
                } else if !readyNow.isEmpty {
                    "Authorized Wave \(cw.wave) (\(cw.stageTagsLabel)) — \(readyNow.map { Mission.stageTag($0) }.joined(separator: ", ")) can start now; remaining stages wait on \(unmergedTags) to merge."
                } else {
                    "Authorized Wave \(cw.wave) (\(cw.stageTagsLabel)); starts after \(unmergedTags) \(unmergedPrereqs.count > 1 ? "merge" : "merges")."
                }
                Text(statusText).uiFont(size: 11.5).foregroundStyle(Theme.textDim)
            } else {
                let tag = Mission.stageTag(cw.primaryStageIndex)
                Text("Asked the mate to start \(tag)"
                     + (unmergedPrereqs.isEmpty ? "." : "; it starts after \(unmergedTags) \(unmergedPrereqs.count > 1 ? "merge" : "merges")."))
                    .uiFont(size: 11.5).foregroundStyle(Theme.textDim)
            }
        } else {
            VStack(alignment: .leading, spacing: 4) {
                Button(cw.isMultiStage ? "Continue to Wave \(cw.wave) (\(cw.stageTagsLabel))" : "Continue to \(Mission.stageTag(cw.primaryStageIndex))") {
                    if let message = store.continueMission(mission.id, boardID: board.id, startingCardIDs: agents.startingCardIDs) { send(message) }
                }
                .buttonStyle(CardButtonStyle(prominent: true))
                if !unmergedPrereqs.isEmpty {
                    if cw.isMultiStage && !readyNow.isEmpty {
                        let readyTags = readyNow.map { Mission.stageTag($0) }.joined(separator: ", ")
                        let waitTags = cw.stageIndices.filter { !readyNow.contains($0) }.map { Mission.stageTag($0) }.joined(separator: ", ")
                        Text("One Continue authorizes all of Wave \(cw.wave): \(readyTags) starts immediately; \(waitTags) starts once \(unmergedTags) merges.")
                            .uiFont(size: 11).foregroundStyle(Theme.textDim)
                    } else if cw.isMultiStage {
                        Text("One Continue authorizes all of Wave \(cw.wave) (\(cw.stageTagsLabel)); starts once \(unmergedTags) \(unmergedPrereqs.count > 1 ? "merge" : "merges").")
                            .uiFont(size: 11).foregroundStyle(Theme.textDim)
                    } else {
                        Text("\(Mission.stageTag(cw.primaryStageIndex)) builds on \(unmergedTags), so it starts once \(unmergedPrereqs.count > 1 ? "those PRs merge" : "that PR is merged").")
                            .uiFont(size: 11).foregroundStyle(Theme.textDim)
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
                Text("Closing checks").uiFont(size: 13, weight: .semibold).foregroundStyle(Theme.text)
                Spacer()
                Text(runnerLabel).uiFont(size: 10.5).foregroundStyle(Theme.textFaint)
            }
            VStack(alignment: .leading, spacing: 10) {
                ForEach(MissionCheckKind.allCases, id: \.self) { kind in row(kind, mission.check(kind)) }
            }
            HStack(spacing: 8) {
                Button("Run checks again") { rerun() }.buttonStyle(CardButtonStyle())
                if mission.canFinishAnyway {
                    Button("Finish anyway") { confirmFinish = true }.buttonStyle(CardButtonStyle())
                }
            }
            Text(footnote).uiFont(size: 11).foregroundStyle(Theme.textFaint)
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.accent.opacity(0.6)))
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
                Text(kind.label).uiFont(size: 12, weight: .medium).foregroundStyle(Theme.text)
                Spacer(minLength: 4)
                if let by = check?.by, state == .passed || state == .failed {
                    Text("by the \(RunnerName.shown(by))").uiFont(size: 10.5).foregroundStyle(Theme.textFaint)
                }
                chip(state)
            }
            if let c = check, !c.summary.isEmpty {
                Text(c.summary).uiFont(size: 11.5, weight: .medium).foregroundStyle(Theme.text)
            }
            if let c = check {
                ForEach(c.findings, id: \.self) { f in
                    Text("•  \(f)").uiFont(size: 11.5).foregroundStyle(Theme.textDim)
                }
            }
        }
    }

    private func chip(_ state: MissionCheckState) -> some View {
        let (text, color): (String, Color) = switch state {
        case .pending: ("Starting…", Theme.textFaint)
        case .running: ("Running…", Theme.amber)
        case .passed: ("PASS", Theme.green)
        case .failed: ("FAIL", Theme.red)
        }
        return Text(text).uiFont(size: 10, weight: .bold).foregroundStyle(color)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: 5).fill(color.opacity(0.15)))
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
            .uiFont(size: 9.5, weight: .bold, design: .monospaced)
            .foregroundStyle(Theme.accent)
            .padding(.horizontal, 5).padding(.vertical, 1.5)
            .background(RoundedRectangle(cornerRadius: 4).fill(Theme.accent.opacity(0.14)))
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
                .uiFont(size: 10, weight: .bold)
                .foregroundStyle(Theme.textDim)
            if stageCount > 1 {
                Text("\(stageCount) parallel")
                    .uiFont(size: 9.5, weight: .semibold)
                    .foregroundStyle(Theme.green)
                    .padding(.horizontal, 5).padding(.vertical, 1)
                    .background(RoundedRectangle(cornerRadius: 4).fill(Theme.green.opacity(0.13)))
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
            .uiFont(size: 9.5, weight: .semibold, design: .monospaced)
            .foregroundStyle(Theme.textFaint)
            .padding(.horizontal, 4.5).padding(.vertical, 1)
            .background(RoundedRectangle(cornerRadius: 4).fill(Theme.cardHover))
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
                HStack(spacing: 2.5) {
                    Image(systemName: "arrow.turn.down.right")
                        .font(.system(size: 7.5, weight: .semibold))
                    Text(deps.joined(separator: ", "))
                }
                .uiFont(size: 9.5, weight: .semibold, design: .monospaced)
                .foregroundStyle(Theme.amber)
                .padding(.horizontal, 5).padding(.vertical, 1.5)
                .background(RoundedRectangle(cornerRadius: 4).fill(Theme.amber.opacity(0.12)))
                .fixedSize()
                .help("Depends on: \(deps.joined(separator: ", "))")
            }
            ForEach(shownScopes, id: \.self) { scope in
                Text(Self.shortScope(scope))
                    .uiFont(size: 9.5, weight: .medium, design: .monospaced)
                    .foregroundStyle(Theme.textDim)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .padding(.horizontal, 5).padding(.vertical, 1.5)
                    .background(RoundedRectangle(cornerRadius: 4).fill(Theme.cardHover))
                    .help("Write scope: \(scope)")
            }
            if overflow > 0 {
                Text("+\(overflow)")
                    .uiFont(size: 9.5, weight: .semibold, design: .monospaced)
                    .foregroundStyle(Theme.textFaint)
                    .padding(.horizontal, 4).padding(.vertical, 1.5)
                    .background(RoundedRectangle(cornerRadius: 4).fill(Theme.cardHover))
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
                    .uiFont(size: 9.5, weight: .semibold).foregroundStyle(Theme.textFaint)
                Spacer(minLength: 4)
                if !summary.isEmpty {
                    Text(summary)
                        .uiFont(size: 9.5, weight: .medium).foregroundStyle(Theme.textDim)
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
        let (icon, color): (String, Color) = switch status {
        case .covered: ("checkmark.circle.fill", Theme.green)
        case .nothingFound: ("minus.circle", Theme.textDim)
        case .notSearched: ("exclamationmark.triangle.fill", Theme.amber)
        case nil: ("circle.dashed", Theme.textFaint)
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
                    .font(.system(size: 9.5, weight: .semibold))
                    .foregroundStyle(color)
                Text(lens.shortLabel)
                    .uiFont(size: 10.5, weight: .medium)
                    .foregroundStyle(coverage == nil ? Theme.textFaint : Theme.text)
                    .lineLimit(1)
                Spacer(minLength: 2)
                Text(trailing)
                    .uiFont(size: 9.5, weight: .semibold, design: .monospaced)
                    .foregroundStyle(color)
            }
            .padding(.horizontal, 7).padding(.vertical, 4)
            .frame(maxWidth: .infinity)
            .background(RoundedRectangle(cornerRadius: 6).fill(color.opacity(coverage == nil ? 0.05 : 0.10)))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(color.opacity(coverage == nil ? 0.18 : 0.30), lineWidth: 0.75))
        }
        .buttonStyle(.plain)
        .popover(isPresented: Binding(
            get: { inspectedLens == lens },
            set: { if !$0 { inspectedLens = nil } }
        ), arrowEdge: .bottom) {
            if let cov = coverage {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 6) {
                        Image(systemName: lens.systemImage).uiFont(size: 11).foregroundStyle(color)
                        Text(lens.label).uiFont(size: 12, weight: .semibold).foregroundStyle(Theme.text)
                        Spacer()
                        Text(cov.status.label)
                            .uiFont(size: 9.5, weight: .bold)
                            .foregroundStyle(color)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: 4).fill(color.opacity(0.14)))
                    }
                    if let reason = cov.limitReason, !reason.isEmpty {
                        Text(reason)
                            .uiFont(size: 11.5).foregroundStyle(Theme.amber)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if !cov.citations.isEmpty {
                        Text("CITATIONS")
                            .uiFont(size: 9, weight: .bold).foregroundStyle(Theme.textFaint)
                        ForEach(cov.citations, id: \.self) { cite in
                            Text("•  \(cite)")
                                .uiFont(size: 11, design: .monospaced)
                                .foregroundStyle(Theme.text)
                                .textSelection(.enabled)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    } else if cov.status == .nothingFound {
                        Text("Searched with no affected items found.")
                            .uiFont(size: 11.5).foregroundStyle(Theme.textDim)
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
                        .font(.system(size: 8.5, weight: .semibold))
                    Text(amended ? "amended" : "frozen")
                        .uiFont(size: 9.5, weight: .semibold)
                    Text(MissionPlanDigest.short(eff))
                        .uiFont(size: 9.5, weight: .bold, design: .monospaced)
                }
                .foregroundStyle(color)
                .padding(.horizontal, 6).padding(.vertical, 2.5)
                .background(RoundedRectangle(cornerRadius: 5).fill(color.opacity(0.13)))
                .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(color.opacity(0.35), lineWidth: 0.75))
            }
            .buttonStyle(.plain)
            .fixedSize()
            .help("Plan frozen at approval. Click to inspect original and effective SHA-256 digests.")
            .popover(isPresented: $showing, arrowEdge: .bottom) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("FROZEN PLAN DIGESTS (v\(MissionPlanDigest.currentDigestVersion))")
                        .uiFont(size: 9.5, weight: .bold).foregroundStyle(Theme.textFaint)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Original (immutable)")
                            .uiFont(size: 10, weight: .semibold).foregroundStyle(Theme.textDim)
                        Text(orig)
                            .uiFont(size: 10.5, design: .monospaced).foregroundStyle(Theme.text)
                            .textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        let approvedCount = mission.allAmendments.filter { $0.status == .approved }.count
                        Text(amended
                             ? "Effective (\(approvedCount) approved amendment\(approvedCount == 1 ? "" : "s"))"
                             : "Effective (matches original)")
                            .uiFont(size: 10, weight: .semibold).foregroundStyle(amended ? Theme.accent : Theme.green)
                        Text(eff)
                            .uiFont(size: 10.5, design: .monospaced).foregroundStyle(Theme.text)
                            .textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if let frozenAt = mission.frozenAt {
                        Text("Frozen \(frozenAt.formatted(date: .abbreviated, time: .shortened))")
                            .uiFont(size: 10.5).foregroundStyle(Theme.textFaint)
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
            ? Theme.amber
            : (freshPassingCount == activeCount && activeCount > 0 ? Theme.green : Theme.textDim)
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                Text("ACCEPTANCE CHAIN")
                    .uiFont(size: 9.5, weight: .semibold).foregroundStyle(Theme.textFaint)
                Spacer(minLength: 4)
                Text("\(freshPassingCount)/\(activeCount) passing"
                     + (staleCount > 0 ? " · \(staleCount) stale" : "")
                     + (supersededCount > 0 ? " · \(supersededCount) superseded" : ""))
                    .uiFont(size: 9.5, weight: .semibold, design: .monospaced)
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
        let (icon, color): (String, Color) = switch item.status {
        case .passing:
            isStale ? ("exclamationmark.triangle.fill", Theme.amber) : ("checkmark.circle.fill", Theme.green)
        case .failing: ("circle", Theme.amber)
        case .superseded: ("arrow.uturn.right.circle", Theme.textFaint)
        }
        return VStack(alignment: .leading, spacing: 2.5) {
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                Image(systemName: icon)
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(color)
                Text(item.id)
                    .uiFont(size: 10, weight: .bold, design: .monospaced)
                    .foregroundStyle(color)
                    .fixedSize()
                Text(item.stageTag)
                    .uiFont(size: 9, weight: .bold, design: .monospaced)
                    .foregroundStyle(Theme.accent)
                    .padding(.horizontal, 4).padding(.vertical, 1)
                    .background(RoundedRectangle(cornerRadius: 3.5).fill(Theme.accent.opacity(0.12)))
                    .fixedSize()
                Text(item.text)
                    .uiFont(size: 11.5)
                    .foregroundStyle(item.status == .superseded ? Theme.textFaint : Theme.text)
                    .strikethrough(item.status == .superseded)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 2)
                if let staleDiff, isStale {
                    Text("Stale · \(staleDiff)")
                        .uiFont(size: 9, weight: .semibold, design: .monospaced)
                        .foregroundStyle(Theme.amber)
                        .padding(.horizontal, 4.5).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: 3.5).fill(Theme.amber.opacity(0.15)))
                        .fixedSize()
                        .help("PR HEAD advanced past verified proof SHA (\(staleDiff)) — re-verify \(item.id)")
                } else if item.status == .passing, let sha = item.proofHeadSHA, !sha.isEmpty {
                    Text(MissionStage.shortSHA(sha))
                        .uiFont(size: 9, weight: .semibold, design: .monospaced)
                        .foregroundStyle(Theme.green)
                        .padding(.horizontal, 4.5).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: 3.5).fill(Theme.green.opacity(0.12)))
                        .fixedSize()
                        .help("Verified at commit \(sha)")
                } else if item.status == .superseded, let rep = item.supersededBy {
                    Text("→ \(rep)")
                        .uiFont(size: 9, weight: .semibold, design: .monospaced)
                        .foregroundStyle(Theme.textFaint)
                        .padding(.horizontal, 4.5).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: 3.5).fill(Theme.cardHover))
                        .fixedSize()
                }
            }
            if item.status == .passing, let ev = item.evidence, !ev.isEmpty {
                Text(isStale ? "Stale proof: \(ev)" : ev)
                    .uiFont(size: 10.5)
                    .foregroundStyle(isStale ? Theme.amber.opacity(0.95) : Theme.green.opacity(0.9))
                    .lineLimit(2)
                    .padding(.leading, 18)
            } else if item.status == .failing {
                Text("Proof: \(item.proofSignal)")
                    .uiFont(size: 10.5)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(2)
                    .padding(.leading, 18)
            }
        }
        .padding(.horizontal, 7).padding(.vertical, 5)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 6).fill(isStale ? Theme.amber.opacity(0.06) : Theme.column.opacity(0.55)))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(
            isStale ? Theme.amber.opacity(0.45) : (item.status == .passing ? Theme.green.opacity(0.25) : Theme.hairline),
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
        VStack(alignment: .leading, spacing: 6) {
            Button {
                withAnimation(Theme.snappy) { expanded.toggle() }
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: expanded ? "chevron.down" : "chevron.right")
                        .font(.system(size: 8.5, weight: .bold))
                        .foregroundStyle(Theme.textFaint)
                    Text(headerTitle.uppercased())
                        .uiFont(size: 9.5, weight: .semibold)
                        .foregroundStyle(Theme.textDim)
                    if !mission.pendingAmendments.isEmpty {
                        Text("\(mission.pendingAmendments.count) PENDING")
                            .uiFont(size: 8.5, weight: .bold)
                            .foregroundStyle(Theme.amber)
                            .padding(.horizontal, 5).padding(.vertical, 1)
                            .background(RoundedRectangle(cornerRadius: 3.5).fill(Theme.amber.opacity(0.15)))
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if expanded {
                ForEach(mission.allAmendments) { amendment in
                    amendmentCard(amendment)
                }
                if !mission.allEscapes.isEmpty {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("ESCAPES")
                            .uiFont(size: 9, weight: .bold).foregroundStyle(Theme.textFaint)
                        ForEach(mission.allEscapes) { esc in
                            HStack(alignment: .firstTextBaseline, spacing: 5) {
                                Text(esc.stageTag)
                                    .uiFont(size: 9.5, weight: .bold, design: .monospaced)
                                    .foregroundStyle(Theme.accent)
                                Text(esc.kind.label.uppercased())
                                    .uiFont(size: 8.5, weight: .bold)
                                    .foregroundStyle(escapeColor(esc.kind))
                                    .padding(.horizontal, 4.5).padding(.vertical, 1)
                                    .background(RoundedRectangle(cornerRadius: 3.5).fill(escapeColor(esc.kind).opacity(0.14)))
                                Text(esc.description)
                                    .uiFont(size: 11)
                                    .foregroundStyle(Theme.textDim)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            .padding(.horizontal, 7).padding(.vertical, 4)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(RoundedRectangle(cornerRadius: 6).fill(Theme.column.opacity(0.5)))
                        }
                    }
                }
            }
        }
        .onChange(of: mission.pendingAmendments.count) { oldCount, newCount in
            if newCount > oldCount { expanded = true }
        }
    }

    private func escapeColor(_ kind: MissionEscapeKind) -> Color {
        switch kind {
        case .scope: Theme.amber
        case .design: Theme.accent
        case .plan: Theme.red
        }
    }

    private func amendmentCard(_ a: MissionAmendment) -> some View {
        let color: Color = switch a.status {
        case .pending: Theme.amber
        case .approved: Theme.green
        case .rejected: Theme.red
        }
        return VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 5) {
                Text("AMENDMENT #\(a.seq)")
                    .uiFont(size: 9.5, weight: .bold, design: .monospaced)
                    .foregroundStyle(color)
                ForEach(a.affectedStages, id: \.self) { tag in
                    Text(tag)
                        .uiFont(size: 9, weight: .bold, design: .monospaced)
                        .foregroundStyle(Theme.accent)
                        .padding(.horizontal, 4).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: 3.5).fill(Theme.accent.opacity(0.12)))
                }
                Spacer(minLength: 4)
                Text(a.status.label.uppercased())
                    .uiFont(size: 9, weight: .bold)
                    .foregroundStyle(color)
                    .padding(.horizontal, 5).padding(.vertical, 1.5)
                    .background(RoundedRectangle(cornerRadius: 4).fill(color.opacity(0.15)))
            }
            Text(a.summary)
                .uiFont(size: 11.5, weight: .semibold).foregroundStyle(Theme.text)
                .fixedSize(horizontal: false, vertical: true)
            Text(a.reason)
                .uiFont(size: 11).foregroundStyle(Theme.textDim)
                .fixedSize(horizontal: false, vertical: true)
            if let supersedes = a.supersedesAC, !supersedes.isEmpty {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(supersedes) { s in
                        HStack(alignment: .firstTextBaseline, spacing: 4) {
                            Text("\(s.id) → \(s.replacementID)")
                                .uiFont(size: 9.5, weight: .bold, design: .monospaced)
                                .foregroundStyle(Theme.accent)
                            Text("(\(s.stageTag)) \(s.replacementText)")
                                .uiFont(size: 10.5).foregroundStyle(Theme.textDim)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
                .padding(.horizontal, 6).padding(.vertical, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 5).fill(Theme.cardHover.opacity(0.7)))
            }
            if let briefs = a.updatedBriefs, !briefs.isEmpty {
                let tags = briefs.map(\.stageTag).joined(separator: ", ")
                Text("Updates frozen brief for: \(tags)")
                    .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.textDim)
            }
            if a.status == .pending {
                HStack(spacing: 6) {
                    Button("Approve Amendment") {
                        resolve(seq: a.seq, approved: true)
                    }
                    .buttonStyle(CardButtonStyle(prominent: true))
                    Button("Reject") {
                        resolve(seq: a.seq, approved: false)
                    }
                    .buttonStyle(CardButtonStyle())
                }
                .padding(.top, 2)
            }
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 8).fill(color.opacity(a.status == .pending ? 0.08 : 0.05)))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(color.opacity(a.status == .pending ? 0.45 : 0.25), lineWidth: 0.9))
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

    private func verdictColor(_ verdict: MissionVerdict) -> Color {
        switch verdict {
        case .pass: Theme.green
        case .needsWork: Theme.amber
        case .blocked: Theme.red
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
                     + (rev.map { "  ·  REV \($0)" } ?? ""))
                    .uiFont(size: 9.5, weight: .semibold)
                    .foregroundStyle(Theme.textFaint)
                Spacer(minLength: 4)
                if review.effectiveVerdict != review.verdict {
                    let c = verdictColor(review.effectiveVerdict)
                    Text("rolled up from \(review.verdict.label)")
                        .uiFont(size: 9, weight: .semibold)
                        .foregroundStyle(c)
                        .padding(.horizontal, 5).padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: 4).fill(c.opacity(0.13)))
                }
            }

            Text(review.summary)
                .uiFont(size: 12, weight: .medium)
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
                            .uiFont(size: 10)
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
                            .uiFont(size: 9, weight: .bold)
                            .foregroundStyle(Theme.textFaint)
                    }
                    ForEach(review.findings, id: \.self) { finding in
                        Text("•  \(finding)")
                            .uiFont(size: 11.5)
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
        let color = verdictColor(item.verdict)
        let isSelected = selectedLens == item.lens
        return Button {
            withAnimation(Theme.snappy) {
                selectedLens = isSelected ? nil : item.lens
            }
        } label: {
            HStack(spacing: 3) {
                Image(systemName: verdictIcon(item.verdict))
                    .font(.system(size: 8.5, weight: .semibold))
                    .foregroundStyle(color)
                Text(item.lens.shortLabel)
                    .uiFont(size: 10, weight: isSelected ? .bold : .semibold)
                    .foregroundStyle(isSelected ? Theme.text : color)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
            .padding(.horizontal, 5).padding(.vertical, 4)
            .frame(maxWidth: .infinity)
            .background(RoundedRectangle(cornerRadius: 6).fill(color.opacity(isSelected ? 0.22 : 0.11)))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(
                color.opacity(isSelected ? 0.85 : 0.32),
                lineWidth: isSelected ? 1.25 : 0.75
            ))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help("\(item.lens.label): \(item.verdict.label) — \(item.summary)")
    }

    private func lensDetailBox(_ detail: MissionLensVerdict) -> some View {
        let color = verdictColor(detail.verdict)
        return VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                Image(systemName: detail.lens.systemImage)
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(color)
                Text(detail.lens.label)
                    .uiFont(size: 11.5, weight: .semibold)
                    .foregroundStyle(Theme.text)
                Text(detail.verdict.label)
                    .uiFont(size: 9, weight: .bold)
                    .foregroundStyle(color)
                    .padding(.horizontal, 5).padding(.vertical, 1.5)
                    .background(RoundedRectangle(cornerRadius: 4).fill(color.opacity(0.16)))
                Spacer(minLength: 4)
                Button {
                    withAnimation(Theme.snappy) { selectedLens = nil }
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 8.5, weight: .bold))
                        .foregroundStyle(Theme.textFaint)
                        .padding(3)
                }
                .buttonStyle(.plain)
                .help("Collapse lens findings")
            }
            Text(detail.summary)
                .uiFont(size: 11.5, weight: .medium)
                .foregroundStyle(Theme.text)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
            if !detail.findings.isEmpty {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(detail.findings, id: \.self) { finding in
                        Text("•  \(finding)")
                            .uiFont(size: 11)
                            .foregroundStyle(Theme.textDim)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                }
            } else {
                Text("No issues raised for this lens.")
                    .uiFont(size: 10.5)
                    .foregroundStyle(Theme.textFaint)
            }
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 7).fill(color.opacity(0.08)))
        .overlay(RoundedRectangle(cornerRadius: 7).strokeBorder(color.opacity(0.38), lineWidth: 0.85))
    }

    private func disagreementsCallout(_ items: [String]) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 5) {
                Image(systemName: "arrow.left.arrow.right")
                    .font(.system(size: 9, weight: .bold))
                    .foregroundStyle(Theme.amber)
                Text("LENS DISAGREEMENTS  ·  \(items.count)")
                    .uiFont(size: 9.5, weight: .bold)
                    .foregroundStyle(Theme.amber)
            }
            ForEach(items, id: \.self) { item in
                Text("•  \(item)")
                    .uiFont(size: 11)
                    .foregroundStyle(Theme.text)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 7).fill(Theme.amber.opacity(0.11)))
        .overlay(RoundedRectangle(cornerRadius: 7).strokeBorder(Theme.amber.opacity(0.45), lineWidth: 0.9))
    }
}
