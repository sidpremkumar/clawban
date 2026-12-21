import AppKit
import SwiftUI

/// Snapshot of the 5-item Rex readiness checklist. Probing is strictly gated on `rexEnabled == true`
/// so T3-only users incur zero subprocess spawns (`D1`).
struct RexReadinessSnapshot: Equatable, Sendable {
    enum ItemState: Equatable, Sendable {
        case ok(String)
        case warning(String)
        case error(String)
        case optional(String)
    }

    var rexCLI: ItemState
    var rexServer: ItemState
    var clove: ItemState
    var cliPaths: [RexCLIProvider: String?]
    var codexTrust: RexHookInstaller.CodexTrustStatus
    var hooksInstalled: [RexCLIProvider: Bool]
    var probeCount: Int = 0

    static func probeIfEnabled(
        rexEnabled: Bool,
        runner: @escaping ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        },
        locateRex: @escaping @Sendable () -> String? = { TrustedBinaryLocator.locateRex() },
        locateClove: @escaping @Sendable () -> String? = { TrustedBinaryLocator.locateClove() },
        locateCLI: @escaping @Sendable (RexCLIProvider) -> String? = { TrustedBinaryLocator.locateCLI($0) },
        hookPaths: RexHookInstaller.ConfigPaths = .default()
    ) async -> RexReadinessSnapshot? {
        guard rexEnabled else { return nil }

        final class Counter: @unchecked Sendable {
            private let lock = NSLock()
            private var n = 0
            func inc() { lock.withLock { n += 1 } }
            var value: Int { lock.withLock { n } }
        }
        let counter = Counter()
        let countedRunner: ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            counter.inc()
            return await runner(exe, args, cwd, env, stdin, timeout)
        }

        // 1. Rex CLI + api_revision >= 37
        let rexPath = locateRex()
        let rexCLIState: ItemState
        if let rexPath {
            do {
                let info = try await TrustedBinaryLocator.verifyRex(at: rexPath, runner: countedRunner)
                rexCLIState = .ok("v\(info.version) (API rev \(info.apiRevision))")
            } catch {
                rexCLIState = .error(error.localizedDescription)
            }
        } else {
            rexCLIState = .error("Rex CLI not found in trusted directories (~/.local/bin, /opt/homebrew/bin, Rex Server.app).")
        }

        // 2. Rex server & Remote Control (--autostart=false)
        let rexServerState: ItemState
        if let rexPath, case .ok = rexCLIState {
            let client = RexClient(runner: countedRunner, rexBinaryResolver: { rexPath })
            do {
                let sessions = try await client.listSessions()
                let clients = (try? await client.listClients()) ?? []
                let hasAppClient = clients.contains { $0.kind == "app" && $0.connectionState == "connected" }
                if hasAppClient {
                    rexServerState = .ok("Running (\(sessions.count) session\(sessions.count == 1 ? "" : "s")) · Rex.app connected")
                } else {
                    rexServerState = .warning("Server running (\(sessions.count) session\(sessions.count == 1 ? "" : "s")), but Rex.app isn't connected. \(RexClient.remoteControlWarning)")
                }
            } catch {
                rexServerState = .warning("Rex server not running — open Rex.app or start a Rex agent to launch it.")
            }
        } else {
            rexServerState = .warning("Unavailable until Rex CLI >= rev \(TrustedBinaryLocator.minimumRexAPIRevision) is installed.")
        }

        // 3. Clove >= 0.1.48 (optional)
        let cloveState: ItemState
        if let clovePath = locateClove() {
            do {
                let ver = try await TrustedBinaryLocator.verifyClove(at: clovePath, runner: countedRunner)
                cloveState = .ok("v\(ver)")
            } catch {
                cloveState = .warning(error.localizedDescription)
            }
        } else {
            cloveState = .optional("Not installed (optional — Rex falls back to git worktree).")
        }

        // 4. CLIs + Codex /hooks trust
        var cliPaths: [RexCLIProvider: String?] = [:]
        var hooksInstalled: [RexCLIProvider: Bool] = [:]
        for cli in RexCLIProvider.allCases {
            cliPaths[cli] = locateCLI(cli)
            hooksInstalled[cli] = RexHookInstaller.isInstalled(for: cli, paths: hookPaths)
        }
        let codexTrust = RexHookInstaller.codexTrustStatus(paths: hookPaths)

        return RexReadinessSnapshot(
            rexCLI: rexCLIState,
            rexServer: rexServerState,
            clove: cloveState,
            cliPaths: cliPaths,
            codexTrust: codexTrust,
            hooksInstalled: hooksInstalled,
            probeCount: counter.value
        )
    }
}

