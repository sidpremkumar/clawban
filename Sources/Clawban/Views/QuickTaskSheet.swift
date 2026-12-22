import SwiftUI
import UniformTypeIdentifiers

/// A themed button that pops up the T3 Code projects. The list is read on click, so showing it costs nothing.
struct T3ProjectPicker: View {
    var selected: T3Link?
    var projects: () -> [T3Project] = { T3Client.projects() }
    var onPick: (T3Project) -> Void

    var body: some View {
        Button {
            let list = projects()
            guard !list.isEmpty else {
                MenuChoice.popUp([MenuChoice(title: "No T3 Code projects. Add the repo in T3 Code first.") {}])
                return
            }
            MenuChoice.popUp(list.map { p in
                MenuChoice(title: "\(p.title) — \(Self.abbreviate(p.workspaceRoot))", checked: p.id == selected?.projectID) { onPick(p) }
            })
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "chevron.left.forwardslash.chevron.right").foregroundStyle(Theme.textDim)
                Text(selected?.projectTitle ?? "Choose a project…")
                    .foregroundStyle(selected == nil ? Theme.amber : Theme.text)
                MenuChevron()
            }
        }
        .buttonStyle(ActionButtonStyle(tier: .secondary))
    }

    static func abbreviate(_ path: String) -> String {
        path.replacingOccurrences(of: FileManager.default.homeDirectoryForCurrentUser.path, with: "~")
    }
}

