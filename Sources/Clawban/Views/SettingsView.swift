import SwiftUI

struct SettingsView: View {
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(LocalAPIServer.self) private var api
    @Environment(DueTodayAutomation.self) private var dueToday
    @Environment(ThemeStore.self) private var themes
    @AppStorage(DueTodaySettings.autoKey) private var dueAuto = false
    @AppStorage(DueTodaySettings.overdueKey) private var dueOverdue = false
    @AppStorage(DueTodaySettings.mateKey) private var dueMate = true
    @AppStorage(DueTodaySettings.instructionsKey) private var dueInstructions = ""
    @State private var keyDraft = ""
    @State private var checking = false
    @State private var checkResult: String?
    @State private var checkOK = false
    @State private var signingIn = false
    @State private var signInTask: Task<Void, Never>?
    @State private var showKey = false
    @State private var t3ProjectCount = 0
    @AppStorage(LinearOpener.targetKey) private var linearTarget = LinearOpener.defaultTarget().rawValue
    @AppStorage(PROpener.targetKey) private var prTarget = PROpener.defaultTarget().rawValue
    @AppStorage(PROpener.templateKey) private var prTemplate = ""
    @AppStorage(SessionLinkTarget.key) private var sessionLinkTarget = SessionLinkTarget.clawban.rawValue
    @AppStorage(MateInstructions.globalKey) private var mateInstructions = ""
    @AppStorage(Missions.maxParallelStagesKey) private var missionParallelStages = Missions.defaultMaxParallelStages
    @State private var registering = false
    @State private var registerSteps: [MCPSetup.Step] = []
    @State private var t3Connecting = false
    @State private var t3ConnectError: String?
    @AppStorage(RuntimeRegistry.rexEnabledKey) private var rexEnabled = false
    @State private var showCollapsedT3 = false
    @State private var registeringRexMCP = false
    @State private var rexMCPSteps: [MCPSetup.Step] = []
    @AppStorage(PerfTimings.enabledKey) private var perfTimings = false
    @State private var selectedCategory: SettingsCategory = .appearance
    @State private var nav = SettingsNav()
    @FocusState private var keyFieldFocused: Bool
    @FocusState private var templateFieldFocused: Bool

    var body: some View {
        UIZoomContainer {
            SettingsShell(
                selectedCategory: $selectedCategory,
                nav: nav,
                jump: { section, proxy in jump(to: section, proxy: proxy) },
                onAppearTarget: { proxy in scrollToTarget(proxy) },
                detailContent: { category in detailPane(for: category) }
            )
            .environment(nav)
            .onAppear {
                keyDraft = linear.apiKey ?? ""
                showKey = linear.apiKey != nil
            }
            .task { t3ProjectCount = await Task.detached { T3Client.isInstalled ? T3Client.projects().count : 0 }.value }
            .task {
                if T3Client.isInstalled || !rexEnabled {
                    await agents.refreshT3Control()
                }
            }
        }
        .frame(minWidth: 680, idealWidth: 760, minHeight: 520, idealHeight: 620)
        .background(Theme.canvas)
    }

    /// Opened for one integration (from the sidebar or Getting Started): switch category, scroll & flash.
    private func scrollToTarget(_ proxy: ScrollViewProxy) {
        guard let kind = SettingsTarget.shared.section else { return }
        SettingsTarget.shared.section = nil
        let target = SettingsSection(kind)
        selectedCategory = SettingsCategory.category(for: target)
        Task {
            try? await Task.sleep(for: .milliseconds(80))
            jump(to: target, proxy: proxy)
        }
    }

