import SwiftUI
import UserNotifications

/// The first-run tour (Help → Getting Started shows it again). The words and the order live in `TourStep`; this file
/// only draws them and wires the setup steps to the real settings.
struct GettingStartedView: View {
    var onNewBoard: () -> Void = {}

    /// The step to open on; the tour starts at the first.
    init(initialStep: Int = 0, onNewBoard: @escaping () -> Void = {}) {
        self.onNewBoard = onNewBoard
        _index = State(initialValue: initialStep)
    }

    @Environment(\.dismiss) private var dismiss
    @Environment(\.openSettings) private var openSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(LinearSync.self) private var linear
    @AppStorage(GettingStarted.seenKey) private var seen = false
    @State private var index = 0
    @State private var forward = true

    private let steps = TourStep.allCases
    private var step: TourStep { steps[index] }
    private var isLast: Bool { index == steps.count - 1 }

    var body: some View {
        VStack(spacing: 0) {
            TourStage(scene: step.scene, step: step, animated: !reduceMotion)
                .frame(height: 230)
                .id(step)
                .transition(.asymmetric(insertion: .move(edge: forward ? .trailing : .leading), removal: .opacity))
            VStack(alignment: .leading, spacing: 10) {
                Text(step.title).uiFont(size: 21, weight: .bold).foregroundStyle(Theme.text)
                ForEach(step.lines, id: \.self) { line in
                    Text(line).uiFont(size: 14).foregroundStyle(Theme.textDim)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if step.isSetup || step == .finish {
                    TourAction(step: step, linear: linear, onNewBoard: { finish(); onNewBoard() })
                        .padding(.top, 4)
                }
                Spacer(minLength: 0)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 28).padding(.top, 18)
            Divider()
            footer
        }
        .frame(width: 600, height: 560)
        .background(Theme.canvas)
        .onKeyPress(.rightArrow) { go(1); return .handled }
        .onKeyPress(.leftArrow) { go(-1); return .handled }
        .onDisappear { seen = true }
    }

    private var footer: some View {
        HStack(spacing: 14) {
            Button("Skip") { finish() }.buttonStyle(.plain).foregroundStyle(Theme.textDim)
                .opacity(isLast ? 0 : 1)
            Spacer()
            HStack(spacing: 7) {
                ForEach(Array(steps.enumerated()), id: \.offset) { i, _ in
                    Circle().fill(i == index ? Theme.accent : Theme.hairlineStrong).frame(width: 7, height: 7)
                        .onTapGesture { go(i - index) }
                }
            }
            Spacer()
            Button("Back") { go(-1) }.disabled(index == 0)
            Button(isLast ? "Done" : "Next") { isLast ? finish() : go(1) }
                .buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
        }
        .padding(.horizontal, 24).padding(.vertical, 14)
    }

    private func go(_ delta: Int) {
        let next = min(max(index + delta, 0), steps.count - 1)
        guard next != index else { return }
        forward = delta > 0
        withAnimation(.spring(response: 0.4, dampingFraction: 0.85)) { index = next }
    }

    private func finish() {
        seen = true
        dismiss()
    }
}

// MARK: Setup steps

/// The thing to do on a setup step, wired to the real state. Each one is also in Settings.
private struct TourAction: View {
    var step: TourStep
    var linear: LinearSync
    var onNewBoard: () -> Void

