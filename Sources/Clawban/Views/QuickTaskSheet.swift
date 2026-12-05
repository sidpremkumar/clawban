import SwiftUI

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
        .buttonStyle(CardButtonStyle())
    }

    static func abbreviate(_ path: String) -> String {
        path.replacingOccurrences(of: FileManager.default.homeDirectoryForCurrentUser.path, with: "~")
    }
}

/// Fire off a one-off T3 Code task from any board: makes a card for the prompt and starts its agent.
struct QuickTaskSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.dismiss) private var dismiss
    var boardID: UUID
    /// The column the card goes in; nil means In Progress.
    var columnID: UUID? = nil
    @State private var prompt = ""
    @State private var projects: [T3Project] = []
    @State private var link: T3Link?
    @State private var useWorktree = true
    @State private var handsOff = true
    @FocusState private var promptFocused: Bool

    private var canStart: Bool {
        link != nil && !AppStore.quickTaskTitle(prompt).isEmpty
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label("New T3 Session", systemImage: "bolt.fill")
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(Theme.text)
            TextField("What should the agent do?", text: $prompt, axis: .vertical)
                .lineLimit(4...12)
                .focused($promptFocused)
                .panelField(focused: promptFocused)
            HStack(spacing: 8) {
                Text("Project").font(.system(size: 12)).foregroundStyle(Theme.textDim)
                T3ProjectPicker(selected: link, projects: { projects }) { pick($0) }
            }
            if projects.isEmpty {
                Text(T3Client.isInstalled ? "No T3 Code projects found. Add the repo in T3 Code first."
                                          : "T3 Code's CLI isn't installed (~/.t3/bin/t3). Open T3 Code once to install it.")
                    .font(.system(size: 11.5)).foregroundStyle(Theme.amber)
            }
            Toggle("Work in a new worktree off \(link?.baseBranch ?? "main")", isOn: $useWorktree)
                .toggleStyle(.checkbox)
                .font(.system(size: 12))
            Toggle("Master hands-off — the board's master leaves this card alone", isOn: $handsOff)
                .toggleStyle(.checkbox)
                .font(.system(size: 12))
            HStack {
                Text("Starts a T3 thread; the card takes the thread's title.")
                    .font(.system(size: 11)).foregroundStyle(Theme.textFaint)
                Spacer()
                Button("Cancel") { dismiss() }
                    .buttonStyle(CardButtonStyle())
                    .keyboardShortcut(.cancelAction)
                Button { start() } label: { Label("Start", systemImage: "play.fill") }
                    .buttonStyle(CardButtonStyle(prominent: true))
                    .keyboardShortcut(.return, modifiers: .command)
                    .disabled(!canStart)
                    .help("Start (⌘↩)")
            }
        }
        .padding(18)
        .frame(width: 480)
        .background(Theme.column)
        .task {
            projects = T3Client.projects()
            promptFocused = true
            guard let board = store.board(boardID),
                  let id = AppStore.quickTaskProjectID(board: board, projects: projects),
                  let p = projects.first(where: { $0.id == id }) else { return }
            pick(p)
        }
    }

    private func pick(_ project: T3Project) {
        link = T3Link.link(for: project, board: store.board(boardID)?.t3)
    }

    private func start() {
        guard canStart, let link,
              let card = store.addQuickTask(prompt: prompt, boardID: boardID, t3: link, handsOff: handsOff,
                                               columnID: columnID) else { return }
        let worktree = useWorktree
        Task { await agents.startAgent(cardID: card.id, useWorktree: worktree) }
        dismiss()
    }
}
