import SwiftUI

/// The bottom of the sidebar: one line for all integrations. A click lists each with its state, a button for what
/// it needs, and a way to its section in Settings.
struct IntegrationsFooter: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.openSettings) private var openSettings
    @Environment(\.uiTextScale) private var textScale
    @AppStorage(RuntimeRegistry.rexEnabledKey) private var rexEnabled = false
    /// Opens the guided "Use Rex Runtime" + session-import sheet from the footer.
    var onOpenRexOnboarding: () -> Void = {}
    @State private var showing = false
    @State private var hovering = false
    @State private var grafana: IntegrationStatus.GrafanaCheck = .off
    @State private var rexInstalled = false

    static let railBaseHeight: CGFloat = 28

    static func railHeight(scale: Double = 1) -> CGFloat {
        UIZoom.scaled(railBaseHeight, by: scale)
    }

    static func railShortName(for kind: IntegrationStatus.Kind) -> String {
        switch kind {
        case .t3: "T3"
        case .linear: "Linear"
        case .rex: "Rex"
        case .grafana: "Grafana"
        }
    }

    /// True ONLY on T3-absent Macs when Rex is installed and not yet enabled (`D1`: false whenever T3 is installed).
    static func showsRexDetectedOffer(t3Installed: Bool, rexEnabled: Bool, rexInstalled: Bool) -> Bool {
        !t3Installed && !rexEnabled && rexInstalled
    }

    static func buildStatuses(
        t3Installed: Bool,
        t3Reachable: Bool?,
        t3Control: T3Server.Connection?,
        rexEnabled: Bool,
        rexInstalled: Bool,
        rexReachable: Bool?,
        linearConfigured: Bool,
        linearNeeded: Bool,
        linearSyncing: Bool,
        linearError: String?,
        linearSyncedAt: Date?,
        grafana: IntegrationStatus.GrafanaCheck
    ) -> [IntegrationStatus] {
        var list: [IntegrationStatus] = []
        if t3Installed || !rexEnabled {
            list.append(.t3(installed: t3Installed, reachable: t3Reachable, control: t3Control))
        }
        if rexEnabled {
            list.append(.rex(installed: rexInstalled, enabled: true, reachable: rexReachable))
        }
        list.append(.linear(configured: linearConfigured, needed: linearNeeded,
                            syncing: linearSyncing, error: linearError, syncedAt: linearSyncedAt))
        list.append(.grafana(grafana))
        return list
    }

    private var showsRexOffer: Bool {
        Self.showsRexDetectedOffer(t3Installed: T3Client.isInstalled, rexEnabled: rexEnabled, rexInstalled: rexInstalled)
    }

    private var statuses: [IntegrationStatus] {
        Self.buildStatuses(
            t3Installed: T3Client.isInstalled,
            t3Reachable: agents.t3Reachable,
            t3Control: agents.t3Control,
            rexEnabled: rexEnabled,
            rexInstalled: rexInstalled,
            rexReachable: agents.rexReachable,
            linearConfigured: linear.isConfigured,
            linearNeeded: store.hasLinearBoards,
            linearSyncing: linear.isSyncing,
            linearError: linear.lastError,
            linearSyncedAt: linear.lastSyncedAt,
            grafana: grafana
        )
    }

    var body: some View {
        let all = statuses
        let railItems = all.filter { $0.kind != .grafana || $0.level != .off }
        let summary = IntegrationStatus.summary(all)
        VStack(spacing: 0) {
            Rectangle().fill(Theme.sidebarBorder).frame(height: 1)
            if showsRexOffer {
                Button(action: onOpenRexOnboarding) {
                    HStack(spacing: 6) {
                        StatusDot(color: Theme.accent, size: 6)
                        Text("Rex detected · Enable…")
                            .dsFont(.meta)
                            .lineLimit(1)
                            .foregroundStyle(Theme.sidebarText)
                        Spacer(minLength: 4)
                        Image(systemName: "chevron.right")
                            .dsFont(.micro, weight: .semibold)
                            .foregroundStyle(Theme.sidebarMuted)
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(Theme.sidebarRowHover.opacity(0.6), in: RoundedRectangle(cornerRadius: DS.Radius.md))
                    .contentShape(RoundedRectangle(cornerRadius: DS.Radius.md))
                }
                .buttonStyle(.plain)
                .help("Rex is installed on this Mac. Click to enable Rex Runtime and import active sessions.")
                .accessibilityLabel("Rex detected. Enable Rex Runtime.")
                .padding(.horizontal, 6)
                .padding(.top, 5)
            }
            HStack(spacing: 4) {
                Button { showing.toggle() } label: {
                    HStack(spacing: 5) {
                        ForEach(Array(railItems.enumerated()), id: \.element.id) { index, item in
                            if index > 0 {
                                Text("·")
                                    .dsFont(.micro)
                                    .foregroundStyle(Theme.sidebarMuted.opacity(0.6))
                            }
                            HStack(spacing: 4) {
                                Text(Self.railShortName(for: item.kind))
                                    .dsFont(.micro, weight: item.level.needsAttention ? .semibold : .medium)
                                    .foregroundStyle(item.level.needsAttention ? Theme.sidebarText : Theme.sidebarMuted)
                                IntegrationDot(level: item.level, size: 6)
                            }
                        }
                        Spacer(minLength: 0)
                    }
                    .lineLimit(1)
                    .padding(.horizontal, 6)
                    .frame(minHeight: UIZoom.scaled(22, by: textScale))
                    .background(hovering || showing ? Theme.sidebarRowHover : .clear,
                                in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                    .contentShape(RoundedRectangle(cornerRadius: DS.Radius.sm))
                }
                .buttonStyle(.plain)
                .onHover { hovering = $0 }
                .help("Integrations · \(summary.text)")
                .accessibilityLabel("Integrations: \(summary.text)")
                .popover(isPresented: $showing, arrowEdge: .top) {
                    IntegrationsPopover(statuses: all, onEnableRex: {
                        showing = false
                        onOpenRexOnboarding()
                    }) { showing = false }
                }

                Button {
                    SettingsTarget.shared.section = nil
                    openSettings()
                } label: {
                    Image(systemName: "gearshape")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Settings (⌘,)")
                .accessibilityLabel("Open Settings")
            }
            .padding(.horizontal, 6)
            .frame(minHeight: Self.railHeight(scale: textScale))
        }
        .background(Theme.sidebar)
        // At launch, each time the popover opens or closes, and when rexEnabled toggles.
        .task(id: "\(showing)-\(rexEnabled)") {
            // Never probe Rex filesystem when T3 is installed and Rex is disabled (`D1`).
            if !T3Client.isInstalled || rexEnabled {
                rexInstalled = await Task.detached { TrustedBinaryLocator.locateRex() != nil }.value
            } else {
                rexInstalled = false
            }
            while !Task.isCancelled {
                if T3Client.isInstalled || !rexEnabled {
                    await agents.refreshT3Control()
                }
                if rexEnabled {
                    await agents.refreshRexReachability()
                }
                await checkGrafana()
                try? await Task.sleep(for: .seconds(5 * 60))
            }
        }
    }

    private func checkGrafana() async {
        guard !ClawbanApp.isDemo, !ClawbanApp.isTesting else { return }
        let client = GrafanaClient.current()
        guard client.isConfigured else { grafana = .off; return }
        if grafana == .off { grafana = .saved }
        do {
            let org = try await client.check()
            grafana = .connected(org)
        } catch {
            // Closing the popover cancels a check; that says nothing about Grafana.
            if !Task.isCancelled { grafana = .failed(error.localizedDescription) }
        }
    }
}

private struct IntegrationDot: View {
    var level: IntegrationStatus.Level
    var size: CGFloat = 7

    var body: some View {
        StatusDot(color: color, size: size)
    }

    private var color: Color {
        switch level {
        case .off, .busy: Theme.sidebarMuted.opacity(0.6)
        case .ok: Theme.green
        case .needsSetup: Theme.amber
        case .failing: Theme.red
        }
    }
}

private struct IntegrationsPopover: View {
    var statuses: [IntegrationStatus]
    var onEnableRex: () -> Void = {}
    var close: () -> Void

    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.openSettings) private var openSettings
    @State private var connecting = false
    @State private var connectError: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Integrations").dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
                .padding(.horizontal, 12).padding(.top, 10).padding(.bottom, 7)
            ForEach(statuses) { status in
                Rectangle().fill(Theme.hairline).frame(height: 1)
                row(status)
            }
        }
        .frame(width: 320)
        .background(Theme.card)
    }

    private func row(_ status: IntegrationStatus) -> some View {
        let error = status.kind == .t3 ? connectError : nil
        return HStack(alignment: .top, spacing: 9) {
            IntegrationDot(level: status.level).padding(.top, 4.5)
            VStack(alignment: .leading, spacing: 2) {
                Text(status.kind.name).dsFont(.body, weight: .medium).foregroundStyle(Theme.text)
                Text(error ?? status.detail).dsFont(.meta)
                    .foregroundStyle(error == nil ? Theme.textDim : Theme.redText)
                    .lineLimit(5).fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            Spacer(minLength: 6)
            if let action = status.action, let title = status.actionTitle {
                let busy = action == .connectT3 && connecting
                Button(busy ? "Connecting…" : title) { run(action, for: status.kind) }
                    .buttonStyle(ActionButtonStyle(tier: status.level.needsAttention ? .primary : .secondary))
                    .disabled(busy)
                    .fixedSize()
            }
            if status.action != .setUp {
                Button { settings(status.kind) } label: {
                    Image(systemName: "gearshape")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("\(status.kind.name) settings")
                .accessibilityLabel("\(status.kind.name) settings")
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 9)
    }

    private func run(_ action: IntegrationStatus.Action, for kind: IntegrationStatus.Kind) {
        switch action {
        case .connectT3:
            connecting = true
            connectError = nil
            Task {
                connectError = await agents.connectT3()
                connecting = false
            }
        case .enableRex:
            onEnableRex()
        case .retryRex:
            Task { await agents.refreshRexReachability() }
        case .syncLinear:
            guard !ClawbanApp.isDemo else { return }
            Task { await linear.syncAll() }
        case .setUp: settings(kind)
        }
    }

    private func settings(_ kind: IntegrationStatus.Kind) {
        SettingsTarget.shared.section = kind
        close()
        openSettings()
    }
}