    private func jump(to section: SettingsSection, proxy: ScrollViewProxy) {
        let targetCategory = SettingsCategory.category(for: section)
        let switched = selectedCategory != targetCategory
        if switched {
            selectedCategory = targetCategory
        }
        if switched {
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(50))
                withAnimation(.easeInOut(duration: 0.25)) { proxy.scrollTo(section, anchor: .top) }
                nav.flash(section)
            }
        } else {
            withAnimation(.easeInOut(duration: 0.25)) { proxy.scrollTo(section, anchor: .top) }
            nav.flash(section)
        }
    }

    @ViewBuilder
    private func detailPane(for category: SettingsCategory) -> some View {
        switch category {
        case .appearance:
            AppearanceSettingsSection()

        case .integrations:
            linearSection
            GrafanaSettingsSection()

        case .links:
            linksSection

        case .captain:
            mateInstructionsSection
            missionsSection
            dueTodaySection

        case .t3:
            t3Section
            if !RexSettingsSection.shouldCollapseT3Section(t3Installed: T3Client.isInstalled, rexEnabled: rexEnabled) {
                ModelSettingsSection()
            }

        case .rex:
            RexSettingsSection()

        case .mcp:
            mcpSection

        case .notifications:
            NotificationSettingsSection()

        case .system:
            UpdatesSettingsSection()
            GettingStartedSettingsSection()
            diagnosticsSection
        }
    }

    // MARK: - Linear

    private var linearSection: some View {
        SettingsCard(
            section: .linear,
            footer: "Signs in through Linear's MCP server (mcp.linear.app) in your browser: no API key to create. "
                + "Linear's MCP server can't archive, so deleting a card cancels its issue; an API key archives it. "
                + "The sign-in is used over an API key when both are set. Both are saved on this Mac in a file only you can read, so updates keep them."
        ) {
            HStack(spacing: 8) {
                if linear.isSignedIn {
                    Label("Signed in with Linear", systemImage: "checkmark.circle.fill")
                        .dsFont(.body, weight: .medium)
                        .foregroundStyle(Theme.green)
                    Spacer()
                    Button("Sign Out") {
                        signInTask?.cancel()
                        linear.signOut()
                        checkResult = nil
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary, tint: Theme.redText))
                } else {
                    Button(signingIn ? "Waiting for Linear in your browser…" : "Sign in with Linear") {
                        signInTask = Task { await signIn() }
                    }
                    .buttonStyle(ActionButtonStyle(tier: .primary))
                    .disabled(signingIn)
                    if signingIn {
                        Button("Cancel") { signInTask?.cancel() }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                    }
                    Spacer()
                }
                if checking || signingIn { Spinner(color: Theme.textDim, size: 11) }
            }

            SettingsCardDivider()

            DisclosureGroup(isExpanded: $showKey) {
                VStack(alignment: .leading, spacing: 8) {
                    SecureField("lin_api_…", text: $keyDraft)
                        .dsFont(.mono)
                        .focused($keyFieldFocused)
                        .panelField(focused: keyFieldFocused)
                    HStack(spacing: 8) {
                        Button("Save & Test") { Task { await saveAndTest() } }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                            .disabled(keyDraft.trimmingCharacters(in: .whitespaces).isEmpty || checking)
                        if linear.apiKey != nil {
                            Button("Remove Key") {
                                linear.removeKey()
                                keyDraft = ""
                                checkResult = nil
                            }
                            .buttonStyle(ActionButtonStyle(tier: .secondary, tint: Theme.redText))
                        }
                        Spacer()
                        Button("Open Linear API settings") {
                            LinearOpener.open(url: "https://linear.app/settings/account/security")
                        }
                        .buttonStyle(.link)
                        .dsFont(.meta)
                    }
                }
                .padding(.top, 6)
            } label: {
                Text("Use a personal API key instead")
                    .dsFont(.body)
                    .foregroundStyle(Theme.text)
            }

            if let checkResult {
                Label(checkResult, systemImage: checkOK ? "checkmark.circle.fill" : "xmark.octagon.fill")
                    .dsFont(.meta)
                    .foregroundStyle(checkOK ? Theme.green : Theme.redText)
            }
        }
    }

    // MARK: - Links

    private var linksSection: some View {
        SettingsCard(
            section: .links,
            footer: [
                "⌘V or ⌘N with a GitHub PR link a session already has opens that session: its chat in Clawban, "
                    + "or its thread in T3 Code (Rex for Rex agents). Any other PR link goes to ⌘K.",
                prTarget == PROpener.Target.custom.rawValue
                    ? "Placeholders: {owner} {repo} {number} {url} (URL-encoded). Falls back to GitHub if nothing handles the link."
                    : "Review and Open use the pull request app above. Right-click a PR for \"Open on GitHub\".",
                linearTarget == LinearOpener.Target.donzo.rawValue
                    ? "Tickets Donzo tracks open as that task; anything else opens in the Linear app if installed, otherwise the browser."
                    : "Linear tickets, projects and PR reviews open in the Linear desktop app when installed, falling back to the browser.",
            ].joined(separator: "\n")
        ) {
            SettingsLabeledRow(label: "Pasted PR links open") {
                Picker("Pasted PR links open", selection: $sessionLinkTarget) {
                    Text("In Clawban").tag(SessionLinkTarget.clawban.rawValue)
                    Text("In T3 Code / Rex").tag(SessionLinkTarget.agentApp.rawValue)
                }
                .labelsHidden()
                .frame(width: 210)
            }

            SettingsLabeledRow(label: "Pull requests (Review, Open)") {
                Picker("Pull requests (Review, Open)", selection: $prTarget) {
                    Text(LinearOpener.linearAppInstalled ? "Linear app" : "Linear app (not installed)")
                        .tag(PROpener.Target.linearApp.rawValue)
                    Text("Browser").tag(PROpener.Target.browser.rawValue)
                    Text(PROpener.donzoInstalled ? "Donzo Code" : "Donzo Code (not installed)")
                        .tag(PROpener.Target.donzoCode.rawValue)
                    Text("Custom…").tag(PROpener.Target.custom.rawValue)
                }
                .labelsHidden()
                .frame(width: 210)
            }

            if prTarget == PROpener.Target.custom.rawValue {
                VStack(alignment: .leading, spacing: 4) {
                    Text("URL template").dsFont(.meta).foregroundStyle(Theme.textDim)
                    TextField("myapp://pr/{owner}/{repo}/{number}", text: $prTemplate)
                        .dsFont(.mono)
                        .focused($templateFieldFocused)
                        .panelField(focused: templateFieldFocused)
                }
            }

            SettingsLabeledRow(label: "Linear links") {
                Picker("Linear links", selection: $linearTarget) {
                    Text(LinearOpener.linearAppInstalled ? "Linear app" : "Linear app (not installed)")
                        .tag(LinearOpener.Target.linearApp.rawValue)
                    Text(LinearOpener.donzoInstalled ? "Donzo" : "Donzo (not installed)")
                        .tag(LinearOpener.Target.donzo.rawValue)
                    Text("Browser").tag(LinearOpener.Target.browser.rawValue)
                }
                .labelsHidden()
                .frame(width: 210)
            }
        }
    }

    // MARK: - Captain & Daily

    private var mateInstructionsSection: some View {
        SettingsCard(
            section: .mateInstructions,
            title: "Captain instructions (all boards)",
            footer: "Standing instructions every board's captain follows, e.g. \"Once an agent is done and has a PR, make sure it is "
                + "green, my PR bot has commented and no comments are left open.\" Each board can add its own in Board Settings. "
                + "The captain re-reads them with every status check."
        ) {
            TextEditor(text: $mateInstructions)
                .dsFont(.body)
                .frame(minHeight: 96)
                .scrollContentBackground(.hidden)
                .padding(6)
                .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
        }
    }

    private var missionsSection: some View {
        SettingsCard(
            section: .missions,
            footer: "How many of a mission's stages can build at the same time, each in its own worktree. Stages only run "
                + "together when the plan says they write different files. Applies to the next stage that starts."
        ) {
            SettingsLabeledRow(label: "Stages in parallel") {
                Stepper(value: $missionParallelStages, in: 1...Missions.maxStages) {
                    Text("\(missionParallelStages)")
                        .dsFont(.body)
                        .monospacedDigit()
                }
                .fixedSize()
            }
        }
    }

    private var dueTodaySection: some View {
        SettingsCard(
            section: .dueToday,
            footer: rexEnabled
                ? "A board of the open Linear tickets assigned to you that are due today, made new each day and topped up as "
                  + "tickets come due. The instructions tell its captain how to triage and run the day. It inherits the agent workspace "
                  + "of your last Due Today board (or your Misc board) so the captain can start."
                : "A board of the open Linear tickets assigned to you that are due today, made new each day and topped up as "
                  + "tickets come due. The instructions tell its captain how to triage and run the day. It takes the T3 project "
                  + "of your last Due Today board (or your Misc board) so the captain can start."
        ) {
            Toggle("Build it automatically each day", isOn: $dueAuto).dsFont(.body)
            Toggle("Include overdue tickets", isOn: $dueOverdue).dsFont(.body)
            Toggle("Start a captain on it (when instructions are set)", isOn: $dueMate).dsFont(.body)
            TextEditor(text: $dueInstructions)
                .dsFont(.body)
                .frame(minHeight: 84)
                .scrollContentBackground(.hidden)
                .padding(6)
                .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
            HStack(spacing: 8) {
                Button(dueToday.isRunning ? "Building…" : "Build Today's Board Now") {
                    Task { _ = try? await dueToday.run(overdue: dueOverdue) }
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .disabled(dueToday.isRunning)
                if let text = dueToday.lastError ?? dueToday.lastOutcome {
                    Text(text)
                        .dsFont(.meta)
                        .foregroundStyle(dueToday.lastError == nil ? Theme.textDim : Theme.redText)
                }
            }
        }
    }

    // MARK: - T3 Code

    @ViewBuilder
    private var t3Section: some View {
        if RexSettingsSection.shouldCollapseT3Section(t3Installed: T3Client.isInstalled, rexEnabled: rexEnabled) {
            SettingsCard(section: .t3) {
                DisclosureGroup("T3 Code (not installed)", isExpanded: $showCollapsedT3) {
                    VStack(alignment: .leading, spacing: 10) {
                        t3SectionContent
                    }
                    .padding(.top, 6)
                }
                .dsFont(.body)
            }
        } else {
            SettingsCard(section: .t3) {
                t3SectionContent
            }
        }
    }

    @ViewBuilder
    private var t3SectionContent: some View {
        SettingsLabeledRow(label: "CLI") {
            MonoBadge(text: T3Client.isInstalled ? "~/.t3/bin/t3" : "Not found")
        }
        SettingsLabeledRow(label: "Projects") {
            MonoBadge(text: "\(t3ProjectCount)")
        }
        SettingsLabeledRow(label: "Status") {
            Text(!T3Client.isInstalled ? "Not installed"
                 : agents.t3Reachable == false ? "Not reachable — is T3 Code running?" : "OK")
                .dsFont(.meta, weight: .medium)
                .foregroundStyle(!T3Client.isInstalled || agents.t3Reachable == false ? Theme.amberText : Theme.green)
        }
        SettingsCardDivider()
        SettingsLabeledRow(label: "Thread control") {
            HStack(spacing: 8) {
                if t3Connecting { Spinner(color: Theme.textDim, size: 11) }
                Text(!T3Client.isInstalled ? "Unavailable" : (agents.t3Control?.label ?? "Checking…"))
                    .dsFont(.meta, weight: .medium)
                    .foregroundStyle(T3Client.isInstalled && agents.t3Control == .connected ? Theme.green : Theme.textDim)
                if case .rejected? = agents.t3Control {
                    Button("Reconnect") { Task { await connectT3() } }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .disabled(t3Connecting)
                }
                if T3Server.hasToken {
                    Button("Disconnect") {
                        T3Server.disconnect()
                        Task { await agents.refreshT3Control() }
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary, tint: Theme.redText))
                } else {
                    Button("Connect") { Task { await connectT3() } }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .disabled(t3Connecting || !T3Client.isInstalled)
                }
            }
        }
        if let t3ConnectError {
            Text(t3ConnectError).dsFont(.meta).foregroundStyle(Theme.redText)
        }
        Text("Thread control lets Clawban settle T3 threads. It uses a T3 session limited to reading and "
             + "operating threads. Disconnect forgets it here; revoke it in T3 or with `t3 auth session revoke`.")
            .dsFont(.meta)
            .foregroundStyle(Theme.textDim)
    }

    private func connectT3() async {
        t3Connecting = true
        t3ConnectError = await agents.connectT3()
        t3Connecting = false
    }

    // MARK: - MCP

    private var bridge: String { LocalAPIServer.bridgePath }

    private var mcpSection: some View {
        SettingsCard(section: .mcp, footer: mcpFooter) {
            SettingsLabeledRow(label: "Bridge") {
                Text(bridge)
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textDim)
                    .textSelection(.enabled)
                    .lineLimit(2)
                    .truncationMode(.middle)
            }
            SettingsLabeledRow(label: "Local server") {
                if api.isRunning, let port = api.port {
                    HStack(spacing: 6) {
                        StatusDot(color: Theme.green, size: 7)
                        Text("127.0.0.1:\(String(port)) · \(api.callCount) call(s)")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.green)
                    }
                } else {
                    HStack(spacing: 6) {
                        StatusDot(color: Theme.textFaint, size: 7)
                        Text(api.lastError ?? "Not running")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                    }
                }
            }
            SettingsCardDivider()
            HStack(spacing: 8) {
                Button("Add to T3 Code / Claude Code") { register() }
                    .buttonStyle(ActionButtonStyle(tier: .primary))
                    .disabled(registering || MCPSetup.claudePath() == nil)
                Spacer()
                if registering { Spinner(color: Theme.textDim, size: 11) }
            }
            if rexEnabled {
                HStack(spacing: 8) {
                    Button("Add to Codex") { registerCodexMCP() }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .disabled(registeringRexMCP)
                        .accessibilityLabel("Add Clawban MCP server to Codex config")
                    Button("Add to Antigravity (agy)") { registerAntigravityMCP() }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .disabled(registeringRexMCP)
                        .accessibilityLabel("Add Clawban MCP server to Antigravity config")
                    Spacer()
                    if registeringRexMCP { Spinner(color: Theme.textDim, size: 11) }
                }
                ForEach(Array(rexMCPSteps.enumerated()), id: \.offset) { _, step in
                    VStack(alignment: .leading, spacing: 2) {
                        Label(step.label, systemImage: step.ok ? "checkmark.circle.fill" : "xmark.octagon.fill")
                            .dsFont(.meta)
                            .foregroundStyle(step.ok ? Theme.green : Theme.redText)
                        if !step.output.isEmpty {
                            Text(step.output).dsFont(.mono).foregroundStyle(Theme.textDim).textSelection(.enabled)
                        }
                    }
                }
            }
            ForEach(Array(registerSteps.enumerated()), id: \.offset) { _, step in
                VStack(alignment: .leading, spacing: 2) {
                    Label(step.label, systemImage: step.ok ? "checkmark.circle.fill" : "xmark.octagon.fill")
                        .dsFont(.meta)
                        .foregroundStyle(step.ok ? Theme.green : Theme.redText)
                    if !step.output.isEmpty {
                        Text(step.output).dsFont(.mono).foregroundStyle(Theme.textDim).textSelection(.enabled)
                    }
                }
            }
            SettingsCardDivider()
            snippet("Codex (~/.codex/config.toml)", MCPSetup.codexSnippet(bridge: bridge))
            snippet("Other MCP clients (JSON)", MCPSetup.jsonSnippet(bridge: bridge))
        }
    }

    // MARK: - Diagnostics

    private var diagnosticsSection: some View {
        SettingsCard(
            section: .diagnostics,
            footer: "Times board switches and the captain panel. Written to ~/Library/Logs/Clawban/perf.log: timings and card "
                + "counts only, no card text."
        ) {
            Toggle("Log performance timings", isOn: $perfTimings)
                .dsFont(.body)
                .onChange(of: perfTimings) { _, on in PerfTimings.configure(enabled: on) }
        }
    }

    /// Built in steps: one long concatenation is too slow for the type checker.
    private var mcpFooter: String {
        let t3Dir: String = MCPSetup.t3ClaudeConfigDir().map { " (" + $0.replacingOccurrences(of: MCPSetup.home, with: "~") + ")" } ?? ""
        let cli: String = MCPSetup.claudePath() == nil ? ". Claude Code's CLI wasn't found." : "."
        return "Lets agents in T3 Code, Claude Code or Codex create boards, add cards, start agents and report progress. "
            + "The button registers the bridge with Claude Code for T3 Code's Claude config" + t3Dir
            + " and for your default Claude config" + cli
    }

    private func snippet(_ title: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack {
                Text(title).dsFont(.meta, weight: .semibold).foregroundStyle(Theme.textDim)
                Spacer()
                Button("Copy") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(text, forType: .string)
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
            }
            Text(text)
                .dsFont(.mono)
                .foregroundStyle(Theme.codeForeground)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(8)
                .background(Theme.codeBackground, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
        }
    }

    private func register() {
        registering = true
        registerSteps = []
        let bridge = bridge
        Task {
            let steps = await Task.detached { MCPSetup.register(bridge: bridge) }.value
            registerSteps = steps
            registering = false
        }
    }

    private func registerCodexMCP() {
        registeringRexMCP = true
        let bridge = bridge
        Task {
            let step = await Task.detached { MCPSetup.registerCodex(bridge: bridge) }.value
            rexMCPSteps = [step]
            registeringRexMCP = false
        }
    }

    private func registerAntigravityMCP() {
        registeringRexMCP = true
        let bridge = bridge
        Task {
            let step = await Task.detached { MCPSetup.registerAntigravity(bridge: bridge) }.value
            rexMCPSteps = [step]
            registeringRexMCP = false
        }
    }

    private func signIn() async {
        signingIn = true
        defer { signingIn = false; signInTask = nil }
        do {
            let name = try await linear.signIn()
            checkOK = true
            checkResult = "Connected as \(name)"
            await linear.syncAll()
        } catch is CancellationError {
            checkResult = nil
        } catch {
            checkOK = false
            checkResult = error.localizedDescription
        }
    }

    private func saveAndTest() async {
        checking = true
        defer { checking = false }
        let key = keyDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            let name = try await LinearClient(apiKey: key).viewerName()
            linear.saveKey(key)
            checkOK = true
            checkResult = "Connected as \(name)"
            await linear.syncAll()
        } catch {
            checkOK = false
            checkResult = error.localizedDescription
        }
    }
}