/// New T3 Session: a chat-style composer that starts a T3 Code thread from any board, with the project picker
/// and the project's skills and commands after `/`. Makes a card for the session and starts its agent.
/// Opened for the whole board (⌘N), it can make a new board instead.
struct QuickTaskSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(LinearSync.self) private var linear
    @Environment(\.dismiss) private var dismiss
    @AppStorage(RuntimeRegistry.rexEnabledKey) private var rexEnabled = false
    var boardID: UUID
    /// The column the card goes in; nil means In Progress.
    var columnID: UUID? = nil
    enum NewItem: String, CaseIterable, Identifiable {
        case session = "T3 Session", board = "Board"
        var id: String { rawValue }
    }
    @State private var item: NewItem = .session
    @State private var prompt = ""
    @State private var images: [ComposerImage] = []
    @State private var composerHeight: CGFloat = ComposerTextView.minHeight
    @State private var measuredComposerHeight: CGFloat = 0
    @State private var composerFocused = false
    @State private var dropTargeted = false
    @State private var textDropTargeted = false
    @State private var focusRequest = 0
    @State private var cursorRequest: ComposerTextView.CursorRequest?
    @State private var selectedRuntime: AgentRuntimeKind = .t3
    @State private var projects: [T3Project] = []
    @State private var link: T3Link?
    @State private var t3Providers: [T3Provider] = []
    /// The model (and optional reasoning level) chosen for this session; nil follows the board/project default.
    @State private var t3ModelSelection: T3ThreadModelSelection?
    /// Resolved default model for the current board and selected T3 project.
    @State private var defaultT3ModelSelection: T3ThreadModelSelection?
    @State private var localRepos: [LocalRepo] = []
    @State private var rexLink: RexWorkspaceLink?
    @State private var rexCLI: RexCLIProvider = .claude
    @State private var rexModel = ""
    @State private var rexRepoError: String?
    @State private var useWorktree = true
    @State private var handsOff = true
    /// "Create Linear ticket" as changed in this sheet; nil shows the board's remembered choice.
    @State private var ticketChoice: Bool?
    /// A Linear ticket the prompt names that no card has yet; offered as "Link this card to …".
    @State private var linkableRef: String?
    @State private var linkTicket = true
    /// The new card's PR labels if changed from the board's (empty: none); nil uses the board's.
    @State private var labelOverride: [String]?
    @State private var showLabels = false
    @State private var started = false
    // `/` completion
    @State private var skills: [T3Skill] = []
    @State private var matches: [T3Skill] = []
    @State private var slash: SlashToken?
    @State private var highlighted = 0
    /// The `/word` (by its start) the user closed the list for with Escape.
    @State private var dismissedSlashAt: Int?
    // Existing sessions the prompt seems to be about
    @State private var suggestions: [SessionSuggestion] = []
    /// Cards whose suggestion the user closed; cleared when the prompt is emptied.
    @State private var dismissedSuggestions: Set<UUID> = []

    struct SlashToken: Equatable {
        var range: NSRange
        var query: String
    }

    /// Link the new card to `linkableRef` once its agent starts (Linear configured, box checked).
    private var linking: Bool { linkableRef != nil && linkTicket && linear.isConfigured }

    private var effectiveWorkspaceRoot: String? {
        selectedRuntime == .rex ? rexLink?.repoPath : link?.workspaceRoot
    }

    private var effectiveBaseBranch: String {
        selectedRuntime == .rex ? (rexLink?.baseBranch ?? "main") : (link?.baseBranch ?? "main")
    }

    private var effectiveT3ModelSelection: T3ThreadModelSelection? {
        t3ModelSelection ?? defaultT3ModelSelection
    }

    nonisolated static func hasPromptOrAttachments(prompt: String, attachmentCount: Int) -> Bool {
        !AppStore.quickTaskTitle(prompt).isEmpty || attachmentCount > 0
    }

    private var canStart: Bool {
        guard Self.hasPromptOrAttachments(prompt: prompt, attachmentCount: images.count) else { return false }
        if selectedRuntime == .rex {
            guard rexLink != nil else { return false }
            return BoardSettingsLogic.isValidOptionalModelSlug(rexModel)
        }
        return link != nil
    }

    /// The skills the `/word` being typed matches. Kept as state: the body and the key handler read it
    /// many times per keystroke, and filtering hundreds of skills each time made typing lag.
    private func refreshMatches() {
        guard let slash else {
            if !matches.isEmpty { matches = [] }
            return
        }
        matches = Array(T3Skills.filter(skills, query: slash.query).prefix(60))
    }

    private var listOpen: Bool {
        guard let slash, slash.range.location != dismissedSlashAt else { return false }
        return !matches.isEmpty
    }

    @ViewBuilder
    private var modeSwitcher: some View {
        if columnID == nil {
            Picker("New", selection: $item) {
                ForEach(NewItem.allCases) { choice in
                    Text(choice == .session ? (selectedRuntime == .rex ? "Rex Session" : "T3 Session") : choice.rawValue)
                        .tag(choice)
                }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
        }
    }

    var body: some View {
        // The session's state lives out here, so a look at the board form doesn't lose the prompt or its images.
        Group {
            switch item {
            case .session: sessionForm
            case .board: BoardSettingsSheet(existing: nil, headerAccessory: columnID == nil ? AnyView(modeSwitcher) : nil)
            }
        }
        .task {
            let board = store.board(boardID)
            selectedRuntime = RuntimeRegistry.interactiveRuntime(for: board)
            localRepos = await Task.detached { LocalRepoDefaults.load() }.value
            if let r = board?.rex {
                rexLink = r
                useWorktree = r.usesWorktrees
                rexCLI = r.models?.agent?.cli ?? CLIModelCatalog.defaultCLI(for: .card)
                rexModel = r.models?.agent?.model ?? ""
            } else {
                rexCLI = CLIModelCatalog.defaultCLI(for: .card)
                if let lastPath = board?.lastTaskProjectID, let match = localRepos.first(where: { $0.repoPath == lastPath }) {
                    pickRexRepo(match)
                } else if let first = localRepos.first {
                    pickRexRepo(first)
                }
            }
            if ClawbanApp.isDemo {
                let loaded = await Task.detached { T3Models.load() }.value
                t3Providers = loaded.isEmpty ? T3Models.demoProviders : loaded
            } else if T3Client.isInstalled && board?.rex == nil {
                async let loadedProjects = Task.detached { T3Client.projects() }.value
                async let loadedProviders = Task.detached { T3Models.load() }.value
                projects = await loadedProjects
                t3Providers = await loadedProviders
                if let board,
                   let id = AppStore.quickTaskProjectID(board: board, projects: projects),
                   let p = projects.first(where: { $0.id == id }) {
                    pick(p)
                }
            }
        }
        .onChange(of: selectedRuntime) { _, rt in
            if rt == .rex {
                useWorktree = rexLink?.usesWorktrees ?? true
            } else {
                if projects.isEmpty && T3Client.isInstalled {
                    Task { projects = await Task.detached { T3Client.projects() }.value }
                }
                if t3Providers.isEmpty && !ClawbanApp.isTesting {
                    Task {
                        if ClawbanApp.isDemo {
                            let loaded = await Task.detached { T3Models.load() }.value
                            t3Providers = loaded.isEmpty ? T3Models.demoProviders : loaded
                        } else if T3Client.isInstalled {
                            t3Providers = await Task.detached { T3Models.load() }.value
                        }
                    }
                }
                useWorktree = link?.usesWorktrees ?? true
            }
        }
        .task(id: "\(selectedRuntime.rawValue)|\(link?.projectID ?? "")") {
            guard selectedRuntime == .t3 else { return }
            let board = store.board(boardID)
            if let configured = T3Client.configuredModel(for: .agent, board: board) {
                defaultT3ModelSelection = T3ThreadModelSelection(provider: configured.provider, model: configured.model)
                return
            }
            if ClawbanApp.isDemo {
                defaultT3ModelSelection = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-opus-5-5",
                                                                 options: [.init(id: "effort", value: .string("high"))])
                return
            }
            guard let projectID = link?.projectID, !ClawbanApp.isTesting, T3Client.isInstalled else {
                defaultT3ModelSelection = nil
                return
            }
            let resolved = await Task.detached { await T3Client.resolveModelSelection(projectID: projectID) }.value
            guard !Task.isCancelled else { return }
            defaultT3ModelSelection = resolved
        }
        .task(id: "\(selectedRuntime.rawValue)|\(effectiveWorkspaceRoot ?? "")") {
            let rt = selectedRuntime
            let root = effectiveWorkspaceRoot
            skills = await Task.detached {
                SkillCatalog.discover(for: rt, workspaceRoot: root)
            }.value
            highlighted = 0
            refreshMatches()
        }
        .onChange(of: slash) { refreshMatches() }
        .task(id: prompt) {
            // Debounced: typing stays smooth, and the banner doesn't flicker mid-word.
            if prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                suggestions = []
                dismissedSuggestions = []
                linkableRef = nil
                return
            }
            try? await Task.sleep(for: .milliseconds(250))
            guard !Task.isCancelled else { return }
            // The matching walks every card title, so it runs off the main thread on a snapshot.
            let text = prompt
            let order = store.sessionSearchOrder()
            let cards = store.data.cards
            let (found, ref) = await Task.detached(priority: .userInitiated) {
                (AgentSearch.sessionSuggestions(prompt: text, cards: order),
                 AgentSearch.unattachedLinearReference(in: text, cards: cards))
            }.value
            guard !Task.isCancelled else { return }
            suggestions = found
            linkableRef = ref
        }
        .onDisappear {
            // Images never sent are copies in Clawban's attachments folder.
            if !started { images.forEach(MateAttachments.discard) }
        }
    }

    private var sessionForm: some View {
        SheetChrome(
            title: selectedRuntime == .rex ? "New Rex Session" : "New T3 Session",
            systemImage: "bolt.fill",
            subtitle: selectedRuntime == .rex
                ? "Start a coding agent in Rex. Works in its own worktree and gets a card on this board."
                : "Start a coding agent in T3 Code. Works in its own branch and gets a card on this board.",
            cancelTitle: "Cancel",
            cancelShortcut: listOpen ? nil : .cancelAction,
            onCancel: { dismiss() },
            primaryTitle: pastedSession != nil ? "Open Session" : "Start Session ⌘⏎",
            primaryDisabled: !canStart && pastedSession == nil,
            primaryShortcut: KeyboardShortcut(.return, modifiers: .command),
            primaryHelp: pastedSession != nil ? "Open the session that has this PR (⏎ or ⌘↩)" : "Start Session (⏎ or ⌘↩)",
            onPrimary: start
        ) {
            modeSwitcher
        } body: {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    if rexEnabled && T3Client.isInstalled && store.board(boardID)?.hasAgentWorkspace != true {
                        Picker("Runtime", selection: $selectedRuntime) {
                            Text("T3 Code").tag(AgentRuntimeKind.t3)
                            Text("Rex").tag(AgentRuntimeKind.rex)
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .frame(width: 200)
                        .accessibilityLabel("Session runtime")
                    }

                    composer

                    if listOpen {
                        skillList
                    }

                    if !visibleSuggestions.isEmpty {
                        suggestionBanner
                    }

                    // 11pt mono workspace / worktree / hands-off status rail + controls
                    VStack(alignment: .leading, spacing: 10) {
                        HStack(spacing: 6) {
                            MonoBadge(
                                text: selectedRuntime == .rex
                                    ? (rexLink?.repoTitle ?? "no repo")
                                    : (link?.projectTitle ?? "no project"),
                                tint: effectiveWorkspaceRoot == nil ? Theme.amberText : nil
                            )
                            MonoBadge(text: useWorktree ? "worktree:\(effectiveBaseBranch)" : "in-place")
                            MonoBadge(text: handsOff ? "hands-off" : "captain-managed")
                            Spacer(minLength: 4)
                            if !skills.isEmpty {
                                Text("/ · \(skills.count) skills")
                                    .dsFont(.mono)
                                    .foregroundStyle(Theme.textFaint)
                            }
                        }

                        SettingsCardDivider()

                        if selectedRuntime == .rex {
                            rexControls
                        } else {
                            VStack(alignment: .leading, spacing: 8) {
                                HStack(spacing: 8) {
                                    Text("Project").dsFont(.meta).foregroundStyle(Theme.textDim)
                                        .frame(width: 44, alignment: .leading)
                                    T3ProjectPicker(selected: link, projects: { projects }) { pick($0) }
                                    Spacer()
                                    if let board = store.board(boardID) {
                                        MonoBadge(text: ThreadTitle.prefix(board: board.name).trimmingCharacters(in: .whitespaces))
                                            .help("New threads are titled with the board so they stand out in T3 Code")
                                    }
                                }
                                if !t3Providers.isEmpty || effectiveT3ModelSelection != nil {
                                    HStack(spacing: 8) {
                                        Text("Model").dsFont(.meta).foregroundStyle(Theme.textDim)
                                            .frame(width: 44, alignment: .leading)
                                        T3SessionModelControls(
                                            selection: effectiveT3ModelSelection,
                                            defaultSelection: defaultT3ModelSelection,
                                            providers: t3Providers,
                                            isOverridden: t3ModelSelection != nil,
                                            onSelect: { t3ModelSelection = $0 },
                                            onResetToDefault: { t3ModelSelection = nil }
                                        )
                                        Spacer(minLength: 0)
                                    }
                                }
                                if projects.isEmpty {
                                    Text(T3Client.isInstalled ? "No T3 Code projects found. Add the repo in T3 Code first."
                                                              : "T3 Code's CLI isn't installed (~/.t3/bin/t3). Open T3 Code once to install it.")
                                        .dsFont(.meta).foregroundStyle(Theme.amberText)
                                }
                            }
                        }

                        SettingsCardDivider()

                        VStack(alignment: .leading, spacing: 6) {
                            Toggle("Work in a new worktree off \(effectiveBaseBranch)", isOn: $useWorktree)
                                .toggleStyle(.checkbox)
                                .dsFont(.body)
                            Toggle("Captain hands-off — the board's captain leaves this card alone", isOn: $handsOff)
                                .toggleStyle(.checkbox)
                                .dsFont(.body)
                            if linear.isConfigured, let ref = linkableRef {
                                Toggle("Link this card to \(ref)", isOn: $linkTicket)
                                    .toggleStyle(.checkbox)
                                    .dsFont(.body)
                                    .help(store.board(boardID)?.isLinear == true
                                          ? "The card syncs with \(ref) instead of creating a new ticket"
                                          : "Attach \(ref) to the card for reference")
                            }
                            if store.board(boardID)?.isLinear == true && !linking {
                                CreateTicketToggle(isOn: createTicket)
                            }
                        }
                    }
                    .padding(12)
                    .background(Theme.column, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))

                    labelsRow
                }
                .padding(16)
            }
        } footerLeading: {
            Text(selectedRuntime == .rex
                 ? "⏎ start · ⇧⏎ new line · / skills"
                 : "⏎ start · ⇧⏎ new line · / skills · card takes thread title")
                .dsFont(.meta)
                .foregroundStyle(Theme.textFaint)
                .lineLimit(1)
        }
        .frame(width: 580, height: 560)
        .overlay {
            if dropTargeted || textDropTargeted {
                RoundedRectangle(cornerRadius: DS.Radius.lg)
                    .strokeBorder(Theme.focusRing, style: StrokeStyle(lineWidth: 2, dash: [6]))
                    .background(Theme.selectionFill, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
                    .overlay(Label("Drop files to attach", systemImage: "paperclip").dsFont(.body, weight: .semibold).foregroundStyle(Theme.text))
                    .padding(8)
                    .allowsHitTesting(false)
            }
        }
        .onDrop(of: MateAttachments.dropContentTypes, isTargeted: $dropTargeted) { providers in
            handleDrop(providers)
        }
    }

    private static let composerMinHeight: CGFloat = 96
    private var composerBoxHeight: CGFloat {
        measuredComposerHeight > 0
            ? measuredComposerHeight
            : max(composerHeight, Self.composerMinHeight) + (images.isEmpty ? 0 : 66) + 46
    }

    private var composer: some View {
        VStack(alignment: .leading, spacing: 8) {
            if !images.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(images) { img in
                            ComposerThumbnail(image: img, onRemove: { remove(img) }, onOpen: { NSWorkspace.shared.open(img.url) })
                        }
                    }
                    .padding(.top, 5).padding(.trailing, 5)
                }
                .frame(height: 58)
            }
            ZStack(alignment: .topLeading) {
                if prompt.isEmpty {
                    Text(images.isEmpty ? "What should the agent do? Type / for skills and commands."
                                        : "Add instructions, or start with the attached files.")
                        .uiFont(size: 13).foregroundStyle(Theme.textFaint)
                        .padding(.leading, 4).padding(.top, 1)
                        .allowsHitTesting(false)
                }
                ComposerTextView(text: $prompt, height: $composerHeight, focusRequest: focusRequest,
                                 onSubmit: start,
                                 onImages: { images.append(contentsOf: $0) },
                                 onFocusChange: { composerFocused = $0 },
                                 fontSize: 13, maximumHeight: 260,
                                 onCursorChange: { text, cursor in
                                     DispatchQueue.main.async { updateSlash(text: text, cursor: cursor) }
                                 },
                                 onKey: handleKey,
                                 cursorRequest: cursorRequest,
                                 onDragTargeted: { textDropTargeted = $0 })
                    .frame(height: composerHeight)
            }
            .frame(minHeight: Self.composerMinHeight, alignment: .topLeading)
            .contentShape(Rectangle())
            .onTapGesture { focusRequest += 1 }
            HStack(spacing: 8) {
                Button(action: pickFiles) {
                    HStack(spacing: 4) {
                        Image(systemName: "paperclip").uiFont(size: 11.5)
                        Text("Attach").uiFont(size: 11.5)
                    }
                    .foregroundStyle(Theme.textDim)
                    .padding(.horizontal, 6).padding(.vertical, 3)
                    .background(Theme.ink.opacity(0.05), in: RoundedRectangle(cornerRadius: 5))
                    .contentShape(RoundedRectangle(cornerRadius: 5))
                }
                .buttonStyle(.plain)
                .help("Attach files or media (or drag & drop / paste ⌘V)")
                .accessibilityLabel("Attach files")
                Text(images.isEmpty ? "Drop files or paste ⌘V"
                                    : (images.count == 1 ? "1 attachment" : "\(images.count) attachments"))
                    .uiFont(size: 11).foregroundStyle(Theme.textFaint)
                Spacer()
            }
        }
        .padding(.horizontal, 10).padding(.top, 10).padding(.bottom, 8)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg)
            .strokeBorder(composerFocused ? Theme.focusRing : Theme.hairlineStrong, lineWidth: 1))
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { measuredComposerHeight = $0 }
    }

    private var skillList: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 1) {
                    ForEach(Array(matches.enumerated()), id: \.element.id) { i, skill in
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Image(systemName: skill.kind == .command ? "chevron.right.square" : "sparkles")
                                .dsFont(.micro)
                                .foregroundStyle(i == highlighted ? Theme.text : Theme.textFaint)
                                .frame(width: 14)
                            Text("/\(skill.name)")
                                .dsFont(.mono, weight: .semibold)
                                .foregroundStyle(Theme.text)
                                .lineLimit(1)
                                .layoutPriority(1)
                            Text(skill.description)
                                .dsFont(.meta).foregroundStyle(Theme.textDim)
                                .lineLimit(1)
                            Spacer(minLength: 0)
                            if skill.source != .user {
                                Text(skill.source.rawValue).dsFont(.micro).foregroundStyle(Theme.textFaint)
                            }
                        }
                        .padding(.horizontal, 8).padding(.vertical, 5)
                        .background(i == highlighted ? Theme.selectionFill : Color.clear,
                                    in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                        .overlay(
                            RoundedRectangle(cornerRadius: DS.Radius.sm)
                                .strokeBorder(i == highlighted ? Theme.selectionBorder : .clear, lineWidth: 1)
                        )
                        .contentShape(Rectangle())
                        .onTapGesture { choose(skill) }
                        .onHover { if $0 { highlighted = i } }
                        .id(skill.id)
                    }
                }
                .padding(4)
            }
            .frame(maxWidth: .infinity)
            .frame(height: min(CGFloat(matches.count) * 26 + 8, 210))
            .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
            .onChange(of: highlighted) { _, i in
                if matches.indices.contains(i) { proxy.scrollTo(matches[i].id) }
            }
        }
    }

    /// Suggestions still worth showing: the card still exists and the user hasn't closed it.
    private var visibleSuggestions: [(suggestion: SessionSuggestion, card: Card)] {
        suggestions.compactMap { s in
            guard !dismissedSuggestions.contains(s.cardID), let card = store.card(s.cardID) else { return nil }
            return (s, card)
        }
    }

    /// The session that has the PR the prompt links to, while the user hasn't chosen to start a new one anyway.
    private var pastedSession: Card? {
        visibleSuggestions.first { $0.suggestion.kind == .pullRequest }?.card
    }

    /// "Already in progress": sessions the prompt seems to duplicate, with a way to go there instead.
    private var suggestionBanner: some View {
        let rows = visibleSuggestions
        let pr = rows.contains { $0.suggestion.kind == .pullRequest }
        let ticket = pr || rows.contains { $0.suggestion.kind == .ticket }
        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: ticket ? "exclamationmark.triangle.fill" : "rectangle.on.rectangle")
                    .uiFont(size: 10.5)
                    .foregroundStyle(ticket ? Theme.amber : Theme.textDim)
                Text(pr ? "This PR already has a session"
                        : ticket ? "This ticket already has a session in progress" : "Similar sessions in progress")
                    .uiFont(size: 11.5, weight: .semibold)
                    .foregroundStyle(Theme.textDim)
                Spacer()
                Button { dismissedSuggestions.formUnion(rows.map(\.suggestion.cardID)) } label: {
                    Image(systemName: "xmark").uiFont(size: 9.5, weight: .semibold)
                        .foregroundStyle(Theme.textFaint)
                        .frame(width: 16, height: 16)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("Hide — start a new session anyway")
            }
            ForEach(rows, id: \.suggestion.cardID) { row in
                suggestionRow(row.card, kind: row.suggestion.kind)
            }
        }
        .padding(.horizontal, 10).padding(.vertical, 8)
        .background((ticket ? Theme.amber : Theme.accent).opacity(0.07), in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8)
            .strokeBorder((ticket ? Theme.amber : Theme.hairlineStrong).opacity(ticket ? 0.35 : 1), lineWidth: 0.75))
    }

    private func suggestionRow(_ card: Card, kind: SessionSuggestion.Kind) -> some View {
        let yourTurn = store.awaitsUser(card)
        let boardName = store.board(card.boardID)?.name
        let state = card.agent?.displayState(awaitingUser: yourTurn) ?? ""
        return HStack(spacing: 7) {
            Image(systemName: card.agent?.symbol(awaitingUser: yourTurn) ?? "gearshape")
                .uiFont(size: 11)
                .foregroundStyle(card.agent?.tint(awaitingUser: yourTurn) ?? Theme.textDim)
                .frame(width: 14)
            if let id = card.linearIssue?.identifier {
                Text(id)
                    .uiFont(size: 11, weight: .semibold, design: .monospaced)
                    .foregroundStyle(kind == .ticket ? Theme.text : Theme.textDim)
            }
            VStack(alignment: .leading, spacing: 1) {
                Text(card.title)
                    .uiFont(size: 12).foregroundStyle(Theme.text)
                    .lineLimit(1).truncationMode(.tail)
                Text([kind == .similar ? "Similar session" : nil, boardName, state]
                        .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · "))
                    .uiFont(size: 10.5).foregroundStyle(Theme.textFaint)
                    .lineLimit(1)
            }
            .layoutPriority(-1)
            Spacer(minLength: 4)
            if kind == .pullRequest, card.agent?.canChat == true {
                Button { openChat(card) } label: { Label("Open Chat", systemImage: "bubble.left.fill") }
                    .buttonStyle(ActionButtonStyle(tier: .secondary, tint: SessionLinkTarget.current == .clawban ? Theme.accent : nil))
                    .help("Open this session's chat here instead of starting a new one")
            }
            if let agent = card.agent, AgentOpener.canOpen(agent: agent) {
                Button {
                    openInAgentApp(card)
                } label: { AgentOpenLabel(runtime: agent.effectiveRuntime) }
                .buttonStyle(ActionButtonStyle(tier: .secondary, tint: (kind == .ticket || (kind == .pullRequest && SessionLinkTarget.current == .agentApp)) ? Theme.accent : nil))
                .help("Open this session in \(agent.effectiveRuntime == .rex ? "Rex" : "T3 Code") instead of starting a new one")
            }
            Button("Show Card") {
                store.selectedBoardID = card.boardID
                store.selectedCardID = card.id
                dismiss()
            }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
            .help("Show the card on its board")
        }
    }

    private func updateSlash(text: String, cursor: Int) {
        let token = T3Skills.slashToken(in: text, cursor: cursor).map { SlashToken(range: $0.range, query: $0.query) }
        if token?.query != slash?.query || token?.range.location != slash?.range.location { highlighted = 0 }
        slash = token
        if token == nil || token?.range.location != dismissedSlashAt { dismissedSlashAt = nil }
    }

    private func handleKey(_ key: ComposerTextView.ComposerKey) -> Bool {
        guard listOpen else {
            if key == .escape { dismiss(); return true }
            return false
        }
        switch key {
        case .up: highlighted = max(highlighted - 1, 0)
        case .down: highlighted = min(highlighted + 1, matches.count - 1)
        case .submit, .tab: if matches.indices.contains(highlighted) { choose(matches[highlighted]) }
        case .escape: dismissedSlashAt = slash?.range.location
        }
        return true
    }

    private func choose(_ skill: T3Skill) {
        guard let slash else { return }
        let result = T3Skills.insert(skill, into: prompt, replacing: slash.range)
        prompt = result.text
        cursorRequest = .init(location: result.cursor)
        self.slash = nil
        focusRequest += 1
    }

    private func remove(_ img: ComposerImage) {
        images.removeAll { $0.id == img.id }
        MateAttachments.discard(img)
    }

    private func pickFiles() {
        if let picked = MateAttachments.pickFiles() {
            images += picked
        }
        focusRequest += 1
    }

    private func handleDrop(_ providers: [NSItemProvider]) -> Bool {
        MateAttachments.loadDropped(providers) { images.append($0) }
    }

    /// Collapsed by default: a button that shows which labels the session's PRs get, opening the picker.
    @ViewBuilder private var labelsRow: some View {
        let boardLabels = store.board(boardID)?.agentPRLabels ?? []
        let labels = labelOverride ?? boardLabels
        VStack(alignment: .leading, spacing: 6) {
            Button { withAnimation(.easeOut(duration: 0.12)) { showLabels.toggle() } } label: {
                HStack(spacing: 5) {
                    Image(systemName: showLabels ? "chevron.down" : "chevron.right").uiFont(size: 9, weight: .semibold)
                    Text(labelOverride == nil ? "PR labels" : "PR labels · for this session").uiFont(size: 12)
                    if !showLabels, labelOverride != nil || !labels.isEmpty {
                        Text(labels.isEmpty ? "none" : PRLabelLogic.format(labels))
                            .uiFont(size: 11).foregroundStyle(Theme.textFaint).lineLimit(1)
                    }
                }
                .foregroundStyle(Theme.textDim)
            }
            .buttonStyle(.plain)
            if showLabels {
                PRLabelsField(boardLabels: boardLabels, repoRoot: effectiveWorkspaceRoot, initial: labelOverride) { labelOverride = $0 }
            }
        }
    }

    @ViewBuilder
    private var rexControls: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text("Repo").dsFont(.meta).foregroundStyle(Theme.textDim)
                Menu {
                    if localRepos.isEmpty {
                        Text("No registered local repositories")
                    } else {
                        ForEach(localRepos) { repo in
                            Button("\(repo.title) — \(T3ProjectPicker.abbreviate(repo.repoPath))") {
                                pickRexRepo(repo)
                            }
                        }
                    }
                    Divider()
                    Button("Choose folder…", action: chooseRexFolder)
                } label: {
                    HStack(spacing: 6) {
                        RexLogo(size: 13)
                        Text(rexLink?.repoTitle ?? "Choose a repo…")
                            .foregroundStyle(rexLink == nil ? Theme.amberText : Theme.text)
                        MenuChevron()
                    }
                    .dsFont(.meta, weight: .semibold)
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .padding(.horizontal, 8).padding(.vertical, 5)
                .background(Theme.ink.opacity(0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
                .fixedSize()
                .accessibilityLabel("Rex repository")
                .accessibilityValue(rexLink?.repoTitle ?? "None")

                Button("Choose folder…", action: chooseRexFolder)
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .accessibilityLabel("Choose local git folder")

                Spacer()
            }
            if let rexRepoError {
                Text(rexRepoError).dsFont(.meta).foregroundStyle(Theme.redText)
            }
            HStack(spacing: 8) {
                Text("CLI").dsFont(.meta).foregroundStyle(Theme.textDim)
                Picker("CLI", selection: $rexCLI) {
                    ForEach(RexCLIProvider.allCases) { cli in
                        Text(cli.displayName).tag(cli)
                    }
                }
                .labelsHidden()
                .frame(width: 150)
                .accessibilityLabel("Rex CLI provider")
                TextField("Model slug (optional)", text: $rexModel)
                    .dsFont(.mono)
                    .panelField(verticalPadding: 4)
                    .accessibilityLabel("Optional Rex model slug")
            }
            if !BoardSettingsLogic.isValidOptionalModelSlug(rexModel) {
                Text("Invalid model slug. Allowed: letters, digits, ., _, :, /, - (max 80 chars).")
                    .dsFont(.meta).foregroundStyle(Theme.redText)
            }
        }
    }

    private func pickRexRepo(_ repo: LocalRepo) {
        let boardRex = store.board(boardID)?.rex
        rexLink = RexWorkspaceLink(
            repoPath: repo.repoPath,
            repoTitle: repo.title,
            baseBranch: repo.defaultBranch,
            autoMoveCards: boardRex?.autoMoveCards ?? true,
            moveToReviewOnFinish: boardRex?.moveToReviewOnFinish,
            projectFolder: nil,
            useClove: boardRex?.useClove ?? repo.isCloveInitialized,
            approveCloveSteps: boardRex?.approveCloveSteps,
            autoRemoveCleanWorktree: boardRex?.autoRemoveCleanWorktree,
            sessionName: boardRex?.sessionName,
            models: boardRex?.models
        )
        useWorktree = rexLink?.usesWorktrees ?? true
    }

    private func chooseRexFolder() {
        rexRepoError = nil
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "Choose Repository"
        guard panel.runModal() == .OK, let url = panel.url else {
            focusRequest += 1
            return
        }
        let path = url.path
        Task {
            let cloveRepos = await LocalRepoDefaults.cloveInitializedRepos()
            let result: Result<LocalRepo, Error> = await Task.detached {
                Result { try LocalRepoDefaults.register(folderPath: path, cloveRepos: cloveRepos) }
            }.value
            switch result {
            case .success(let repo):
                localRepos = LocalRepoDefaults.load()
                pickRexRepo(repo)
            case .failure(let err):
                rexRepoError = err.localizedDescription
            }
            // Return keyboard focus to the prompt composer right after NSOpenPanel closes.
            focusRequest += 1
        }
    }

    private var createTicket: Binding<Bool> {
        Binding(get: { ticketChoice ?? store.board(boardID)?.createsTicketsForSessions ?? true },
                set: { ticketChoice = $0 })
    }

    private func pick(_ project: T3Project) {
        link = T3Link.link(for: project, board: store.board(boardID)?.t3)
        if selectedRuntime == .t3 {
            useWorktree = link?.usesWorktrees ?? true
        }
    }

    /// The card's chat in Clawban's side panel.
    private func openChat(_ card: Card) {
        guard store.openAgentChat(cardID: card.id) else { return openInAgentApp(card) }
        dismiss()
    }

    /// The card's thread in T3 Code or Rex; the card on its board when it has nothing to open.
    private func openInAgentApp(_ card: Card) {
        if let agent = card.agent, AgentOpener.canOpen(agent: agent) {
            let store = store
            Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
        } else {
            store.selectedBoardID = card.boardID
            store.selectedCardID = card.id
        }
        dismiss()
    }

    /// ⌘N with a PR link a session already has goes to that session, as Settings says, instead of starting another.
    private func openPastedSession() -> Bool {
        guard let card = store.sessionForPastedPR(prompt), !dismissedSuggestions.contains(card.id) else { return false }
        switch SessionLinkTarget.current {
        case .clawban: openChat(card)
        case .agentApp: openInAgentApp(card)
        }
        return true
    }

    private func start() {
        guard !listOpen else { return }
        if openPastedSession() { return }
        guard canStart else { return }
        let text = MateAttachments.messageText(prompt, images: images)
        // Linking to an existing ticket replaces creating a new one (and leaves the remembered choice alone).
        let ref = linking ? linkableRef : nil
        let ticket = ref == nil ? createTicket.wrappedValue : false
        let card: Card?
        if selectedRuntime == .rex {
            guard var rex = rexLink else { return }
            let trimmedModel = rexModel.trimmingCharacters(in: .whitespacesAndNewlines)
            var models = rex.models ?? BoardRexModels()
            models.agent = RexCLIChoice(cli: rexCLI, model: trimmedModel.isEmpty ? nil : trimmedModel)
            rex.models = models
            card = store.addQuickTask(prompt: text, boardID: boardID, rex: rex, handsOff: handsOff,
                                      columnID: columnID, createLinearIssue: ticket)
        } else {
            guard let link else { return }
            card = store.addQuickTask(prompt: text, boardID: boardID, t3: link, handsOff: handsOff,
                                      columnID: columnID, createLinearIssue: ticket)
        }
        guard let card else { return }
        if ref == nil { store.setCreateTicketForSessions(ticket, for: boardID) }
        started = true
        if let labelOverride { store.setPRLabelOverride(labelOverride, cardID: card.id) }
        let worktree = useWorktree
        let chosenModel = selectedRuntime == .t3 ? t3ModelSelection?.choice : nil
        let chosenModelOptions = selectedRuntime == .t3 ? (t3ModelSelection?.options ?? []) : []
        let store = store, agents = agents
        let client = ref == nil ? nil : linear.client
        Task {
            await agents.startAgent(cardID: card.id, useWorktree: worktree,
                                    model: chosenModel, modelOptions: chosenModelOptions)
            if let ref, let client { await Self.linkTicket(ref, client: client, cardID: card.id, store: store) }
        }
        dismiss()
    }

    /// After the agent has started: attach the ticket the prompt named. On a Linear board the card takes the ticket's
    /// title (so the thread's generated title can't rename the real ticket); on a personal board it's a reference.
    /// Nothing here can fail the session: a problem becomes a notice on the board.
    @MainActor
    static func linkTicket(_ ref: String, client: LinearClient, cardID: UUID, store: AppStore) async {
        do {
            let issue = try await client.issue(idOrIdentifier: ref)
            guard let card = store.card(cardID) else { return }
            let onLinearBoard = store.board(card.boardID)?.isLinear == true
            try store.linkLinearIssue(cardID: cardID, issue: issue, useTicketTitle: onLinearBoard)
        } catch {
            store.notice = "Couldn't link \(ref): \(error.localizedDescription)"
        }
    }
}

/// "Create Linear ticket" in New T3 Session and Import T3 Session (Linear boards only). Off makes the card
/// local-only. The board remembers the last choice.
struct CreateTicketToggle: View {
    @Binding var isOn: Bool

    var body: some View {
        Toggle("Create Linear ticket", isOn: $isOn)
            .toggleStyle(.checkbox)
            .uiFont(size: 12)
            .help(isOn ? "The card becomes a Linear issue on the next sync"
                       : "The card stays on this board and never syncs to Linear (you can create the ticket later)")
    }
}
