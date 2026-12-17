import SwiftUI

/// The row of tabs above the mate chat: the board's chat, each open mission, and, at the end, Mates (the board's
/// message board). Each mission's tab shows its own mate's chat once it has one (`MissionMates.chatRoute`); a mission
/// from before mission mates is handed to its own mate the first time its tab opens. See docs/missions.md.
struct MissionTabs: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var selected: UUID?
    /// The Mates section is open (no conversation tab is selected then).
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
                Text("Mates")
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
        .help("The message board: what the mission mates and the board's mate tell each other. You can write to any of them.")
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
    /// In the full view "Show on board" goes back to the board.
    var inFullView = false
    /// The most the scrolling part may take (about a third of the panel).
    var maxBodyHeight: CGFloat = 300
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
            let proposals = board.allMissions.filter { $0.phase == .proposed }
            if !proposals.isEmpty {
                ScrollView {
                    VStack(spacing: 8) {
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

    /// What the selected mission's cards send goes to the mission's own mate, else to the board's mate (`send`).
    private func missionSend(_ m: Mission) -> (String) -> Void {
        let boardSend = send, boardID = board.id, store = store, missionID = m.id
        return { text in
            Task { await MissionMates.send(text, missionID: missionID, boardID: boardID, store: store, fallback: { boardSend($0) }) }
        }
    }
}

/// Opens a mission's canvas in the docked panel's Canvas tab (leaving the full view for it).
@MainActor
private func openMissionCanvas(_ id: String, boardID: UUID, store: AppStore) {
    withAnimation(Theme.snappy) {
        store.updateMatePanel(for: boardID) { state in
            state.canvasID = id
            state.tab = .canvas
            if state.fullView { state.fullView = false; state.isOpen = true }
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

    /// The mission gets its own mate, which is told the user started it (the board's mate is, if it can't start).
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
/// it is still on the board's mate, and "Open plan" (its canvas). Folding hides everything below the line.
private struct MissionHeader: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    var inFullView = false
    /// "handing off…" or "with board mate" while the mission has no mate of its own.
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
                          ? "This mission is getting its own mate, briefed from its plan and decisions. Until then the board's mate has it."
                          : "This mission has no mate of its own yet, so the board's mate runs it. Opening its tab again tries in a few minutes.")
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

    /// "Open plan": the mission's canvas, or a way to ask the mate for one.
    @ViewBuilder private var planButton: some View {
        if let canvas {
            Button { openMissionCanvas(canvas.id, boardID: board.id, store: store) } label: {
                Label("Open plan", systemImage: "rectangle.on.rectangle")
                    .labelStyle(CompactLabelStyle(iconOnly: false))
                    .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.accent)
                    .padding(.horizontal, 7).padding(.vertical, 2)
                    .background(RoundedRectangle(cornerRadius: 5).fill(Theme.accent.opacity(0.12)))
            }
            .buttonStyle(.plain)
            .help("Open \"\(canvas.title)\": the mission's plan at a glance")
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
                  let i = Missions.continuable(mission, cards: cards, board: board), mission.stages[i].continuedAt == nil {
            Button("Continue \(Mission.stageTag(i))") {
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
private struct MissionLinearRow: View {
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
            if let s = ml.url, let url = URL(string: s) {
                Button { NSWorkspace.shared.open(url) } label: {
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

/// "Show on board": filters the board to the mission's cards, or stops. In the full view it also goes back to the
/// board, to show them.
private struct ShowOnBoardToggle: View {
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

/// One decision the mate is waiting on: options as buttons, or the user's own words. Answering numbers it (D1, D2, ...)
/// and tells the mate.
private struct DecisionCard: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    var question: MissionQuestion
    var send: (String) -> Void
    @State private var typed = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("DECISION D\(mission.nextDecisionNumber)  ·  needs you" + (question.blocks.map { "  ·  blocks \($0)" } ?? ""))
                .uiFont(size: 9.5, weight: .semibold).foregroundStyle(Theme.amber)
            Text(question.question).uiFont(size: 13, weight: .medium).foregroundStyle(Theme.text)
            if let c = question.context { Text(c).uiFont(size: 11.5).foregroundStyle(Theme.textDim) }
            if !question.options.isEmpty {
                HStack(spacing: 6) {
                    ForEach(question.options, id: \.self) { o in
                        Button(o) { answer(o) }.buttonStyle(CardButtonStyle())
                    }
                }
            }
            HStack(spacing: 6) {
                TextField("Reply in your own words…", text: $typed)
                    .textFieldStyle(.roundedBorder).uiFont(size: 12)
                    .onSubmit { answer(typed) }
                Button("Send") { answer(typed) }.buttonStyle(CardButtonStyle(prominent: true))
                    .disabled(typed.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.amber.opacity(0.10)))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.amber.opacity(0.5)))
    }

    private func answer(_ text: String) {
        var made: MissionDecision?
        var updated = mission
        store.updateMissions(boardID: board.id) { list in
            guard let i = list.firstIndex(where: { $0.id == mission.id }) else { return }
            made = list[i].answer(question.id, with: text)
            updated = list[i]
        }
        guard let made else { return }
        send(Missions.answerMessage(updated, made))
    }
}

/// Approve: the plan as stages, the vet pass's verdict and the closing checks. Approving makes one card per stage;
/// Keep planning sends it back to the mate.
private struct ApproveCard: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var mission: Mission
    var send: (String) -> Void
    @State private var note = ""
    @State private var showWholePlan = false

    private var canvas: MateCanvas? {
        mission.canvasID.flatMap { id in board.boardCanvases.first { $0.id == id } }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Approve the plan?").uiFont(size: 13, weight: .semibold).foregroundStyle(Theme.text)
                Spacer()
                verdictChip
            }
            if let plan = mission.plan, !plan.isEmpty {
                Text(plan).uiFont(size: 12).foregroundStyle(Theme.textDim)
                    .lineLimit(showWholePlan ? nil : 3).textSelection(.enabled)
                HStack(spacing: 10) {
                    if let canvas {
                        Button("Open plan") { openMissionCanvas(canvas.id, boardID: board.id, store: store) }
                            .buttonStyle(.plain).uiFont(size: 11, weight: .medium).foregroundStyle(Theme.accent)
                            .help("Open \"\(canvas.title)\": the whole plan, drawn")
                    }
                    Button(showWholePlan ? "Less" : "Show all") { showWholePlan.toggle() }
                        .buttonStyle(.plain).uiFont(size: 11, weight: .medium).foregroundStyle(Theme.textFaint)
                }
            }
            if let r = mission.review {
                VStack(alignment: .leading, spacing: 3) {
                    Text("REVIEW BY THE \(r.by.uppercased())").uiFont(size: 9.5, weight: .semibold).foregroundStyle(Theme.textFaint)
                    Text(r.summary).uiFont(size: 12, weight: .medium).foregroundStyle(Theme.text)
                    ForEach(r.findings, id: \.self) { f in
                        Text("•  \(f)").uiFont(size: 11.5).foregroundStyle(Theme.textDim)
                    }
                }
            }
            Text("STAGES  ·  ONE CARD AND ONE PR EACH").uiFont(size: 9.5, weight: .semibold).foregroundStyle(Theme.textFaint)
            VStack(alignment: .leading, spacing: 4) {
                ForEach(Array(mission.stages.enumerated()), id: \.element.id) { i, st in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(Mission.stageTag(i)).uiFont(size: 10, weight: .bold, design: .monospaced).foregroundStyle(Theme.accent)
                            .frame(width: 22, alignment: .leading)
                        Text(st.title).uiFont(size: 12).foregroundStyle(Theme.text)
                    }
                    .help(st.brief)
                }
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
            HStack(spacing: 8) {
                Button(approveTitle) { approve() }.buttonStyle(CardButtonStyle(prominent: true)).disabled(!mission.canApprove)
                Button("Keep planning") { keepPlanning() }.buttonStyle(CardButtonStyle())
            }
            Text(footnote).uiFont(size: 11).foregroundStyle(Theme.textDim)
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.accent.opacity(0.6)))
    }

    private var approveTitle: String {
        "Approve and make \(mission.stages.count) card\(mission.stages.count == 1 ? "" : "s")"
    }

    private var footnote: String {
        if mission.review?.verdict == .blocked { return "The review blocked this plan. Keep planning to fix it." }
        return board.isLinear ? "The cards sync to Linear as issues. Merging stays your call." : "Merging stays your call."
    }

    @ViewBuilder private var verdictChip: some View {
        if let r = mission.review {
            let color = r.verdict == .pass ? Theme.green : r.verdict == .needsWork ? Theme.amber : Theme.red
            Text(r.verdict.label).uiFont(size: 10, weight: .bold).foregroundStyle(color)
                .padding(.horizontal, 7).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: 5).fill(color.opacity(0.15)))
        } else {
            Text(mission.reviewRequestedAt != nil ? "Review running…" : "Not reviewed")
                .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.textFaint)
        }
    }

    private func approve() {
        guard let done = store.approveMission(mission.id, boardID: board.id) else { return }
        send(Missions.approvedMessage(done.mission, cards: done.cards))
    }

    private func keepPlanning() {
        guard let back = store.keepPlanning(mission.id, boardID: board.id) else { return }
        let text = note.trimmingCharacters(in: .whitespacesAndNewlines)
        note = ""
        send(Missions.keepPlanningMessage(back, note: text.isEmpty ? nil : text))
    }
}


