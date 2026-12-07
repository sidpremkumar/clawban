import SwiftUI

/// Board Settings' "Labels for agent PRs" editor. With a repo and a signed-in gh it lists the repo's labels
/// (chips plus a searchable "Add label" popover); otherwise, or when loading fails, a comma-separated text
/// field. Either way it edits `text`, the same comma-separated string the sheet saves.
struct PRLabelPicker: View {
    @Binding var text: String
    /// The board's repo folder (its T3 project's workspaceRoot).
    var repoRoot: String?
    /// The gh binary when installed and signed in.
    var ghPath: String?
    var loader: GitHubLabelLoader
    /// Repos of cards with their own project, other than the board's.
    var otherRepos: [String] = []
    /// Labels that apply anyway (the board's), shown greyed and not removable. Only used with `compact`.
    var inherited: [String] = []
    /// A themed one-row layout for the card panel and the New T3 Session sheet, with its own help text.
    var compact = false
    var compactHelp: String?

    @State private var showingList = false
    @State private var query = ""

    private var selected: [String] { PRLabelLogic.parse(text) }
    private var canPick: Bool { repoRoot != nil && ghPath != nil }
    private var state: GitHubLabelLoader.State? { repoRoot.flatMap { loader.state(for: $0) } }
    private var repoName: String { repoRoot.map { URL(fileURLWithPath: $0).lastPathComponent } ?? "the repo" }

    var body: some View {
        Group {
            if canPick, case .failed(let message)? = state {
                textField
                HStack(alignment: .firstTextBaseline) {
                    Label("Couldn't load labels: \(message)", systemImage: "exclamationmark.triangle.fill")
                        .font(.caption).foregroundStyle(.orange)
                    Spacer()
                    Button("Retry") { Task { await load(force: true) } }.controlSize(.small)
                }
            } else if canPick {
                picker
            } else {
                textField
            }
            if !helpText.isEmpty { Text(helpText).font(.caption).foregroundStyle(.secondary) }
        }
        .task(id: "\(repoRoot ?? "")|\(ghPath ?? "")") { await load(force: false) }
    }

    private var helpText: String {
        if compact { return compactHelp ?? "" }
        var s = canPick && !isFailed
            ? "GitHub labels from \(repoName), added once to each PR an agent opens for this board."
            : "Comma-separated GitHub labels added once to each PR an agent opens for this board. They must already exist in the repo."
        if !otherRepos.isEmpty {
            s += " Some cards use another repo; the labels must exist in each repo."
        }
        return s
    }

    private var isFailed: Bool {
        if case .failed? = state { return true }
        return false
    }

    private func load(force: Bool) async {
        guard let repoRoot, let ghPath else { return }
        await loader.load(root: repoRoot, force: force, runner: GitHubLabelLoader.ghRunner(ghPath))
    }

    private func setSelected(_ labels: [String]) { text = PRLabelLogic.format(labels) }

    // MARK: Text field fallback

    private var textField: some View {
        VStack(alignment: .leading, spacing: 6) {
            if compact { inheritedChips }
            TextField("Labels", text: $text, prompt: Text("security-audit, ai-generated"))
        }
    }

    @ViewBuilder private var inheritedChips: some View {
        if !inherited.isEmpty {
            FlowLayout(spacing: 5) {
                ForEach(inherited, id: \.self) { name in
                    Text(name).lineLimit(1)
                        .font(.caption.weight(.medium)).foregroundStyle(.secondary)
                        .padding(.horizontal, 7).padding(.vertical, 2)
                        .background(Color.secondary.opacity(0.12), in: Capsule())
                        .overlay(Capsule().strokeBorder(Color.secondary.opacity(0.3), style: StrokeStyle(lineWidth: 1, dash: [3, 2])))
                        .help("From the board's PR labels")
                }
                Text("from board").font(.caption2).foregroundStyle(.tertiary)
            }
        }
    }

    // MARK: Picker

    private var labels: [GitHubLabel]? {
        if case .loaded(let l)? = state { return l }
        return nil
    }

    @ViewBuilder private var picker: some View {
        if compact {
            pickerBody(alignment: .leading)
        } else {
            LabeledContent("Labels") { pickerBody(alignment: .trailing) }
        }
    }

