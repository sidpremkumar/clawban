import AppKit
import SwiftUI
import UniformTypeIdentifiers

struct BoardSettingsSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(DueTodayAutomation.self) private var dueToday
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openSettings) private var openSettings

    var existing: Board?
    /// A new board filled in ahead of time (a suggested captain).
    var prefill: BoardPrefill? = nil
    /// Optional trailing header switcher (used when embedded inside `QuickTaskSheet` ⌘N Session | Board mode).
    var headerAccessory: AnyView? = nil

    enum Kind: String, CaseIterable, Identifiable {
        case personal = "Personal", linear = "Linear", dueDay = "Due Day"
        var id: String { rawValue }
    }

    @State private var name = ""
    @State private var symbol = "checklist"

    enum IconMode: String, CaseIterable, Identifiable {
        case symbol = "Symbol", emoji = "Emoji", image = "Image"
        var id: String { rawValue }
    }
    @State private var iconMode: IconMode = .symbol
    @State private var emoji = ""
    /// The name last filled in for a Due Day board; the name keeps following the date while it still matches.
    @State private var suggestedDueName: String?
    @FocusState private var emojiFocused: Bool
    /// The board's saved image, if it has one.
    @State private var imageFileName: String?
    /// A picked or downloaded image, written to disk only on Save.
    @State private var pendingImage: IconImage?
    @State private var pendingPreview: NSImage?
    @State private var imageURL = ""
    @State private var imageError: String?
    @State private var loadingImage = false
    @State private var notifyMate = true
    @State private var mateInstructions = ""
    @State private var kind: Kind = .personal
    /// The board is a PR review board (its review view, queue and chat).
    @State private var reviewBoard = false
    @State private var dueDate = Date()
    @State private var dueOverdue = false
    @State private var dueInstructions = DueTodaySettings.instructions ?? ""
    @State private var dueError: String?
    @State private var columns: [BoardColumn] = Board.personalColumns()

    @State private var teams: [LinearTeam] = []
    @State private var projects: [LinearProject] = []
    @State private var teamID: String?
    @State private var projectID: String?
    @State private var loadingLinear = false
    @State private var linearError: String?

    @AppStorage(RuntimeRegistry.rexEnabledKey) private var rexEnabled = false
    @State private var useT3 = false
    @State private var selectedRuntime: AgentRuntimeKind = .t3
    @State private var pendingRuntimeSwitch: AgentRuntimeKind?
    @State private var localRepos: [LocalRepo] = []
    @State private var rexRepoPath: String?
    @State private var rexRepoError: String?
    @State private var rexUseClove = true
    @State private var rexApproveCloveSteps = false
    @State private var rexAutoRemoveCleanWorktree = false
    @State private var rexMateCLI: RexCLIProvider? = nil
    @State private var rexMateModel = ""
    @State private var rexMinionCLI: RexCLIProvider? = nil
    @State private var rexMinionModel = ""
    @State private var rexAgentCLI: RexCLIProvider? = nil
    @State private var rexAgentModel = ""
    @State private var t3Projects: [T3Project] = []
    @State private var t3ProjectID: String?
    @State private var baseBranch = "main"
    @State private var autoMove = true
    @State private var moveToReviewOnFinish = false
    @State private var useWorktrees = true
    @State private var settleOnDone = true
    /// How the chosen repo's t3.json lays out worktrees, as last read.
    @State private var cloveLayout: Clove.Layout = .none
    @State private var useClove = false
    @State private var clovePath: String?
    @State private var cloveError: String?
    @State private var models = BoardModels()
    @State private var providers: [T3Provider] = []
    @State private var prLabelsText = ""
    @State private var labellingExisting = false
    @State private var labelReport: String?
    /// The repo's GitHub labels, loaded once per repo while the sheet is open.
    @State private var labelLoader = GitHubLabelLoader()
    @State private var ghPath: String?
    /// The card repo labels are listed from, on a board without a T3 project whose cards use several.
    @State private var cardRepoChoice: String?

    @State private var saving = false
    /// Start a captain and minion on the new board once it's made.
    @State private var startMate = false

    private var isNew: Bool { existing == nil }

    var body: some View {
        SheetChrome(
            title: isNew ? "New Board" : "Board Settings",
            systemImage: isNew ? "plus.rectangle.on.rectangle" : "slider.horizontal.3",
            subtitle: isNew
                ? "A board is a set of columns with cards in them. Hand any card to a coding agent "
                    + "and the board tracks its progress."
                : "Change how “\(existing?.name ?? "")” looks and how agents work on its cards.",
            cancelTitle: "Cancel",
            cancelShortcut: .cancelAction,
            onCancel: { dismiss() },
            primaryTitle: isNew ? "Create Board" : "Save",
            primaryDisabled: !canSave || saving,
            primaryShortcut: .defaultAction,
            onPrimary: { Task { await save() } }
        ) {
            if let headerAccessory {
                headerAccessory
            }
        } body: {
            ScrollViewReader { scrollProxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        SettingsCard(title: "General") {
                            VStack(alignment: .leading, spacing: 4) {
                                Text("Name").dsFont(.meta).foregroundStyle(Theme.textDim)
                                TextField(kind == .personal ? "Chores" : "Project name", text: $name)
                                    .dsFont(.body)
                                    .panelField()
                            }
                            SettingsCardDivider()
                            iconPicker
                            if isNew {
                                SettingsCardDivider()
                                SettingsLabeledRow(label: "Type") {
                                    Picker("Type", selection: $kind) {
                                        ForEach(Kind.allCases) { Text($0.rawValue).tag($0) }
                                    }
                                    .pickerStyle(.segmented)
                                    .labelsHidden()
                                    .frame(width: 240)
                                }
                                Text(kind == .personal
                                     ? "Lives only on this Mac. Good for chores and odds and ends."
                                     : kind == .dueDay
                                     ? "A personal board filled with the open Linear tickets assigned to you that are due on a day."
                                     : "Mirrors a Linear team (optionally one project). Columns are the team's workflow states; edits sync both ways.")
                                    .dsFont(.meta)
                                    .foregroundStyle(Theme.textDim)
                            }
                        }

                        if kind == .linear { linearSection }
                        if kind == .dueDay && isNew { dueDaySection }
                        reviewSection
                        t3Section
                        if isNew && kind == .linear { newMateSection }
                        if showsModels { modelsSection }
                        if showsRexModels { rexModelsSection }
                        if showsPRLabels { prLabelsSection }
                        if !isNew, let wtRepo = worktreeRepoRoot {
                            WorktreeSweepSection(
                                repoRoot: wtRepo,
                                approveCloveSteps: activeRuntime == .rex ? rexApproveCloveSteps : false
                            )
                            .id("worktrees-section")
                        }
                        if !isNew { mateSection }
                        columnsSection
                    }
                    .padding(16)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .task {
                    if ClawbanApp.isDemo && ProcessInfo.processInfo.arguments.contains("-demo-open-board-settings") {
                        try? await Task.sleep(for: .milliseconds(350))
                        scrollProxy.scrollTo("worktrees-section", anchor: .center)
                    }
                }
            }
            .onChange(of: kind) { _, _ in suggestDueName() }
            .onChange(of: dueDate) { _, _ in suggestDueName() }
        } footerLeading: {
            if saving { Spinner(color: Theme.textDim, size: 12) }
        }
        .frame(width: 580, height: 640)
        .task { await load() }
        // On the sheet, not the row: a row that scrolls back into view would reload and drop an unsaved choice.
        .task(id: selectedT3Root) { loadClove() }
        .alert("Switch agent runtime?", isPresented: Binding(
            get: { pendingRuntimeSwitch != nil },
            set: { if !$0 { pendingRuntimeSwitch = nil } }
        )) {
            Button("Cancel", role: .cancel) { pendingRuntimeSwitch = nil }
            Button("Switch Runtime", role: .destructive) {
                if let target = pendingRuntimeSwitch {
                    selectedRuntime = target
                }
                pendingRuntimeSwitch = nil
            }
        } message: {
            let currentRuntime = existing.flatMap { store.board($0.id)?.effectiveRuntime }
                ?? existing?.effectiveRuntime ?? selectedRuntime
            Text("This board has active agents or a captain on \(currentRuntime == .rex ? "Rex" : "T3 Code"). "
                 + "Switching runtimes affects new agents only; existing ones stay where they started until settled.")
        }
    }

    // MARK: Sections

    private var chosenIcon: BoardIcon? {
        switch iconMode {
        case .symbol: nil
        case .emoji: BoardIcons.emoji(from: emoji).map { .emoji($0) }
        case .image: imageFileName.map { .image(fileName: $0) }
        }
    }

    private var iconPicker: some View {
        HStack(alignment: .top, spacing: 12) {
            Text("Icon").dsFont(.body).foregroundStyle(Theme.textDim).padding(.top, 6)
            Spacer(minLength: 8)
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 10) {
                    BoardIconPreview(icon: chosenIcon, symbol: symbol, size: 28, directory: store.iconsDirectory,
                                     pendingImage: iconMode == .image ? pendingPreview : nil)
                        .frame(width: 36, height: 36)
                        .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
                    Picker("Icon type", selection: $iconMode) {
                        ForEach(IconMode.allCases) { Text($0.rawValue).tag($0) }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .frame(width: 220)
                }
                switch iconMode {
                case .symbol: symbolPicker
                case .emoji: emojiPicker
                case .image: imagePicker
                }
            }
            .frame(maxWidth: 380, alignment: .leading)
        }
    }

    private var emojiPicker: some View {
        HStack(spacing: 8) {
            TextField("🚀", text: $emoji)
                .dsFont(.body)
                .focused($emojiFocused)
                .panelField()
                .frame(width: 56)
                .onChange(of: emoji) { _, new in
                    if new.count > 1 { emoji = String(new.suffix(1)) }  // keep the newest, so typing replaces
                }
            Button("Emoji & Symbols…") {
                emojiFocused = true
                NSApp.orderFrontCharacterPalette(nil)
            }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
            if !emoji.isEmpty && BoardIcons.emoji(from: emoji) == nil {
                Text("Not an emoji").dsFont(.meta).foregroundStyle(Theme.redText)
            }
        }
    }

    private var imagePicker: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Button("Choose Image…", action: chooseImage)
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                if loadingImage { Spinner(color: Theme.textDim, size: 11) }
            }
            HStack(spacing: 8) {
                TextField("https://…", text: $imageURL)
                    .dsFont(.mono)
                    .panelField()
                    .onSubmit { Task { await fetchImage() } }
                Button("Fetch") { Task { await fetchImage() } }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .disabled(imageURL.trimmingCharacters(in: .whitespaces).isEmpty || loadingImage)
            }
            .frame(maxWidth: 360)
            Text(imageError ?? "PNG, JPEG, GIF or WebP up to 5 MB. GIFs animate.")
                .dsFont(.meta)
                .foregroundStyle(imageError == nil ? Theme.textDim : Theme.redText)
        }
    }

    private func setPending(_ image: IconImage) {
        pendingImage = image
        pendingPreview = NSImage(data: image.data)
        imageError = nil
    }

    private func chooseImage() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.png, .jpeg, .gif, .webP]
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do { setPending(try BoardIcons.load(fileURL: url)) } catch { imageError = error.localizedDescription }
    }

    private func fetchImage() async {
        loadingImage = true
        defer { loadingImage = false }
        do {
            let url = try BoardIcons.httpsURL(imageURL)
            setPending(try await BoardIcons.download(url))
        } catch {
            imageError = error.localizedDescription
        }
    }

    @ViewBuilder
    private var mateSection: some View {
        let mate = existing.flatMap { store.board($0.id)?.mate }
        SettingsCard(title: showsRexUI && mate?.effectiveRuntime == .rex ? "Captain" : "Captain thread") {
            SettingsLabeledRow(label: mate?.effectiveRuntime == .rex ? "Pane" : "Thread") {
                MonoBadge(text: mate?.rex?.blockID ?? mate?.threadID ?? "None")
            }
            Toggle("Send agent updates to the captain", isOn: $notifyMate)
                .dsFont(.body)
                .disabled(mate == nil)
            Text(mate == nil
                 ? (showsRexUI
                    ? "A Rex pane or T3 thread becomes the captain when it creates the board or calls clawban_set_mate."
                    : "A T3 thread becomes the captain when it creates the board or calls clawban_set_mate.")
                 : "Tells the captain when a card's agent needs input, opens or merges a PR, finishes, or fails.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
            SettingsCardDivider()
            VStack(alignment: .leading, spacing: 4) {
                Text("Instructions for this board's captain").dsFont(.meta, weight: .semibold).foregroundStyle(Theme.textDim)
                TextEditor(text: $mateInstructions)
                    .dsFont(.body)
                    .frame(minHeight: 80)
                    .scrollContentBackground(.hidden)
                    .padding(6)
                    .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
                Text("Added to the global instructions in Settings. The captain re-reads them with every status check, "
                     + "so edits reach a running captain.")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            }
        }
    }

    private var symbolPicker: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 4) {
                ForEach(boardSymbols, id: \.self) { s in
                    Button { symbol = s } label: {
                        Image(systemName: s)
                            .dsFont(.body)
                            .foregroundStyle(symbol == s ? Theme.text : Theme.textDim)
                            .frame(width: 26, height: 26)
                            .background(symbol == s ? Theme.selectionFill : .clear,
                                        in: RoundedRectangle(cornerRadius: DS.Radius.md))
                            .overlay(
                                RoundedRectangle(cornerRadius: DS.Radius.md)
                                    .strokeBorder(symbol == s ? Theme.selectionBorder : .clear, lineWidth: 1)
                            )
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .scrollIndicators(.never)
        .frame(maxWidth: 360)
    }

    @ViewBuilder
    private var dueDaySection: some View {
        SettingsCard(title: "Due tickets") {
            if !linear.isConfigured {
                HStack {
                    Text("Connect Linear in Settings first.").dsFont(.body).foregroundStyle(Theme.amberText)
                    Spacer()
                    Button("Open Settings…") { openSettings() }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
            }
            SettingsLabeledRow(label: "Due on") {
                DatePicker("Due on", selection: $dueDate, displayedComponents: .date)
                    .labelsHidden()
            }
            Toggle("Include overdue tickets", isOn: $dueOverdue).dsFont(.body)
            VStack(alignment: .leading, spacing: 4) {
                Text("Captain instructions (optional)").dsFont(.meta).foregroundStyle(Theme.textDim)
                TextEditor(text: $dueInstructions)
                    .dsFont(.body)
                    .frame(minHeight: 70)
                    .scrollContentBackground(.hidden)
                    .padding(6)
                    .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
                Text(showsRexUI
                     ? "With instructions and an agent workspace below, a captain starts on the board. Leave it off to inherit "
                       + "the last Due Today (or Misc) board's."
                     : "With instructions and a T3 project below, a captain starts on the board. Leave the project off to inherit "
                       + "the last Due Today (or Misc) board's.")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            }
            if let dueError { Text(dueError).dsFont(.meta).foregroundStyle(Theme.redText) }
        }
    }

    private var linearSection: some View {
        SettingsCard(title: "Linear") {
            if !linear.isConfigured {
                HStack {
                    Text("Connect Linear in Settings first.").dsFont(.body).foregroundStyle(Theme.amberText)
                    Spacer()
                    Button("Open Settings…") { openSettings() }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
            } else if let existing, let l = existing.linear {
                SettingsLabeledRow(label: "Team") {
                    Text(l.teamName).dsFont(.body, weight: .medium).foregroundStyle(Theme.text)
                }
                SettingsLabeledRow(label: "Project") {
                    Text(l.projectName ?? "All issues in the team").dsFont(.body).foregroundStyle(Theme.textDim)
                }
            } else {
                SettingsLabeledRow(label: "Team") {
                    Picker("Team", selection: $teamID) {
                        Text("Choose…").tag(String?.none)
                        ForEach(teams) { Text("\($0.name) (\($0.key))").tag(Optional($0.id)) }
                    }
                    .labelsHidden()
                    .frame(maxWidth: 260)
                    .onChange(of: teamID) { _, new in Task { await loadProjects(new) } }
                }
                SettingsLabeledRow(label: "Project") {
                    Picker("Project", selection: $projectID) {
                        Text("All issues in the team").tag(String?.none)
                        ForEach(projects) { Text($0.name).tag(Optional($0.id)) }
                    }
                    .labelsHidden()
                    .frame(maxWidth: 260)
                    .disabled(teamID == nil)
                }
                if loadingLinear { Spinner(color: Theme.textDim, size: 11) }
                if let linearError { Text(linearError).foregroundStyle(Theme.redText).dsFont(.meta) }
                Text("The board shows this team's issues. Pick a project to only show that project's issues.")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            }
        }
    }

    private var newMateSection: some View {
        SettingsCard(title: "Captain") {
            Toggle("Start a captain on the new board", isOn: $startMate)
                .dsFont(.body)
                .disabled(!useT3)
            Text(useT3
                 ? (showsRexUI && selectedRuntime == .rex
                    ? "Starts a captain you talk to and a minion that runs the board, in the Rex repo above."
                    : "Starts a captain you talk to and a minion that runs the board, in the T3 project above.")
                 : (showsRexUI
                    ? "Hand cards to a coding agent workspace above to start a captain."
                    : "Hand cards to a T3 Code project above to start a captain."))
                .dsFont(.meta).foregroundStyle(Theme.textDim)
        }
    }

    /// Whether any Rex configuration UI should appear in Board Settings (`D1`: false when Rex is off & board is T3).
    private var showsRexUI: Bool {
        BoardSettingsLogic.showsRexUI(rexEnabled: rexEnabled, existing: existing, prefill: prefill)
    }

    private var activeRuntime: AgentRuntimeKind {
        showsRexUI ? selectedRuntime : .t3
    }

    private var boardHasLiveAgents: Bool {
        guard let existing, let current = store.board(existing.id) else { return false }
        return BoardSettingsLogic.hasLiveAgents(on: current, cards: store.cards(in: current.id))
    }

    private var runtimeSelectionBinding: Binding<AgentRuntimeKind> {
        Binding(
            get: { selectedRuntime },
            set: { next in
                guard next != selectedRuntime else { return }
                if boardHasLiveAgents {
                    pendingRuntimeSwitch = next
                } else {
                    selectedRuntime = next
                }
            }
        )
    }

    @ViewBuilder
    private var t3Section: some View {
        SettingsCard(title: showsRexUI ? "Agents" : "Agents (T3 Code)") {
            Toggle(showsRexUI ? "Hand cards to coding agents" : "Hand cards to T3 Code agents", isOn: $useT3)
                .dsFont(.body)
                .accessibilityLabel(showsRexUI ? "Hand cards to coding agents" : "Hand cards to T3 Code agents")
                .accessibilityValue(useT3 ? "On" : "Off")
            Text(showsRexUI
                 ? "Lets a card start a coding agent in T3 Code or Rex. Each agent works on its own branch of the repo you pick here."
                 : "Lets a card start a coding agent in T3 Code. Each agent works on its own branch of the repo you pick here.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
            if useT3 {
                SettingsCardDivider()
                if showsRexUI {
                    SettingsLabeledRow(label: "Runtime") {
                        Picker("Runtime", selection: runtimeSelectionBinding) {
                            Text("T3 Code").tag(AgentRuntimeKind.t3)
                            Text("Rex").tag(AgentRuntimeKind.rex)
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .frame(width: 200)
                        .accessibilityLabel("Agent runtime")
                        .accessibilityValue(selectedRuntime == .rex ? "Rex" : "T3 Code")
                    }
                }
                if activeRuntime == .rex {
                    rexWorkspaceRows
                } else {
                    t3WorkspaceRows
                }
            }
            SettingsCardDivider()
            let settleTitle = BoardSettingsLogic.settleToggleTitle(runtime: activeRuntime, showsRexUI: showsRexUI)
            Toggle(settleTitle, isOn: $settleOnDone)
                .dsFont(.body)
                .help(activeRuntime == .rex && showsRexUI
                      ? "Closes a card's Rex pane once the card is in a Done column and its agent has stopped. "
                        + "Never touches the board's captain pane."
                      : "Files a card's T3 thread away as done once the card is in a Done column and its agent has stopped. "
                        + "Moving the card out of Done doesn't unsettle it. Never touches the board's captain thread.")
                .accessibilityLabel(settleTitle)
                .accessibilityValue(settleOnDone ? "On" : "Off")
            Text(activeRuntime == .rex && showsRexUI
                 ? "Once its agent stops. Skips dirty worktrees or panes with multiple tabs unless confirmed."
                 : "Once its agent stops. Moving a card back out of Done doesn't unsettle its thread.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
        }
    }

    @ViewBuilder
    private var t3WorkspaceRows: some View {
        if t3Projects.isEmpty {
            Text(T3Client.isInstalled
                 ? "No T3 Code projects found. Add the repo in T3 Code first."
                 : "T3 Code's CLI isn't installed (~/.t3/bin/t3).")
                .dsFont(.meta)
                .foregroundStyle(Theme.textDim)
        } else {
            SettingsLabeledRow(label: "Repo") {
                Picker("Repo", selection: $t3ProjectID) {
                    Text("Choose…").tag(String?.none)
                    ForEach(t3Projects) { p in
                        Text("\(p.title) — \(abbreviate(p.workspaceRoot))").tag(Optional(p.id))
                    }
                }
                .labelsHidden()
                .frame(maxWidth: 320)
                .onChange(of: t3ProjectID) { _, new in
                    guard let root = t3Projects.first(where: { $0.id == new })?.workspaceRoot else { return }
                    // git runs off the main thread.
                    Task {
                        if let detected = await Task.detached(operation: { Git.defaultBranch(root) }).value,
                           t3ProjectID == new { baseBranch = detected }
                    }
                }
            }
            Toggle("Give each agent its own worktree", isOn: $useWorktrees).dsFont(.body)
            Text(useWorktrees
                 ? "Agents work on a new branch in a new worktree off the base branch."
                 : "Agents work in the project folder itself, one after another, with no new branch or worktree. "
                    + "Folders that aren't git repos always work this way.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
            if useWorktrees {
                SettingsLabeledRow(label: "Base branch") {
                    TextField("main", text: $baseBranch)
                        .dsFont(.mono)
                        .panelField(verticalPadding: 4)
                        .frame(width: 180)
                }
            }
            if t3ProjectID != nil { cloveRows }
            Toggle("Move cards as agents progress", isOn: $autoMove).dsFont(.body)
            Text("Running → In Progress, PR opened → In Review, PR merged → Done. Cards only move forward.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
            if autoMove {
                Toggle("Move to In Review when finished without a PR", isOn: $moveToReviewOnFinish).dsFont(.body)
                Text("For review, triage and research boards whose agents don't open PRs.")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            }
        }
    }

    private var selectableLocalRepos: [LocalRepo] {
        var repos = localRepos
        if let saved = rexRepoPath, !saved.isEmpty, !repos.contains(where: { $0.repoPath == saved }) {
            let title = existing?.rex?.repoPath == saved
                ? (existing?.rex?.repoTitle ?? URL(fileURLWithPath: saved).lastPathComponent)
                : URL(fileURLWithPath: saved).lastPathComponent
            repos.insert(LocalRepo(repoPath: saved, title: title, defaultBranch: baseBranch, isCloveInitialized: false), at: 0)
        }
        return repos
    }

    private var selectedLocalRepo: LocalRepo? {
        selectableLocalRepos.first { $0.repoPath == rexRepoPath }
    }

    @ViewBuilder
    private var rexWorkspaceRows: some View {
        SettingsLabeledRow(label: "Repo") {
            HStack(spacing: 6) {
                Picker("Repo", selection: $rexRepoPath) {
                    Text("Choose…").tag(String?.none)
                    ForEach(selectableLocalRepos) { repo in
                        Text("\(repo.title) — \(abbreviate(repo.repoPath))").tag(Optional(repo.repoPath))
                    }
                }
                .labelsHidden()
                .frame(maxWidth: 280)
                .accessibilityLabel("Rex repository")
                .accessibilityValue(selectedLocalRepo?.title ?? "None")
                .onChange(of: rexRepoPath) { _, new in
                    guard let path = new, !path.isEmpty else { return }
                    if let known = selectableLocalRepos.first(where: { $0.repoPath == path }), !known.defaultBranch.isEmpty {
                        baseBranch = known.defaultBranch
                    }
                    Task {
                        if let detected = await Task.detached(operation: { Git.defaultBranch(path) }).value,
                           rexRepoPath == path {
                            baseBranch = detected
                        }
                    }
                }
                Button("Add…", action: pickRexRepository)
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .accessibilityLabel("Add local git repository")
            }
        }
        if let rexRepoError {
            Text(rexRepoError).dsFont(.meta).foregroundStyle(Theme.redText)
        }
        Toggle("Give each agent its own worktree", isOn: $useWorktrees)
            .dsFont(.body)
            .accessibilityLabel("Give each agent its own worktree")
            .accessibilityValue(useWorktrees ? "On" : "Off")
        Text(useWorktrees
             ? "Agents work on a new branch in a new worktree off the base branch."
             : "Agents work in the repository folder itself without creating a worktree.")
            .dsFont(.meta).foregroundStyle(Theme.textDim)
        if useWorktrees {
            SettingsLabeledRow(label: "Base branch") {
                TextField("main", text: $baseBranch)
                    .dsFont(.mono)
                    .panelField(verticalPadding: 4)
                    .frame(width: 180)
            }
            Toggle("Create worktrees with Clove", isOn: $rexUseClove)
                .dsFont(.body)
                .accessibilityLabel("Create Rex worktrees with Clove")
                .accessibilityValue(rexUseClove ? "On" : "Off")
            Text(selectedLocalRepo?.isCloveInitialized == true
                 ? "Uses `clove new` directly for fast copy-on-write clones; falls back to `git worktree` if Clove is unavailable."
                 : "Runs `clove new` when the repo is initialized with Clove, otherwise falls back to `git worktree`.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
            if rexUseClove {
                Toggle("Run repo Clove setup/teardown hooks", isOn: $rexApproveCloveSteps)
                    .dsFont(.body)
                    .accessibilityLabel("Run repo Clove setup and teardown hooks")
                    .accessibilityValue(rexApproveCloveSteps ? "On" : "Off")
                Text("Off by default (--no-setup/--no-teardown). Turn on only for repos whose clove.toml hooks you trust.")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            }
            Toggle("Auto-remove clean worktrees when cards move to Done", isOn: $rexAutoRemoveCleanWorktree)
                .dsFont(.body)
                .accessibilityLabel("Auto-remove clean worktrees on Done")
                .accessibilityValue(rexAutoRemoveCleanWorktree ? "On" : "Off")
            Text("Off by default. Enforces the 7-rule safety guard (strictly merged PR, clean tree, no live processes, unlocked) and skips multi-pane windows.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
        }
        Toggle("Move cards as agents progress", isOn: $autoMove).dsFont(.body)
        Text("Running → In Progress, PR opened → In Review, PR merged → Done. Cards only move forward.")
            .dsFont(.meta).foregroundStyle(Theme.textDim)
        if autoMove {
            Toggle("Move to In Review when finished without a PR", isOn: $moveToReviewOnFinish).dsFont(.body)
            Text("For review, triage and research boards whose agents don't open PRs.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
        }
    }

    private func pickRexRepository() {
        rexRepoError = nil
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "Choose Repository"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let path = url.path
        Task {
            let cloveRepos = await LocalRepoDefaults.cloveInitializedRepos()
            let result: Result<LocalRepo, Error> = await Task.detached {
                Result { try LocalRepoDefaults.register(folderPath: path, cloveRepos: cloveRepos) }
            }.value
            switch result {
            case .success(let repo):
                localRepos = LocalRepoDefaults.load()
                rexRepoPath = repo.repoPath
                baseBranch = repo.defaultBranch
            case .failure(let err):
                rexRepoError = err.localizedDescription
            }
        }
    }

    /// The chosen T3 project's folder.
    private var selectedT3Root: String? { t3Projects.first { $0.id == t3ProjectID }?.workspaceRoot }

    /// Repository root for the Board Settings → Worktrees sweep section (Rex or T3 workspace).
    private var worktreeRepoRoot: String? {
        if activeRuntime == .rex {
            let path = rexRepoPath ?? existing?.rex?.repoPath
            return (path?.isEmpty == false) ? path : nil
        }
        let path = selectedT3Root ?? existing?.t3?.workspaceRoot
        return (path?.isEmpty == false) ? path : nil
    }

    @ViewBuilder
    private var cloveRows: some View {
        Toggle("Create worktrees with Clove", isOn: $useClove)
            .dsFont(.body)
            .disabled(!(cloveLayout == .clove || (cloveLayout == .none && clovePath != nil)))
        Group {
            switch cloveLayout {
            case .other:
                Text("This repo's t3.json already lays out worktrees with its own command, so Clawban leaves it alone.")
            case .invalid:
                Text("This repo's t3.json can't be read as JSON, so Clawban can't change it.")
            case .none where clovePath == nil:
                VStack(alignment: .leading, spacing: 4) {
                    Text("Clove makes each agent's worktree as a copy-on-write clone with dependencies and build caches "
                         + "already warm. Install it first:")
                    HStack {
                        Text(Clove.installCommand).dsFont(.mono).textSelection(.enabled)
                        Link("clove.fast", destination: Clove.docsURL)
                    }
                }
            case .none, .clove:
                Text("Saves a worktreeLayout to t3.json in the repo, so T3 Code makes every worktree thread there with "
                     + "`clove new`. Commit it to share it. Run `clove init` in the repo once, and approve the two "
                     + "commands in T3 Code (the project's settings, Worktree layout).")
            }
        }
        .dsFont(.meta).foregroundStyle(Theme.textDim)
        if let cloveError { Text(cloveError).dsFont(.meta).foregroundStyle(Theme.redText) }
    }

    private func loadClove() {
        cloveError = nil
        clovePath = Clove.executable()
        cloveLayout = selectedT3Root.map { Clove.layout(root: $0) } ?? .none
        useClove = cloveLayout == .clove
    }

    /// Threads can start on this board: it hands cards to T3, its cards have their own project, or models are set.
    private var showsModels: Bool {
        guard activeRuntime == .t3 || !useT3 else { return false }
        return (useT3 && activeRuntime == .t3)
            || !models.isEmpty
            || existing.map { store.cards(in: $0.id).contains { $0.t3 != nil } } == true
    }

    private var showsRexModels: Bool {
        showsRexUI && useT3 && activeRuntime == .rex
    }

    private var rexModelsSection: some View {
        SettingsCard(
            title: "Rex CLI & Models",
            footer: isNew && kind == .dueDay
                ? "Left on Use Settings, the board uses Settings defaults or inherits from the last Due Today (or Misc) board."
                : "For Rex panes this board starts from now on; running panes keep their CLI and model."
        ) {
            rexRoleRow(title: "Card", role: .card, cli: $rexAgentCLI, model: $rexAgentModel)
            rexRoleRow(title: "Captain", role: .mate, cli: $rexMateCLI, model: $rexMateModel)
            rexRoleRow(title: "Minion", role: .minion, cli: $rexMinionCLI, model: $rexMinionModel)
        }
    }

    @ViewBuilder
    private func rexRoleRow(
        title: String,
        role: CLIModelCatalog.RoleDefault,
        cli: Binding<RexCLIProvider?>,
        model: Binding<String>
    ) -> some View {
        let defaultName = CLIModelCatalog.defaultCLI(for: role).displayName
        VStack(alignment: .leading, spacing: 6) {
            SettingsLabeledRow(label: title) {
                Picker(title, selection: cli) {
                    Text("Use Settings (\(defaultName))").tag(RexCLIProvider?.none)
                    ForEach(RexCLIProvider.allCases) { p in
                        Text(p.displayName).tag(Optional(p))
                    }
                }
                .labelsHidden()
                .frame(width: 210)
                .accessibilityLabel("\(title) Rex CLI")
                .accessibilityValue(cli.wrappedValue?.displayName ?? "Use Settings (\(defaultName))")
            }

            if cli.wrappedValue != nil {
                TextField("e.g. claude-sonnet-4-5", text: model)
                    .dsFont(.mono)
                    .panelField(verticalPadding: 4)
                    .accessibilityLabel("\(title) model slug")
                if !BoardSettingsLogic.isValidOptionalModelSlug(model.wrappedValue) {
                    Text("Invalid model slug. Allowed: letters, digits, ., _, :, /, - (max 80 chars).")
                        .dsFont(.meta).foregroundStyle(Theme.redText)
                }
            }
        }
    }

    private var modelsSection: some View {
        SettingsCard(
            title: "Models",
            footer: isNew && kind == .dueDay
                ? "Left on Use Settings, the board takes over the models of the last Due Today (or Misc) board."
                : "For threads this board starts from now on; running threads keep their model."
        ) {
            ForEach(T3ThreadRole.allCases) { role in
                SettingsLabeledRow(label: role.label) {
                    T3ModelPicker(title: role.label, unset: "Use Settings", providers: providers, selection: $models[role])
                        .labelsHidden()
                        .frame(maxWidth: 260)
                }
            }
        }
    }

    private var parsedPRLabels: [String] { PRLabelLogic.parse(prLabelsText) }

    /// Makes the board a PR review board, new or existing: its cards stay, and the toolbar switches between them.
    private var reviewSection: some View {
        SettingsCard(title: "Pull request review") {
            Toggle("Review pull requests on this board", isOn: $reviewBoard)
                .dsFont(.body)
            Text(reviewBoard
                 ? "The board opens on a queue of GitHub PRs (the ones you're asked to review and the ones you wrote) with their "
                   + "description, CI, files and comments, and a chat about the open one. Your cards stay under Cards in the toolbar."
                 : "Turn this on to use the board as a code review inbox. Works on a new board or an existing one.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
        }
    }

    @ViewBuilder
    private var prLabelsSection: some View {
        let gh = agents.prs.gh
        let error = existing.flatMap { store.board($0.id)?.prLabelError }
        SettingsCard(title: "Labels for agent PRs") {
            if labelRepoFromCards, cardRepos.count > 1 {
                SettingsLabeledRow(label: "Repo") {
                    Picker("Repo", selection: Binding(get: { labelRepoRoot ?? "" }, set: { cardRepoChoice = $0 })) {
                        ForEach(cardRepos) { Text($0.title).tag($0.root) }
                    }
                    .labelsHidden()
                    .frame(maxWidth: 260)
                }
            }
            PRLabelPicker(text: $prLabelsText, repoRoot: labelRepoRoot, ghPath: gh == .ready ? ghPath : nil,
                          loader: labelLoader, otherRepos: otherLabelRepos)
            SettingsLabeledRow(label: "GitHub CLI") {
                switch gh {
                case .ready:
                    Label("Installed and signed in", systemImage: "checkmark.circle.fill")
                        .dsFont(.meta).foregroundStyle(Theme.green)
                case .signedOut:
                    Label("Not signed in: run gh auth login", systemImage: "exclamationmark.triangle.fill")
                        .dsFont(.meta).foregroundStyle(Theme.amberText)
                case .missing:
                    Label("gh isn't installed", systemImage: "xmark.circle.fill")
                        .dsFont(.meta).foregroundStyle(Theme.redText)
                case .unknown:
                    Text(agents.labeler.isAllowed ? "Checking…" : "Not checked (demo mode)")
                        .dsFont(.meta).foregroundStyle(Theme.textDim)
                }
            }
            if gh == .missing || gh == .signedOut {
                Text("PRs aren't labelled until gh is installed and signed in.").dsFont(.meta).foregroundStyle(Theme.textDim)
            }
            if let error { Text(error).dsFont(.meta).foregroundStyle(Theme.redText) }
            if !isNew {
                HStack(spacing: 8) {
                    Button("Label existing PRs") { Task { await labelExisting() } }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .disabled(parsedPRLabels.isEmpty || labellingExisting || gh != .ready)
                    if labellingExisting { Spinner(color: Theme.textDim, size: 11) }
                    if let labelReport { Text(labelReport).dsFont(.meta).foregroundStyle(Theme.textDim) }
                }
            }
        }
        .task(id: gh) { ghPath = await agents.prs.usableGH() }
    }

    /// Agents can open PRs for this board: it hands cards to T3 or Rex, or its cards have agents or their own project.
    private var showsPRLabels: Bool {
        PRLabelLogic.showsSettings(boardHasAgentWorkspace: useT3, labels: existing.flatMap { store.board($0.id)?.agentPRLabels } ?? [],
                                   cards: existing.map { store.cards(in: $0.id) } ?? [])
    }

    /// The board doesn't hand cards to an agent workspace, so labels are listed from a repo its cards use.
    private var labelRepoFromCards: Bool { !useT3 }

    /// The projects this board's cards use (New T3/Rex Session cards), most recently used first.
    private var cardRepos: [LabelRepo] {
        guard let id = existing?.id else { return [] }
        return GitHubLabelLogic.cardRepos(cards: store.cards(in: id), lastProjectID: store.board(id)?.lastTaskProjectID)
    }

    /// The repo labels are listed from: the chosen workspace folder (T3 or Rex); without one, the card repo picked in
    /// the Repo picker, else the default one.
    private var labelRepoRoot: String? {
        if labelRepoFromCards {
            let repos = cardRepos
            return repos.first { $0.root == cardRepoChoice }?.root ?? repos.first?.root
        }
        if activeRuntime == .rex {
            return rexRepoPath ?? existing?.rex?.repoPath
        }
        return t3Projects.first { $0.id == t3ProjectID }?.workspaceRoot
            ?? existing.flatMap { b in b.t3?.projectID == t3ProjectID ? b.t3?.workspaceRoot : nil }
    }

    /// Folders of cards on this board that use a project other than the board's.
    private var otherLabelRepos: [String] {
        guard let id = existing?.id else { return [] }
        return GitHubLabelLogic.otherRepos(board: labelRepoRoot,
                                           cards: store.cards(in: id).map { AppStore.effectiveWorkspaceRoot($0, nil) })
    }

    /// Saves the labels as typed, then applies them to every open PR on the board.
    private func labelExisting() async {
        guard let id = existing?.id else { return }
        labellingExisting = true
        labelReport = nil
        defer { labellingExisting = false }
        store.setPRLabels(parsedPRLabels, for: id)
        let r = await agents.labeler.labelExisting(boardID: id)
        if let reason = r.unavailable {
            labelReport = reason
        } else if r.labelled == 0 && r.failed == 0 {
            labelReport = "No open PRs."
        } else {
            labelReport = "Labelled \(r.labelled) PR\(r.labelled == 1 ? "" : "s")"
                + (r.failed > 0 ? ", \(r.failed) failed." : ".")
        }
    }

    @ViewBuilder
    private var columnsSection: some View {
        if kind == .personal {
            SettingsCard(
                title: "Columns",
                footer: "The role tells agents which column means In Progress, In Review and Done. Click a column's color dot to customize it."
            ) {
                ForEach(columns) { col in
                    if let index = columns.firstIndex(where: { $0.id == col.id }) {
                        let binding = Binding(
                            get: { columns.first(where: { $0.id == col.id }) ?? col },
                            set: { updated in
                                if let i = columns.firstIndex(where: { $0.id == col.id }) {
                                    columns[i] = updated
                                }
                            }
                        )
                        HStack(spacing: 8) {
                            columnColorButton(for: binding)
                            TextField("Name", text: binding.name)
                                .dsFont(.body)
                                .panelField(verticalPadding: 4)
                            Picker("Role", selection: binding.role) {
                                ForEach(ColumnRole.allCases) { Text($0.label).tag($0) }
                            }
                            .labelsHidden()
                            .frame(width: 118)
                            HStack(spacing: 2) {
                                Button { moveColumn(index, by: -1) } label: { Image(systemName: "chevron.up") }
                                    .buttonStyle(ActionButtonStyle(tier: .icon))
                                    .disabled(index == 0)
                                Button { moveColumn(index, by: 1) } label: { Image(systemName: "chevron.down") }
                                    .buttonStyle(ActionButtonStyle(tier: .icon))
                                    .disabled(index == columns.count - 1)
                                Button {
                                    columns.removeAll { $0.id == col.id }
                                } label: { Image(systemName: "minus.circle") }
                                    .buttonStyle(ActionButtonStyle(tier: .icon, tint: Theme.redText))
                                    .disabled(columns.count <= 1)
                            }
                        }
                    }
                }
                Button { columns.append(BoardColumn(name: "New column", role: .todo)) } label: {
                    Label("Add Column", systemImage: "plus")
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
            }
        } else if !columns.isEmpty {
            SettingsCard(
                title: "Columns (from Linear)",
                footer: "Reorder with the arrows. Click a column's color dot to customize it locally; order and custom colors are kept on this Mac only."
            ) {
                ForEach(columns) { col in
                    if let index = columns.firstIndex(where: { $0.id == col.id }) {
                        let binding = Binding(
                            get: { columns.first(where: { $0.id == col.id }) ?? col },
                            set: { updated in
                                if let i = columns.firstIndex(where: { $0.id == col.id }) {
                                    columns[i] = updated
                                }
                            }
                        )
                        HStack(spacing: 8) {
                            columnColorButton(for: binding)
                            Toggle(isOn: Binding(get: { !binding.wrappedValue.hidden }, set: { binding.wrappedValue.hidden = !$0 })) {
                                Text(binding.wrappedValue.name).dsFont(.body)
                            }
                            Spacer(minLength: 4)
                            HStack(spacing: 2) {
                                Button { moveColumn(index, by: -1) } label: { Image(systemName: "chevron.up") }
                                    .buttonStyle(ActionButtonStyle(tier: .icon))
                                    .disabled(index == 0)
                                Button { moveColumn(index, by: 1) } label: { Image(systemName: "chevron.down") }
                                    .buttonStyle(ActionButtonStyle(tier: .icon))
                                    .disabled(index == columns.count - 1)
                            }
                        }
                    }
                }
            }
        }
    }

    private func moveColumn(_ index: Int, by delta: Int) {
        let target = index + delta
        guard columns.indices.contains(index), columns.indices.contains(target) else { return }
        withAnimation(Theme.snappy) {
            columns.swapAt(index, target)
        }
    }

    private func columnColorButton(for col: Binding<BoardColumn>) -> some View {
        let c = col.wrappedValue
        let hasLinearColor = ThemeStore.shared.syncLinearStatusColors && c.syncedColorHex != nil
        let subtitle: String? = {
            if c.customColorHex != nil {
                if let synced = c.syncedColorHex, ThemeStore.shared.syncLinearStatusColors {
                    return "Custom (Linear: \(synced))"
                }
                return "Custom color"
            }
            if let synced = c.syncedColorHex, ThemeStore.shared.syncLinearStatusColors {
                return "Synced from Linear (\(synced))"
            }
            return "Default \(c.role.label) color"
        }()
        return StatusColorPickerButton(
            title: c.name.isEmpty ? c.role.label : c.name,
            resolvedColor: Theme.accent(for: c),
            customHex: c.customColorHex,
            fallbackColor: Theme.defaultAccent(for: c),
            resetLabel: hasLinearColor ? "Reset to Linear color" : "Reset to default",
            subtitle: subtitle
        ) { hex in
            col.wrappedValue.customColorHex = HexColor.normalize(hex)
        }
    }

    // MARK: Logic

    /// A Due Day board's name follows its date until the user types their own, and it gets the 📅 icon unless the
    /// user picked another.
    private func suggestDueName() {
        guard kind == .dueDay, isNew else { return }
        if iconMode == .symbol || (iconMode == .emoji && emoji.isEmpty) { iconMode = .emoji; emoji = DueToday.icon }
        guard name.isEmpty || name == suggestedDueName else { return }
        name = DueToday.boardName(day: LinearDates.day(dueDate) ?? "")
        suggestedDueName = name
    }

    private var canSave: Bool {
        guard !name.trimmingCharacters(in: .whitespaces).isEmpty else { return false }
        if kind == .linear && isNew && (teamID == nil || !linear.isConfigured) { return false }
        if kind == .dueDay && isNew && !linear.isConfigured { return false }
        if useT3 {
            if activeRuntime == .rex {
                guard let path = rexRepoPath, !path.isEmpty else { return false }
                if rexMateCLI != nil && !BoardSettingsLogic.isValidOptionalModelSlug(rexMateModel) { return false }
                if rexMinionCLI != nil && !BoardSettingsLogic.isValidOptionalModelSlug(rexMinionModel) { return false }
                if rexAgentCLI != nil && !BoardSettingsLogic.isValidOptionalModelSlug(rexAgentModel) { return false }
            } else if t3ProjectID == nil {
                return false
            }
        }
        return true
    }

    private func load() async {
        // Offload T3 SQLite/file discovery off the main thread so Board Settings opens smoothly.
        let loaded = await Task.detached(priority: .userInitiated) {
            let t3Installed = T3Client.isInstalled
            let t3Projs = t3Installed ? T3Client.projects() : []
            let t3Provs = t3Installed ? T3Models.load() : []
            let repos = LocalRepoDefaults.load()
            return (t3Projs, t3Provs, repos)
        }.value
        t3Projects = loaded.0
        providers = loaded.1
        localRepos = loaded.2
        if let b = existing {
            reviewBoard = b.isReviewBoard
            models = b.models ?? BoardModels()
            name = b.name
            symbol = b.symbol
            switch b.icon {
            case .emoji(let e)?: iconMode = .emoji; emoji = e
            case .image(let name)?: iconMode = .image; imageFileName = name
            case nil: iconMode = .symbol
            }
            notifyMate = b.notifiesMate
            mateInstructions = b.mateInstructions ?? ""
            settleOnDone = b.settlesThreadsOnDone
            kind = b.isLinear ? .linear : .personal
            columns = b.columns
            if let r = b.rex {
                useT3 = true
                selectedRuntime = .rex
                rexRepoPath = r.repoPath
                baseBranch = r.baseBranch
                autoMove = r.autoMoveCards
                moveToReviewOnFinish = r.movesToReviewOnFinish
                useWorktrees = r.usesWorktrees
                rexUseClove = r.useClove
                rexApproveCloveSteps = r.approvesCloveSteps
                rexAutoRemoveCleanWorktree = r.autoRemovesCleanWorktree
                rexMateCLI = r.models?.mate?.cli
                rexMateModel = r.models?.mate?.model ?? ""
                rexMinionCLI = r.models?.minion?.cli
                rexMinionModel = r.models?.minion?.model ?? ""
                rexAgentCLI = r.models?.agent?.cli
                rexAgentModel = r.models?.agent?.model ?? ""
            } else if let t = b.t3 {
                useT3 = true
                selectedRuntime = .t3
                t3ProjectID = t.projectID
                baseBranch = t.baseBranch
                autoMove = t.autoMoveCards
                moveToReviewOnFinish = t.movesToReviewOnFinish
                useWorktrees = t.usesWorktrees
            } else {
                selectedRuntime = RuntimeRegistry.interactiveRuntime(for: nil)
            }
            prLabelsText = PRLabelLogic.format(b.agentPRLabels)
        } else if let p = prefill {
            kind = .linear
            name = p.name
            startMate = p.startMate
            if let r = p.rex {
                useT3 = true
                selectedRuntime = .rex
                rexRepoPath = r.repoPath
                baseBranch = r.baseBranch
                autoMove = r.autoMoveCards
                moveToReviewOnFinish = r.movesToReviewOnFinish
                useWorktrees = r.usesWorktrees
                rexUseClove = r.useClove
                rexApproveCloveSteps = r.approvesCloveSteps
                rexAutoRemoveCleanWorktree = r.autoRemovesCleanWorktree
                rexMateCLI = r.models?.mate?.cli
                rexMateModel = r.models?.mate?.model ?? ""
                rexMinionCLI = r.models?.minion?.cli
                rexMinionModel = r.models?.minion?.model ?? ""
                rexAgentCLI = r.models?.agent?.cli
                rexAgentModel = r.models?.agent?.model ?? ""
            } else if let t = p.t3, t3Projects.contains(where: { $0.id == t.projectID }) {
                useT3 = true
                selectedRuntime = .t3
                t3ProjectID = t.projectID
                baseBranch = t.baseBranch
                autoMove = t.autoMoveCards
                moveToReviewOnFinish = t.movesToReviewOnFinish
            } else {
                selectedRuntime = RuntimeRegistry.interactiveRuntime(for: nil)
            }
        } else {
            selectedRuntime = RuntimeRegistry.interactiveRuntime(for: nil)
        }
        if isNew, let client = linear.client {
            loadingLinear = true
            defer { loadingLinear = false }
            do { teams = try await client.teams() } catch { linearError = error.localizedDescription }
            if let p = prefill, teams.contains(where: { $0.id == p.teamID }) { teamID = p.teamID }
        }
    }

    private func loadProjects(_ teamID: String?) async {
        projectID = nil
        projects = []
        guard let teamID, let client = linear.client else { return }
        loadingLinear = true
        defer { loadingLinear = false }
        do {
            projects = try await client.projects(teamID: teamID)
                .filter { !["completed", "canceled"].contains($0.state ?? "") }
            if let p = prefill, p.teamID == teamID {
                // The team's list stops at 100 projects: keep the suggested one even if it's past that.
                if !projects.contains(where: { $0.id == p.projectID }) {
                    projects.insert(LinearProject(id: p.projectID, name: p.name), at: 0)
                }
                projectID = p.projectID
            }
            if name.isEmpty, let t = teams.first(where: { $0.id == teamID }) { name = t.name }
        } catch { linearError = error.localizedDescription }
    }

    private func save() async {
        saving = true
        defer { saving = false }
        if useT3, activeRuntime == .t3, let root = selectedT3Root, useClove != (cloveLayout == .clove) {
            do {
                try Clove.setEnabled(useClove, root: root)
            } catch {
                cloveError = "Couldn't update t3.json: \(error.localizedDescription)"
                return
            }
        }
        let t3: T3Link? = (useT3 && activeRuntime == .t3)
            ? t3Projects.first { $0.id == t3ProjectID }.map {
                T3Link(projectID: $0.id, projectTitle: $0.title, workspaceRoot: $0.workspaceRoot,
                       baseBranch: baseBranch.trimmingCharacters(in: .whitespaces), autoMoveCards: autoMove,
                       moveToReviewOnFinish: moveToReviewOnFinish ? true : nil,
                       projectFolder: useWorktrees ? nil : true)
            }
            : nil
        let builtRexModels = BoardSettingsLogic.buildRexModels(
            mateCLI: rexMateCLI, mateModel: rexMateModel,
            minionCLI: rexMinionCLI, minionModel: rexMinionModel,
            agentCLI: rexAgentCLI, agentModel: rexAgentModel
        )
        let trimmedBase = baseBranch.trimmingCharacters(in: .whitespaces)
        let existingSessionName = existing.flatMap { store.board($0.id)?.rex?.sessionName ?? $0.rex?.sessionName }
        let rex: RexWorkspaceLink? = (useT3 && activeRuntime == .rex)
            ? rexRepoPath.flatMap { path in
                guard !path.isEmpty else { return nil }
                let title = selectedLocalRepo?.title ?? URL(fileURLWithPath: path).lastPathComponent
                return RexWorkspaceLink(
                    repoPath: path,
                    repoTitle: title,
                    baseBranch: trimmedBase.isEmpty ? "main" : trimmedBase,
                    autoMoveCards: autoMove,
                    moveToReviewOnFinish: moveToReviewOnFinish ? true : nil,
                    projectFolder: useWorktrees ? nil : true,
                    useClove: rexUseClove,
                    approveCloveSteps: rexApproveCloveSteps ? true : nil,
                    autoRemoveCleanWorktree: rexAutoRemoveCleanWorktree ? true : nil,
                    sessionName: existingSessionName,
                    models: builtRexModels
                )
            }
            : nil

        let image = iconMode == .image ? pendingImage : nil
        if let old = existing, var b = store.board(old.id) ?? existing {
            b.name = name.trimmingCharacters(in: .whitespaces)
            b.symbol = symbol
            b.icon = chosenIcon
            b.notifyMate = notifyMate ? nil : false
            b.mateInstructions = MateInstructions.clean(mateInstructions)
            b.autoSettleOnDone = settleOnDone ? nil : false
            b.t3 = t3
            b.rex = rex
            b.models = ((activeRuntime == .t3 || !useT3) && !models.isEmpty) ? models : nil
            let labels = parsedPRLabels
            if b.agentPRLabels != labels {
                b.prLabels = labels.isEmpty ? nil : labels
                b.prLabelError = nil
            }
            // Cards in removed columns go to the first remaining one.
            let keep = Set(columns.map(\.id))
            if let first = columns.first?.id {
                for c in store.cards(in: b.id) where !keep.contains(c.columnID) {
                    store.moveCard(c.id, toColumn: first, by: "its column was removed in Board Settings")
                }
            }
            b.columns = columns
            store.updateBoard(b)
            store.setReviewBoard(b.id, enabled: reviewBoard)
            saveImage(image, for: b.id)
            dismiss()
            return
        }

        if kind == .dueDay {
            dueError = nil
            do {
                let outcome = try await dueToday.run(
                    day: LinearDates.day(dueDate), name: name, t3: t3, rex: rex, overdue: dueOverdue,
                    instructions: dueInstructions,
                    models: (useT3 && activeRuntime == .t3) ? models : nil,
                    rexModels: (useT3 && activeRuntime == .rex) ? builtRexModels : nil
                )
                var b = outcome.board
                if outcome.created {
                    b.symbol = symbol
                    b.icon = chosenIcon
                    if !settleOnDone { b.autoSettleOnDone = false }
                    if b.hasAgentWorkspace, !parsedPRLabels.isEmpty { b.prLabels = parsedPRLabels }
                    store.updateBoard(b)
                    saveImage(image, for: b.id)
                }
                store.selectedBoardID = b.id
                dismiss()
            } catch {
                dueError = error.localizedDescription
            }
            return
        }

        let linearLink: LinearLink?
        if kind == .linear, let team = teams.first(where: { $0.id == teamID }) {
            let project = projects.first { $0.id == projectID }
            linearLink = LinearLink(teamID: team.id, teamKey: team.key, teamName: team.name,
                                    projectID: project?.id, projectName: project?.name)
        } else {
            linearLink = nil
        }
        let board = BoardSettingsLogic.buildNewBoard(
            name: name.trimmingCharacters(in: .whitespaces),
            symbol: symbol,
            icon: chosenIcon,
            columns: kind == .personal ? columns : [],
            linear: linearLink,
            t3: t3,
            rex: rex,
            models: models,
            prLabels: parsedPRLabels,
            settleOnDone: settleOnDone
        )
        let created = store.addBoard(board)
        if reviewBoard { store.setReviewBoard(created.id, enabled: true) }
        saveImage(image, for: created.id)
        if created.isLinear { await linear.sync(boardID: created.id) }
        if kind == .linear, startMate, created.hasAgentWorkspace {
            let store = store
            Task { await Self.startMate(boardID: created.id, store: store) }
        }
        dismiss()
    }

    /// Starts the new board's captain and minion and shows the captain panel. Runs after the sheet closes.
    private static func startMate(boardID: UUID, store: AppStore) async {
        store.openMatePanel(for: boardID, tab: .chat)
        do {
            let started = try await MateSession.startWithMinion(boardID: boardID, store: store)
            if let e = started.minionError {
                store.notice = "Started the captain without a minion. Couldn't start the minion: " + e.localizedDescription
            }
        } catch {
            store.notice = "Made the board, but the captain didn't start: " + error.localizedDescription
        }
    }

    private func saveImage(_ image: IconImage?, for boardID: UUID) {
        guard let image else { return }
        do { try store.setIconImage(image, for: boardID) } catch {
            NSLog("Clawban: couldn't save board icon: \(error.localizedDescription)")
        }
    }

    private func abbreviate(_ path: String) -> String {
        path.replacingOccurrences(of: FileManager.default.homeDirectoryForCurrentUser.path, with: "~")
    }
}

/// Pure, testable Board Settings rules for runtime visibility, active-agent switch guard, Rex model validation,
/// and board creation preserving `rex`, `BoardRexModels`, and initial PR labels.
enum BoardSettingsLogic {
    /// Hide all Rex UI when `rexEnabled == false` and neither the board nor prefill uses Rex (`D1`).
    static func showsRexUI(rexEnabled: Bool, existing: Board?, prefill: BoardPrefill?) -> Bool {
        rexEnabled || existing?.rex != nil || prefill?.rex != nil
    }

    static func settleToggleTitle(runtime: AgentRuntimeKind, showsRexUI: Bool) -> String {
        (showsRexUI && runtime == .rex)
            ? "Settle Rex panes when cards move to Done"
            : "Settle T3 threads when cards move to Done"
    }

    static func hasLiveAgents(on board: Board, cards: [Card]) -> Bool {
        board.mate != nil || board.minion != nil || cards.contains { $0.agent?.isLive == true }
    }

    static func isValidOptionalModelSlug(_ raw: String) -> Bool {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return true }
        return CLIModelCatalog.isValidModelSlug(trimmed)
    }

    static func buildRexModels(
        mateCLI: RexCLIProvider?, mateModel: String,
        minionCLI: RexCLIProvider?, minionModel: String,
        agentCLI: RexCLIProvider?, agentModel: String
    ) -> BoardRexModels? {
        func choice(_ cli: RexCLIProvider?, _ model: String) -> RexCLIChoice? {
            guard let cli else { return nil }
            let trimmed = model.trimmingCharacters(in: .whitespacesAndNewlines)
            let validModel = (!trimmed.isEmpty && CLIModelCatalog.isValidModelSlug(trimmed)) ? trimmed : nil
            return RexCLIChoice(cli: cli, model: validModel)
        }
        let m = BoardRexModels(
            mate: choice(mateCLI, mateModel),
            minion: choice(minionCLI, minionModel),
            agent: choice(agentCLI, agentModel)
        )
        return (m.mate == nil && m.minion == nil && m.agent == nil) ? nil : m
    }

    static func buildNewBoard(
        name: String,
        symbol: String,
        icon: BoardIcon?,
        columns: [BoardColumn],
        linear: LinearLink?,
        t3: T3Link?,
        rex: RexWorkspaceLink?,
        models: BoardModels,
        prLabels: [String],
        settleOnDone: Bool
    ) -> Board {
        var board = Board(name: name, symbol: symbol, columns: columns, linear: linear, t3: t3, rex: rex)
        board.icon = icon
        if !settleOnDone { board.autoSettleOnDone = false }
        if t3 != nil, !models.isEmpty { board.models = models }
        if board.hasAgentWorkspace, !prLabels.isEmpty { board.prLabels = prLabels }
        return board
    }
}

enum Git {
    /// Whether `folder` is inside a git work tree (T3 can only make worktrees from one).
    static func isRepo(_ folder: String) -> Bool {
        run(["-C", (folder as NSString).expandingTildeInPath, "rev-parse", "--is-inside-work-tree"]) == "true"
    }

    /// The remote's default branch (origin/HEAD), else the checked-out branch.
    static func defaultBranch(_ repo: String) -> String? {
        if let ref = run(["-C", repo, "symbolic-ref", "--short", "refs/remotes/origin/HEAD"]) {
            return ref.hasPrefix("origin/") ? String(ref.dropFirst(7)) : ref
        }
        return run(["-C", repo, "rev-parse", "--abbrev-ref", "HEAD"])
    }

    /// Runs git and waits for it: call off the main thread. Killed after `timeout` (a hung git, or the
    /// command line tools' install prompt standing in for /usr/bin/git), which counts as a failure.
    private static func run(_ args: [String], timeout: TimeInterval = 10) -> String? {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        p.arguments = args
        let out = Pipe()
        p.standardOutput = out
        p.standardError = FileHandle.nullDevice
        p.standardInput = FileHandle.nullDevice
        guard (try? p.run()) != nil else { return nil }
        let killer = DispatchWorkItem { if p.isRunning { p.terminate() } }
        DispatchQueue.global().asyncAfter(deadline: .now() + timeout, execute: killer)
        let data = out.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        killer.cancel()
        guard p.terminationStatus == 0 else { return nil }
        let s = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
        return s.isEmpty ? nil : s
    }
}