/// A stage's proof on the Build card: "proof", or "proof · from PR" when Clawban took it from the PR description. Hover
/// shows the text; a click opens it in a popover, where it can be read whole and copied.
private struct StageProofBadge: View {
    var stage: MissionStage
    var tag: String
    @State private var showing = false

    var body: some View {
        Button { showing.toggle() } label: {
            Label("proof", systemImage: "checkmark")
                .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.green)
        }
        .buttonStyle(.plain)
        .help((stage.proofFromPR ? "From the PR description. " : "Recorded by the mate. ") + (stage.proof ?? ""))
        .popover(isPresented: $showing, arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 6) {
                Text("\(tag) proof" + (stage.proofFromPR ? " · from the PR description" : " · recorded by the mate"))
                    .uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.textDim)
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
private struct BuildCard: View {
    @Environment(AppStore.self) private var store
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
        let next = Missions.continuable(mission, statuses: statuses)
        return VStack(alignment: .leading, spacing: 8) {
            VStack(alignment: .leading, spacing: 5) {
                ForEach(Array(mission.stages.enumerated()), id: \.element.id) { i, st in
                    let stageCard = st.cardID.flatMap { stageCardsByID[$0] }
                    row(i, st, statuses[i], pr: Missions.pullRequest(of: stageCard))
                }
            }
            if mission.isReplanning {
                Label("Waiting on your decision", systemImage: "questionmark.bubble")
                    .uiFont(size: 11.5, weight: .medium).foregroundStyle(Theme.amber)
            } else if let i = next {
                continueRow(i, previous: statuses[i - 1])
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(Theme.card))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.accent.opacity(0.6)))
    }

    private func row(_ i: Int, _ st: MissionStage, _ status: StageStatus, pr: PullRequestRef?) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(Mission.stageTag(i)).uiFont(size: 10, weight: .bold, design: .monospaced).foregroundStyle(Theme.accent)
                .frame(width: 22, alignment: .leading)
            Text(st.title).uiFont(size: 12).foregroundStyle(Theme.text).lineLimit(1)
            Spacer(minLength: 4)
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
            if st.hasProof {
                StageProofBadge(stage: st, tag: Mission.stageTag(i))
            } else if status == .prOpen || status == .merged {
                Text("no proof").uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.red)
            }
            chip(status)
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

    @ViewBuilder private func continueRow(_ i: Int, previous: StageStatus) -> some View {
        let tag = Mission.stageTag(i)
        if mission.stages[i].continuedAt != nil {
            Text("Asked the mate to start \(tag)"
                 + (previous == .merged ? "." : "; it starts after \(Mission.stageTag(i - 1)) merges."))
                .uiFont(size: 11.5).foregroundStyle(Theme.textDim)
        } else {
            VStack(alignment: .leading, spacing: 4) {
                Button("Continue to \(tag)") {
                    if let message = store.continueMission(mission.id, boardID: board.id) { send(message) }
                }
                .buttonStyle(CardButtonStyle(prominent: true))
                if previous != .merged {
                    Text("\(tag) builds on \(Mission.stageTag(i - 1)), so it starts once that PR is merged.")
                        .uiFont(size: 11).foregroundStyle(Theme.textDim)
                }
            }
        }
    }
}

/// Checks: the performance sweep and the bug sweep, each with its state, summary and findings and who ran it. They are
/// checks, not PRs. After fix cards merge the user runs them again; Finish anyway closes the mission with a check failed or
/// still running. The mission is done when both pass.
private struct ChecksCard: View {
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

    private var runnerLabel: String { "Run by the \(mission.checks.first?.by ?? (board.minion != nil ? "minion" : "mate"))" }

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
                    Text("by the \(by)").uiFont(size: 10.5).foregroundStyle(Theme.textFaint)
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
        // With a minion the mate hears that it's running again; without one the request goes to the mate itself.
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