    private func pickerBody(alignment: HorizontalAlignment) -> some View {
        VStack(alignment: alignment, spacing: 6) {
            if compact { inheritedChips }
                if !selected.isEmpty {
                    FlowLayout(spacing: 5) {
                        ForEach(selected, id: \.self) { chip($0) }
                    }
                }
                HStack(spacing: 6) {
                    if labels == nil {
                        ProgressView().controlSize(.small)
                        Text("Loading labels…").font(.caption).foregroundStyle(.secondary)
                    }
                    Button { query = ""; showingList = true } label: { Label("Add label", systemImage: "plus") }
                        .controlSize(.small)
                        .disabled(labels == nil)
                        .popover(isPresented: $showingList, arrowEdge: .bottom) { list }
                }
        }
    }

    private func chip(_ name: String) -> some View {
        let label = labels.flatMap { GitHubLabelLogic.label(named: name, in: $0) }
        let missing = labels != nil && label == nil
        let bg = label.flatMap { Color(hex: $0.colorHex) } ?? Color.secondary.opacity(0.2)
        let fg: Color = label.map { GitHubLabelLogic.usesDarkText($0.colorHex) ? .black : .white } ?? .primary
        return HStack(spacing: 3) {
            if missing {
                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            }
            Text(label?.name ?? name).lineLimit(1)
            Button { setSelected(GitHubLabelLogic.toggled(name, in: selected)) } label: {
                Image(systemName: "xmark").font(.system(size: 8, weight: .bold))
            }
            .buttonStyle(.plain)
            .help("Remove \(name)")
        }
        .font(.caption.weight(.medium))
        .foregroundStyle(fg)
        .padding(.horizontal, 7).padding(.vertical, 2)
        .background(bg, in: Capsule())
        .help(missing ? "Not in \(repoName): create it on GitHub or remove it." : (label?.description ?? ""))
    }

    private var list: some View {
        let all = labels ?? []
        let shown = GitHubLabelLogic.filter(all, query: query)
        return VStack(spacing: 0) {
            TextField("Search labels", text: $query)
                .textFieldStyle(.roundedBorder)
                .padding(8)
                .onSubmit { if let first = shown.first { toggle(first) } }
            Divider()
            if all.isEmpty {
                Text("\(repoName) has no labels. Create them on GitHub.")
                    .font(.caption).foregroundStyle(.secondary).padding()
                Spacer(minLength: 0)
            } else if shown.isEmpty {
                Text("No labels match.").font(.caption).foregroundStyle(.secondary).padding()
                Spacer(minLength: 0)
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(shown) { row($0) }
                    }
                    .padding(.vertical, 4)
                }
            }
        }
        .frame(width: 320, height: 320)
    }

    private func row(_ label: GitHubLabel) -> some View {
        Button { toggle(label) } label: {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: "checkmark")
                    .font(.caption.weight(.semibold))
                    .opacity(GitHubLabelLogic.isSelected(label.name, in: selected) ? 1 : 0)
                Circle().fill(Color(hex: label.colorHex) ?? .gray).frame(width: 10, height: 10)
                VStack(alignment: .leading, spacing: 1) {
                    Text(label.name)
                    if !label.description.isEmpty {
                        Text(label.description).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 10).padding(.vertical, 4)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func toggle(_ label: GitHubLabel) {
        // A selected name in another case is removed; a new one uses the repo's spelling.
        setSelected(GitHubLabelLogic.toggled(label.name, in: selected))
    }
}

/// The extra PR labels for one card or new session: the board's labels greyed as "from board", plus this
/// card's own, picked from the repo's labels. Used by New T3 Session and the card panel.
struct PRLabelsField: View {
    @Environment(AgentMonitor.self) private var agents
    var boardLabels: [String]
    /// The card's project folder; nil until a project is chosen.
    var repoRoot: String?
    var initial: [String]
    var onChange: ([String]) -> Void

    @State private var text = ""
    @State private var loader = GitHubLabelLoader()
    @State private var ghPath: String?

    var body: some View {
        let gh = agents.prs.gh
        PRLabelPicker(text: $text, repoRoot: repoRoot, ghPath: gh == .ready ? ghPath : nil, loader: loader,
                      inherited: boardLabels, compact: true,
                      compactHelp: "Added to this session's PRs on top of the board's labels. They must exist in the repo.")
            .onAppear { text = PRLabelLogic.format(initial) }
            .onChange(of: text) { _, new in
                let labels = PRLabelLogic.parse(new)
                if labels != PRLabelLogic.normalize(initial) { onChange(labels) }
            }
            .task(id: gh) { ghPath = await agents.prs.usableGH() }
    }
}