    @Environment(\.openSettings) private var openSettings
    @State private var updates = UpdateController.shared
    @State private var signingIn = false
    @State private var error: String?
    @State private var notificationStatus: UNAuthorizationStatus?
    @State private var rexFound = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            switch step {
            case .linear: linearAction
            case .agents: agentsAction
            case .notifications: notificationsAction
            case .updates: updatesAction
            case .finish: finishAction
            default: EmptyView()
            }
        }
        .task { await refresh() }
    }

    @ViewBuilder private var linearAction: some View {
        if linear.isSignedIn {
            done("Signed in with Linear")
        } else {
            HStack {
                Button(signingIn ? "Waiting for Linear in your browser…" : "Sign in with Linear") {
                    Task { await signIn() }
                }
                .buttonStyle(.borderedProminent).disabled(signingIn)
                if signingIn { ProgressView().controlSize(.small) }
            }
            if let error { Text(error).uiFont(.caption).foregroundStyle(.red) }
            Text("Prefer an API key? It's in Settings → Linear.").uiFont(.caption).foregroundStyle(Theme.textFaint)
        }
    }

    @ViewBuilder private var agentsAction: some View {
        row(T3Client.isInstalled, IntegrationStatus.Kind.t3.name)
        row(rexFound, IntegrationStatus.Kind.rex.name)
        if !T3Client.isInstalled && !rexFound {
            Text("Neither is installed yet. Install one, then reopen this from Help.")
                .uiFont(.caption).foregroundStyle(Theme.textFaint)
        }
        Button("Agent settings…") { openSettings(for: .t3) }
    }

    @ViewBuilder private var notificationsAction: some View {
        if NotificationStatusText.isAllowed(notificationStatus) {
            done("Notifications are on")
        } else if notificationStatus == .denied {
            Text("macOS has them turned off for Clawban.").foregroundStyle(Theme.textDim)
            Button("Open System Settings") { NSWorkspace.shared.open(NotificationSettingsSection.systemSettingsURL) }
        } else {
            Button("Allow notifications") {
                Task {
                    _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge])
                    await refresh()
                }
            }
            .buttonStyle(.borderedProminent)
        }
    }

    @ViewBuilder private var updatesAction: some View {
        if updates.enabled {
            Toggle("Check for updates automatically", isOn: Binding(get: { updates.automaticChecks },
                                                                    set: { updates.automaticChecks = $0 }))
            Toggle("Join the beta (every merged build)", isOn: Binding(get: { updates.betaUpdates },
                                                                      set: { updates.betaUpdates = $0 }))
            Text("You can change either one later in Settings → Updates.").uiFont(.caption).foregroundStyle(Theme.textFaint)
        } else {
            Text("This is a local build, so it doesn't update itself.").foregroundStyle(Theme.textDim)
        }
    }

    @ViewBuilder private var finishAction: some View {
        HStack {
            Button("Make my first board") { onNewBoard() }.buttonStyle(.borderedProminent)
            Button("Open Settings…") { openSettings() }
        }
    }

    private func done(_ text: String) -> some View {
        Label(text, systemImage: "checkmark.circle.fill").foregroundStyle(.green)
    }

    private func row(_ ok: Bool, _ name: String) -> some View {
        Label(ok ? "\(name) found" : "\(name) not found", systemImage: ok ? "checkmark.circle.fill" : "circle.dashed")
            .foregroundStyle(ok ? .green : Theme.textDim)
    }

    private func openSettings(for kind: IntegrationStatus.Kind) {
        SettingsTarget.shared.section = kind
        openSettings()
    }

    private func signIn() async {
        signingIn = true
        error = nil
        defer { signingIn = false }
        do {
            _ = try await linear.signIn()
            await linear.syncAll()
        } catch is CancellationError {
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func refresh() async {
        notificationStatus = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus
        rexFound = await Task.detached { TrustedBinaryLocator.locateRex() != nil }.value
    }
}

// MARK: The animated stage

/// The picture above each step. A looping animation driven by the clock (`TimelineView`), so it costs nothing while
/// another step is showing, and a still frame under Reduce Motion.
private struct TourStage: View {
    var scene: TourStep.Scene
    var step: TourStep
    var animated: Bool

    private var period: Double {
        switch scene {
        case .claw: 5.5
        case .board: 5
        case .mate: 7
        case .minion: 4.5
        case .mission: 8
        case .setup: 3
        }
    }

    /// The frame shown when motion is reduced: the one where the idea is clearest.
    private var stillFrame: Double {
        switch scene {
        case .claw: 0.5
        case .board, .mate: 0.95
        case .minion: 0.5
        case .mission: 0.4
        case .setup: 0
        }
    }

    var body: some View {
        TimelineView(.animation(paused: !animated)) { timeline in
            let t = animated ? (timeline.date.timeIntervalSinceReferenceDate / period).truncatingRemainder(dividingBy: 1)
                             : stillFrame
            ZStack {
                Theme.column
                switch scene {
                case .claw: ClawScene(t: t)
                case .board: BoardScene(t: t)
                case .mate: MateScene(t: t)
                case .minion: MinionScene(t: t)
                case .mission: MissionScene(t: t)
                case .setup: SetupScene(step: step, t: t)
                }
            }
        }
        .clipped()
        .accessibilityHidden(true)
    }
}

private func ramp(_ t: Double, _ from: Double, _ to: Double) -> CGFloat {
    let x = min(max((t - from) / (to - from), 0), 1)
    return CGFloat(x * x * (3 - 2 * x))
}

private struct MiniCard: View {
    var text: String
    var width: CGFloat = 120
    var grip: CGFloat = 0
    var tint: Color = Theme.accent

    var body: some View {
        let shape = DentedCardShape(grip: grip)
        Text(text).uiFont(size: 12, weight: .medium).foregroundStyle(Theme.text)
            .lineLimit(1).padding(.horizontal, 10)
            .frame(width: width, height: 40, alignment: .leading)
            .background { shape.fill(Theme.card) }
            .overlay { shape.stroke(Theme.cardBorder, lineWidth: 1) }
            .overlay(alignment: .leading) { Capsule().fill(tint).frame(width: 3, height: 22).offset(x: 2) }
    }
}

private struct TourChip: View {
    var text: String
    var symbol: String
    var tint: Color = Theme.accent

    var body: some View {
        Label(text, systemImage: symbol).uiFont(size: 12, weight: .semibold).foregroundStyle(tint)
            .padding(.horizontal, 10).padding(.vertical, 6)
            .background(Capsule().fill(tint.opacity(0.14)))
    }
}

// The claw picks a card up and carries it one column over.
private struct ClawScene: View {
    var t: Double

    var body: some View {
        let down = ramp(t, 0, 0.2) - ramp(t, 0.82, 1)
        let grip = ramp(t, 0.2, 0.3) - ramp(t, 0.7, 0.8)
        let move = ramp(t, 0.3, 0.7)
        let columns = ["To do", "Doing", "Done"]
        ZStack(alignment: .topLeading) {
            ForEach(Array(columns.enumerated()), id: \.offset) { i, name in
                RoundedRectangle(cornerRadius: 10).fill(Theme.canvas.opacity(0.7))
                    .frame(width: 160, height: 190)
                    .overlay(alignment: .top) {
                        Text(name).uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.textFaint).padding(.top, 8)
                    }
                    .offset(x: 20 + CGFloat(i) * 172, y: 22)
            }
            MiniCard(text: "Write the docs", width: 140, tint: Theme.green).offset(x: 20 + 172 * 2 + 10, y: 62)
            MiniCard(text: "Add dark mode", width: 140, grip: grip, tint: Theme.accent)
                .overlay(alignment: .top) {
                    CarryingClaw(open: 1 - grip * (1 - CarryingClaw.holding))
                        .offset(y: -(1 - down) * 90)
                        .opacity(down > 0.02 ? 1 : 0)
                }
                .offset(x: 30 + move * 172, y: 120 - grip * 10)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

// The Linear project on the left becomes the board on the right.
private struct BoardScene: View {
    var t: Double

    var body: some View {
        let cards = ["Sign-up page", "Fix login bug", "Write the docs"]
        HStack(spacing: 0) {
            VStack(spacing: 8) {
                TourChip(text: "Linear project", symbol: "square.stack.3d.up.fill", tint: Theme.indigo)
                Text("Website redesign").uiFont(size: 13, weight: .semibold).foregroundStyle(Theme.text)
            }
            .frame(width: 190)
            ZStack {
                Rectangle().fill(Theme.hairlineStrong).frame(height: 2)
                Image(systemName: "arrow.right").foregroundStyle(Theme.accent)
                    .offset(x: (ramp(t, 0, 0.5) - 0.5) * 70).opacity(Double(1 - ramp(t, 0.5, 0.6)))
            }
            .frame(width: 90)
            VStack(alignment: .leading, spacing: 8) {
                TourChip(text: "Board", symbol: "rectangle.3.group.fill")
                ForEach(Array(cards.enumerated()), id: \.offset) { i, name in
                    let pop = ramp(t, 0.45 + Double(i) * 0.12, 0.6 + Double(i) * 0.12)
                    MiniCard(text: name, width: 190, tint: [Theme.blue, Theme.amber, Theme.green][i])
                        .scaleEffect(0.8 + 0.2 * pop).opacity(Double(pop))
                }
            }
            .frame(width: 220, alignment: .leading)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

// You say what you want; the mate answers and the cards appear.
private struct MateScene: View {
    var t: Double

    var body: some View {
        HStack(alignment: .top, spacing: 30) {
            VStack(alignment: .leading, spacing: 12) {
                bubble("Add dark mode", mine: true).opacity(Double(ramp(t, 0.05, 0.15)))
                HStack(alignment: .bottom, spacing: 8) {
                    avatar
                    bubble("On it. Making 3 cards.", mine: false)
                }
                .opacity(Double(ramp(t, 0.3, 0.42)))
            }
            .frame(width: 270, alignment: .leading)
            VStack(alignment: .leading, spacing: 8) {
                ForEach(Array(["Colors", "Toggle", "Tests"].enumerated()), id: \.offset) { i, name in
                    let pop = ramp(t, 0.55 + Double(i) * 0.1, 0.65 + Double(i) * 0.1)
                    MiniCard(text: name, width: 150).scaleEffect(0.8 + 0.2 * pop).opacity(Double(pop))
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var avatar: some View {
        ZStack {
            Circle().fill(Theme.accent.opacity(0.18))
            AgentClaw(working: t > 0.3 && t < 0.6, color: Theme.accent, size: 18)
        }
        .frame(width: 30, height: 30)
    }

    private func bubble(_ text: String, mine: Bool) -> some View {
        Text(text).uiFont(size: 13).foregroundStyle(mine ? Theme.accentForeground : Theme.text)
            .padding(.horizontal, 12).padding(.vertical, 8)
            .background(RoundedRectangle(cornerRadius: 12).fill(mine ? Theme.accent : Theme.card))
            .frame(maxWidth: .infinity, alignment: mine ? .trailing : .leading)
    }
}

// You talk to the mate, the mate hands work to the minion, the minion runs one agent per card.
private struct MinionScene: View {
    var t: Double

    var body: some View {
        let names = ["Colors", "Toggle", "Tests"]
        HStack(spacing: 0) {
            node("You", "person.fill", Theme.blue)
            link(start: 0, end: 0.35)
            node("Mate", "bubble.left.fill", Theme.accent)
            link(start: 0.3, end: 0.65)
            node("Minion", "gearshape.2.fill", Theme.amber)
            VStack(spacing: 8) {
                ForEach(Array(names.enumerated()), id: \.offset) { i, name in
                    HStack(spacing: 6) {
                        dot(start: 0.6 + Double(i) * 0.05, end: 0.85)
                        MiniCard(text: name, width: 100, tint: Theme.green)
                            .overlay(alignment: .trailing) {
                                AgentClaw(working: true, color: Theme.accent, size: 16).padding(.trailing, 8)
                            }
                    }
                }
            }
            .padding(.leading, 6)
        }
        .padding(.horizontal, 24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func node(_ name: String, _ symbol: String, _ tint: Color) -> some View {
        VStack(spacing: 6) {
            Image(systemName: symbol).font(.system(size: 20)).foregroundStyle(tint)
                .frame(width: 52, height: 52).background(Circle().fill(tint.opacity(0.16)))
            Text(name).uiFont(size: 12, weight: .semibold).foregroundStyle(Theme.text)
        }
    }

    /// A line with a pulse running along it between two nodes.
    private func link(start: Double, end: Double) -> some View {
        ZStack {
            Rectangle().fill(Theme.hairlineStrong).frame(height: 2)
            dot(start: start, end: end).offset(x: (ramp(t, start, end) - 0.5) * 60)
        }
        .frame(width: 70)
    }

    private func dot(start: Double, end: Double) -> some View {
        let on = t > start && t < end + 0.1
        return Circle().fill(Theme.accent).frame(width: 8, height: 8).opacity(on ? 1 : 0)
    }
}

// The mission's steps, with the claw hopping along them.
private struct MissionScene: View {
    var t: Double

    var body: some View {
        let phases = MissionPhase.steps
        let active = min(Int(t * Double(phases.count)), phases.count - 1)
        VStack(spacing: 16) {
            TourChip(text: "Mission: add dark mode", symbol: "flag.fill")
            HStack(spacing: 8) {
                ForEach(Array(phases.enumerated()), id: \.offset) { i, phase in
                    VStack(spacing: 6) {
                        AgentClaw(working: i == active, color: Theme.accent, size: 22)
                            .opacity(i == active ? 1 : 0)
                        Text(phase.label).uiFont(size: 12, weight: .semibold)
                            .foregroundStyle(i == active ? Theme.accentForeground : i < active ? Theme.text : Theme.textDim)
                            .frame(width: 100, height: 34)
                            .background(Capsule().fill(i == active ? Theme.accent : i < active ? Theme.accent.opacity(0.2) : Theme.card))
                    }
                    .animation(.spring(response: 0.35, dampingFraction: 0.75), value: active)
                }
            }
            Text(TourStep.whatHappens(in: phases[active])).uiFont(size: 13).foregroundStyle(Theme.textDim)
                .id(active)
                .transition(.opacity)
        }
        .animation(.easeInOut(duration: 0.25), value: active)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

// The setup steps: the claw waits, working, over a badge for the thing being set up.
private struct SetupScene: View {
    var step: TourStep
    var t: Double

    var body: some View {
        VStack(spacing: 14) {
            AgentClaw(working: true, color: Theme.accent, size: 58)
            Image(systemName: symbol).font(.system(size: 22, weight: .semibold)).foregroundStyle(Theme.accent)
                .frame(width: 52, height: 52).background(Circle().fill(Theme.accent.opacity(0.16)))
                .offset(y: CGFloat(sin(t * 2 * .pi)) * 3)
        }
    }

    private var symbol: String {
        switch step {
        case .linear: "link"
        case .agents: "terminal.fill"
        case .notifications: "bell.fill"
        case .updates: "arrow.triangle.2.circlepath"
        default: "checkmark"
        }
    }
}

/// Settings → Getting Started: the tour is shown once by itself; this is how to see it again.
struct GettingStartedSettingsSection: View {
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Section {
            Button("Show Getting Started…") {
                openWindow(id: "main")
                GettingStarted.request()
            }
        } header: {
            Text("Getting Started")
        } footer: {
            Text("The tour explains boards, the mate, the minion and missions. It only opens by itself the first time.")
                .uiFont(.caption).foregroundStyle(.secondary)
        }
    }
}