/// Settings → Rex Runtime. Collapsed with zero subprocess probes while `rexEnabled == false` (`D1`).
struct RexSettingsSection: View {
    @AppStorage(RuntimeRegistry.rexEnabledKey) private var rexEnabled = false
    @AppStorage(CLIModelCatalog.defaultCLICardKey) private var cardCLI = RexCLIProvider.claude.rawValue
    @AppStorage(CLIModelCatalog.defaultCLIMateKey) private var mateCLI = RexCLIProvider.claude.rawValue
    @AppStorage(CLIModelCatalog.defaultCLIMinionKey) private var minionCLI = RexCLIProvider.claude.rawValue

    @State private var expanded = false
    @State private var probing = false
    @State private var probeGeneration = 0
    @State private var readiness: RexReadinessSnapshot?
    @State private var hookBusy: RexCLIProvider?
    @State private var hookError: String?

    @State private var localRepos: [LocalRepo] = []
    @State private var repoError: String?
    @State private var refreshingClove = false

    @State private var showCustomArgs = false
    @State private var customArgsCLI: RexCLIProvider = .claude
    @State private var customArgs: [String] = []
    @State private var newArgDraft = ""
    @State private var newArgWarning: String?

    /// Whether `SettingsView` should collapse the T3 Code section to reduce noise on Rex-only Macs.
    static func shouldCollapseT3Section(t3Installed: Bool, rexEnabled: Bool) -> Bool {
        !t3Installed && rexEnabled
    }

    var body: some View {
        SettingsCard(section: .rex) {
            if rexEnabled {
                enableToggle
                SettingsCardDivider()
                readinessSection
                SettingsCardDivider()
                localReposSection
                SettingsCardDivider()
                globalRoleDefaultsSection
                SettingsCardDivider()
                customArgsSection
            } else {
                DisclosureGroup(isExpanded: $expanded) {
                    VStack(alignment: .leading, spacing: 8) {
                        enableToggle
                        Text("Run agents locally in Rex terminal panes using Claude Code, Codex, or Antigravity (agy). "
                             + "Off by default; existing T3 Code boards are unaffected.")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                    }
                    .padding(.top, 6)
                } label: {
                    Text("Rex Runtime (optional)")
                        .dsFont(.body, weight: .medium)
                        .foregroundStyle(Theme.text)
                        .accessibilityLabel("Rex Runtime optional settings")
                        .accessibilityValue(expanded ? "Expanded" : "Collapsed")
                }
            }
        }
        .task(id: rexEnabled) {
            guard rexEnabled else {
                probeGeneration += 1
                probing = false
                readiness = nil
                return
            }
            localRepos = LocalRepoDefaults.load()
            customArgs = CLIModelCatalog.customArgs(for: customArgsCLI)
            await runProbes()
        }
    }

    private var enableToggle: some View {
        Toggle("Enable Rex Runtime", isOn: $rexEnabled)
            .dsFont(.body)
            .accessibilityLabel("Enable Rex Runtime")
            .accessibilityValue(rexEnabled ? "On" : "Off")
    }

    // MARK: - 5-item Readiness Checklist