/// Linear-style 2-pane Settings shell: left category rail (~190pt scaled) + right detail pane with 36pt header.
private struct SettingsShell<Detail: View>: View {
    @Environment(\.uiTextScale) private var textScale
    @Binding var selectedCategory: SettingsCategory
    var nav: SettingsNav
    var jump: (SettingsSection, ScrollViewProxy) -> Void
    var onAppearTarget: (ScrollViewProxy) -> Void
    @ViewBuilder var detailContent: (SettingsCategory) -> Detail

    var body: some View {
        ScrollViewReader { proxy in
            HStack(spacing: 0) {
                leftRail(proxy)
                Rectangle()
                    .fill(Theme.hairline)
                    .frame(width: 1)
                rightPane
            }
            .onAppear { onAppearTarget(proxy) }
            .onChange(of: SettingsTarget.shared.section) { onAppearTarget(proxy) }
        }
    }

    private func leftRail(_ proxy: ScrollViewProxy) -> some View {
        let railWidth = UIZoom.scaled(198, by: textScale)
        return VStack(alignment: .leading, spacing: 0) {
            SettingsFinder { section in
                jump(section, proxy)
            }
            .padding(.horizontal, 10)
            .padding(.top, 12)
            .padding(.bottom, 10)

            Rectangle()
                .fill(Theme.hairline)
                .frame(height: 1)

            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    Text("SETTINGS")
                        .tracking(0.6)
                        .dsFont(.micro)
                        .foregroundStyle(Theme.sidebarMuted)
                        .padding(.horizontal, 8)
                        .padding(.top, 8)
                        .padding(.bottom, 4)

                    ForEach(SettingsCategory.allCases) { category in
                        SettingsRailRow(
                            category: category,
                            selected: selectedCategory == category,
                            flashing: nav.flash.map { SettingsCategory.category(for: $0) == category } ?? false
                        ) {
                            selectedCategory = category
                        }
                    }
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 12)
            }
        }
        .frame(width: railWidth)
        .frame(maxHeight: .infinity, alignment: .topLeading)
        .background(Theme.sidebar)
    }

    private var rightPane: some View {
        VStack(spacing: 0) {
            WorkspaceHeader {
                HStack(spacing: 8) {
                    Image(systemName: selectedCategory.symbol)
                        .dsFont(.body, weight: .semibold)
                        .foregroundStyle(Theme.textDim)
                    Text(selectedCategory.title)
                        .dsFont(.title)
                        .foregroundStyle(Theme.text)
                }
            } trailing: {
                Text(selectedCategory.subtitle)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }

            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    detailContent(selectedCategory)
                }
                .padding(18)
                .frame(maxWidth: .infinity, alignment: .topLeading)
            }
            .background(Theme.canvas)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