    @ViewBuilder
    private var readinessSection: some View {
        HStack {
            Text("Readiness").dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
            Spacer()
            if probing { Spinner(color: Theme.textDim, size: 11) }
            Button("Refresh") { Task { await runProbes() } }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .disabled(probing)
                .accessibilityLabel("Refresh Rex readiness checks")
        }

        if let r = readiness {
            readinessRow("1. Rex CLI", state: r.rexCLI)
            readinessRow("2. Rex Server & Remote Control", state: r.rexServer)
            readinessRow("3. Clove", state: r.clove)

            VStack(alignment: .leading, spacing: 4) {
                Text("4. Coding CLIs").dsFont(.meta, weight: .semibold).foregroundStyle(Theme.textDim)
                ForEach(RexCLIProvider.allCases) { cli in
                    let path = r.cliPaths[cli] ?? nil
                    HStack(spacing: 6) {
                        Image(systemName: path != nil ? "checkmark.circle.fill" : "minus.circle")
                            .dsFont(.meta)
                            .foregroundStyle(path != nil ? Theme.green : Theme.textFaint)
                        Text(cli.displayName).dsFont(.body).foregroundStyle(Theme.text)
                        Spacer()
                        Text(path.map(abbreviate) ?? "Not found")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textDim)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityLabel("\(cli.displayName) CLI")
                    .accessibilityValue(path != nil ? "Installed" : "Not found")
                }
                switch r.codexTrust {
                case .trusted:
                    Label("Codex hooks trusted", systemImage: "checkmark.circle.fill")
                        .dsFont(.meta).foregroundStyle(Theme.green)
                case .untrusted(let hint):
                    Label(hint, systemImage: "exclamationmark.triangle.fill")
                        .dsFont(.meta).foregroundStyle(Theme.amberText)
                        .accessibilityLabel("Codex hook trust warning")
                        .accessibilityValue(hint)
                case .notInstalled:
                    EmptyView()
                }
            }

            VStack(alignment: .leading, spacing: 6) {
                Text("5. Signed Lifecycle Hooks").dsFont(.meta, weight: .semibold).foregroundStyle(Theme.textDim)
                ForEach(RexCLIProvider.allCases) { cli in
                    let installed = r.hooksInstalled[cli] == true
                    HStack {
                        Image(systemName: installed ? "checkmark.circle.fill" : "circle")
                            .dsFont(.meta)
                            .foregroundStyle(installed ? Theme.green : Theme.textFaint)
                        Text(cli.displayName).dsFont(.body).foregroundStyle(Theme.text)
                        Spacer()
                        if hookBusy == cli { Spinner(color: Theme.textDim, size: 11) }
                        if installed {
                            Button("Uninstall") { toggleHook(cli: cli, install: false) }
                                .buttonStyle(ActionButtonStyle(tier: .secondary))
                                .disabled(hookBusy != nil)
                                .accessibilityLabel("Uninstall \(cli.displayName) hooks")
                        } else {
                            Button("Install") { toggleHook(cli: cli, install: true) }
                                .buttonStyle(ActionButtonStyle(tier: .secondary))
                                .disabled(hookBusy != nil)
                                .accessibilityLabel("Install \(cli.displayName) hooks")
                        }
                    }
                }
                if let hookError {
                    Text(hookError).dsFont(.meta).foregroundStyle(Theme.redText)
                }
                Text("Installs signed clawban-rex-hook entries for waiting/completion telemetry. Preserves existing hooks and writes a .clawban.bak backup.")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            }
        } else if probing {
            Text("Checking Rex CLI, server, Clove, CLIs, and hooks…")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
        }
    }

    private func readinessRow(_ title: String, state: RexReadinessSnapshot.ItemState) -> some View {
        let icon: String
        let color: Color
        let detail: String
        switch state {
        case .ok(let text): icon = "checkmark.circle.fill"; color = Theme.green; detail = text
        case .warning(let text): icon = "exclamationmark.triangle.fill"; color = Theme.amberText; detail = text
        case .error(let text): icon = "xmark.octagon.fill"; color = Theme.redText; detail = text
        case .optional(let text): icon = "info.circle"; color = Theme.textDim; detail = text
        }
        return SettingsLabeledRow(label: title) {
            Label(detail, systemImage: icon)
                .dsFont(.meta)
                .foregroundStyle(color)
                .multilineTextAlignment(.trailing)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(title)
        .accessibilityValue(detail)
    }

    // MARK: - Registered Local Repositories

    @ViewBuilder
    private var localReposSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text("Local Repositories").dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
                Spacer()
                if refreshingClove { Spinner(color: Theme.textDim, size: 11) }
                Button("Refresh Clove") { Task { await refreshCloveRepos() } }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .disabled(refreshingClove)
                    .accessibilityLabel("Refresh Clove repositories")
                Button("Add Repository…", action: addLocalRepo)
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .accessibilityLabel("Add local git repository")
            }
            if localRepos.isEmpty {
                Text("No local repositories registered yet. Add a git repo here or directly in Board Settings.")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            } else {
                ForEach(localRepos) { repo in
                    HStack(spacing: 8) {
                        VStack(alignment: .leading, spacing: 2) {
                            HStack(spacing: 6) {
                                Text(repo.title).dsFont(.body, weight: .medium).foregroundStyle(Theme.text)
                                if repo.isCloveInitialized {
                                    MonoBadge(text: "clove", tint: Theme.accent)
                                }
                                MonoBadge(text: repo.defaultBranch)
                            }
                            Text(abbreviate(repo.repoPath))
                                .dsFont(.mono)
                                .foregroundStyle(Theme.textDim)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                        Spacer()
                        Button {
                            LocalRepoDefaults.remove(repoPath: repo.repoPath)
                            localRepos = LocalRepoDefaults.load()
                        } label: {
                            Image(systemName: "trash")
                        }
                        .buttonStyle(ActionButtonStyle(tier: .icon, tint: Theme.redText))
                        .accessibilityLabel("Remove repository \(repo.title)")
                    }
                }
            }
            if let repoError {
                Text(repoError).dsFont(.meta).foregroundStyle(Theme.redText)
            }
            Text("Inspect and manually sweep clean git/Clove worktrees per board in Board Settings → Worktrees (protected by the 7-rule safety guard).")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
        }
    }

    // MARK: - Global 3-Role Rex CLI Defaults

    @ViewBuilder
    private var globalRoleDefaultsSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Default Rex CLIs (all Rex boards)").dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
            cliPicker(title: "Card", selection: $cardCLI)
            cliPicker(title: "Captain", selection: $mateCLI)
            cliPicker(title: "Minion", selection: $minionCLI)
            Text("Used when a Rex board leaves a role on Use Settings. Individual boards can override each role in Board Settings.")
                .dsFont(.meta).foregroundStyle(Theme.textDim)
        }
    }

    private func cliPicker(title: String, selection: Binding<String>) -> some View {
        let current = RexCLIProvider(rawValue: selection.wrappedValue) ?? .claude
        return SettingsLabeledRow(label: title) {
            Picker(title, selection: selection) {
                ForEach(RexCLIProvider.allCases) { cli in
                    Text(cli.displayName).tag(cli.rawValue)
                }
            }
            .labelsHidden()
            .frame(width: 180)
            .accessibilityLabel("Default Rex CLI for \(title)")
            .accessibilityValue(current.displayName)
        }
    }

    // MARK: - Structured [String] Custom CLI Args Editor

    private var customArgsSection: some View {
        DisclosureGroup(isExpanded: $showCustomArgs) {
            VStack(alignment: .leading, spacing: 8) {
                SettingsLabeledRow(label: "CLI") {
                    Picker("CLI", selection: $customArgsCLI) {
                        ForEach(RexCLIProvider.allCases) { cli in
                            Text(cli.displayName).tag(cli)
                        }
                    }
                    .labelsHidden()
                    .frame(width: 180)
                    .onChange(of: customArgsCLI) { _, cli in
                        customArgs = CLIModelCatalog.customArgs(for: cli)
                        newArgDraft = ""
                        newArgWarning = nil
                    }
                    .accessibilityLabel("CLI for custom arguments")
                }

                if customArgs.isEmpty {
                    Text("No custom arguments set for \(customArgsCLI.displayName).")
                        .dsFont(.meta).foregroundStyle(Theme.textDim)
                } else {
                    ForEach(Array(customArgs.enumerated()), id: \.offset) { idx, token in
                        HStack {
                            MonoBadge(text: token)
                            Spacer()
                            Button {
                                guard customArgs.indices.contains(idx) else { return }
                                customArgs.remove(at: idx)
                                CLIModelCatalog.setCustomArgs(customArgs, for: customArgsCLI)
                                newArgWarning = Self.blockedPairWarning(in: customArgs, for: customArgsCLI)
                            } label: {
                                Image(systemName: "minus.circle")
                            }
                            .buttonStyle(ActionButtonStyle(tier: .icon))
                            .accessibilityLabel("Remove argument \(token)")
                        }
                    }
                }

                HStack(spacing: 8) {
                    TextField("Single argv token (e.g. --verbose)", text: $newArgDraft)
                        .dsFont(.mono)
                        .panelField()
                        .onSubmit(appendCustomArg)
                        .accessibilityLabel("New custom argument token")
                    Button("Add", action: appendCustomArg)
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .disabled(newArgDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }

                if let newArgWarning {
                    Text(newArgWarning).dsFont(.meta).foregroundStyle(Theme.amberText)
                }
                Text("Stored as individual argv tokens (never passed through a shell). Dangerous permission-bypass flags are automatically stripped at launch.")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            }
            .padding(.top, 6)
        } label: {
            Text("Custom CLI Arguments (Advanced)")
                .dsFont(.body, weight: .medium)
                .foregroundStyle(Theme.text)
        }
    }

    // MARK: - Actions

    private func runProbes() async {
        probeGeneration += 1
        let gen = probeGeneration
        probing = true
        let enabled = rexEnabled
        let snapshot = await Task.detached {
            await RexReadinessSnapshot.probeIfEnabled(rexEnabled: enabled)
        }.value
        guard !Task.isCancelled, rexEnabled, probeGeneration == gen else {
            if probeGeneration == gen { probing = false }
            return
        }
        readiness = snapshot
        probing = false
    }

    private func toggleHook(cli: RexCLIProvider, install: Bool) {
        hookBusy = cli
        hookError = nil
        Task {
            let err: String? = await Task.detached {
                do {
                    if install {
                        try RexHookInstaller.install(for: cli)
                    } else {
                        try RexHookInstaller.uninstall(for: cli)
                    }
                    return nil
                } catch {
                    return error.localizedDescription
                }
            }.value
            hookError = err
            hookBusy = nil
            await runProbes()
        }
    }

    private func addLocalRepo() {
        repoError = nil
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "Add Repository"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let path = url.path
        Task {
            let cloveRepos = await LocalRepoDefaults.cloveInitializedRepos()
            let result: Result<LocalRepo, Error> = await Task.detached {
                Result { try LocalRepoDefaults.register(folderPath: path, cloveRepos: cloveRepos) }
            }.value
            switch result {
            case .success:
                localRepos = LocalRepoDefaults.load()
            case .failure(let err):
                repoError = err.localizedDescription
            }
        }
    }

    private func refreshCloveRepos() async {
        refreshingClove = true
        repoError = nil
        defer { refreshingClove = false }
        let cloveRepos = await LocalRepoDefaults.cloveInitializedRepos()
        let updated = await Task.detached {
            LocalRepoDefaults.refreshCloveDiscovery(cloveRepos: cloveRepos)
        }.value
        localRepos = updated
    }

    private func appendCustomArg() {
        newArgWarning = nil
        let token = newArgDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !token.isEmpty else { return }
        if token.contains(where: { $0.isWhitespace }) {
            newArgWarning = "Enter one argument token at a time (without spaces)."
            return
        }
        guard token != "--", !token.utf8.contains(where: { $0 == 0 || $0 == 0x0A || $0 == 0x0D }) else {
            newArgWarning = "Control characters and bare `--` separators are not allowed."
            return
        }
        let check = CLIModelCatalog.isBlockedFlag(token, next: nil, for: customArgsCLI)
        if check.blocked {
            newArgWarning = "\"\(token)\" is on Clawban's blocked permission-bypass list and will be stripped at launch."
            return
        }
        if let prev = customArgs.last, CLIModelCatalog.isBlockedFlag(prev, next: token, for: customArgsCLI).blocked {
            newArgWarning = "\"\(prev) \(token)\" is on Clawban's blocked permission-bypass list and will be stripped at launch."
            return
        }
        customArgs.append(token)
        CLIModelCatalog.setCustomArgs(customArgs, for: customArgsCLI)
        newArgDraft = ""
    }

    private static func blockedPairWarning(in args: [String], for cli: RexCLIProvider) -> String? {
        for i in args.indices {
            let next = (i + 1 < args.count) ? args[i + 1] : nil
            let check = CLIModelCatalog.isBlockedFlag(args[i], next: next, for: cli)
            if check.blocked {
                let pair = check.consumesNext && next != nil ? "\(args[i]) \(next!)" : args[i]
                return "\"\(pair)\" is on Clawban's blocked permission-bypass list and will be stripped at launch."
            }
        }
        return nil
    }

    private func abbreviate(_ path: String) -> String {
        path.replacingOccurrences(of: FileManager.default.homeDirectoryForCurrentUser.path, with: "~")
    }
}