private struct SettingsRailRow: View {
    var category: SettingsCategory
    var selected: Bool
    var flashing: Bool
    var action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: category.symbol)
                    .dsFont(.meta, weight: selected ? .semibold : .regular)
                    .foregroundStyle(selected ? Theme.sidebarText : Theme.sidebarMuted)
                    .frame(width: 16)
                Text(category.title)
                    .dsFont(.body, weight: selected ? .semibold : .regular)
                    .foregroundStyle(selected ? Theme.sidebarText : Theme.sidebarMuted)
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .background(
                selected ? Theme.selectionFill : (hovering ? Theme.sidebarRowHover : .clear),
                in: RoundedRectangle(cornerRadius: DS.Radius.md)
            )
            .overlay(
                RoundedRectangle(cornerRadius: DS.Radius.md)
                    .strokeBorder(flashing ? Theme.focusRing : (selected ? Theme.selectionBorder : .clear), lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

struct MenuBarView: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.openWindow) private var openWindow
    @AppStorage("quickAddBoard") private var quickAddBoard: String = ""
    @State private var title = ""
    @State private var added: String?

    /// Menus can't host the animated icon view: emoji go in the title, images as a static thumbnail.
    @ViewBuilder
    private func quickAddLabel(_ b: Board) -> some View {
        switch b.icon {
        case .emoji(let e)?:
            Text("\(e) \(b.name)")
        case .image(let name)?:
            if let thumb = BoardIconCache.shared.thumbnail(name, in: store.iconsDirectory, size: 16) {
                Label { Text(b.name) } icon: { Image(nsImage: thumb) }
            } else {
                Label(b.name, systemImage: b.symbol)
            }
        case nil:
            Label(b.name, systemImage: b.symbol)
        }
    }

    private var targetBoard: Board? {
        store.board(UUID(uuidString: quickAddBoard)) ?? store.boards.first { !$0.isLinear } ?? store.boards.first
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Quick add").dsFont(.title)
            HStack {
                TextField("New card…", text: $title)
                    .dsFont(.body)
                    .panelField()
                    .onSubmit(add)
                Picker("", selection: Binding(get: { targetBoard?.id.uuidString ?? "" }, set: { quickAddBoard = $0 })) {
                    ForEach(store.boards) { b in quickAddLabel(b).tag(b.id.uuidString) }
                }
                .labelsHidden()
                .frame(width: 120)
            }
            if let added { Text(added).dsFont(.meta).foregroundStyle(Theme.textDim) }

            let agentCards = store.agentCardsInFlight
                .sorted { (store.needsUser($0) ? 0 : 1) < (store.needsUser($1) ? 0 : 1) }
            if !agentCards.isEmpty {
                SettingsCardDivider()
                Text("Agents").dsFont(.title)
                ForEach(agentCards) { card in
                    Button {
                        Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
                    } label: {
                        HStack {
                            let yourTurn = store.awaitsUser(card)
                            Image(systemName: card.agent?.symbol(awaitingUser: yourTurn) ?? "gearshape")
                                .foregroundStyle(card.agent?.tint(awaitingUser: yourTurn) ?? Theme.textDim)
                            Text(card.title).dsFont(.body).lineLimit(1)
                            Spacer()
                            Text(card.agent?.displayState(awaitingUser: yourTurn) ?? "").dsFont(.meta).foregroundStyle(Theme.textDim)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }

            SettingsCardDivider()
            HStack {
                Button("Open Clawban") {
                    openWindow(id: "main")
                    NSApp.activate()
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                Spacer()
                Button("Quit") { NSApp.terminate(nil) }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
            }
        }
        .padding(14)
        .frame(width: 340)
    }

    private func add() {
        guard let board = targetBoard,
              let column = board.column(for: .todo) ?? board.column(for: .backlog) ?? board.columns.first(where: { !$0.hidden }),
              store.addCard(title: title, boardID: board.id, columnID: column.id) != nil else { return }
        added = "Added to \(board.name) → \(column.name)"
        title = ""
    }
}
