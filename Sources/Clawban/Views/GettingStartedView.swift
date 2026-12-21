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
    @Environment(\.uiTextScale) private var textScale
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
                .frame(height: 284)
                .id(step)
                .transition(.asymmetric(insertion: .move(edge: forward ? .trailing : .leading), removal: .opacity))
            Rectangle().fill(Theme.hairline).frame(height: 1)
            VStack(alignment: .leading, spacing: 10) {
                Text(step.title).uiFont(size: 20, weight: .semibold).foregroundStyle(Theme.text)
                ForEach(step.lines, id: \.self) { line in
                    Text(line).dsFont(.body).foregroundStyle(Theme.textDim)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if step.isSetup || step == .finish {
                    TourAction(step: step, linear: linear, onSkip: { go(1) }, onNewBoard: { finish(); onNewBoard() })
                        .padding(.top, 4)
                }
                Spacer(minLength: 0)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 24).padding(.top, 18)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            footer
        }
        .frame(width: 600, height: 620)
        .background(Theme.canvas)
        .onKeyPress(.rightArrow) { go(1); return .handled }
        .onKeyPress(.leftArrow) { go(-1); return .handled }
        .onDisappear { seen = true }
    }

    private var footer: some View {
        HStack(spacing: 12) {
            Button("Skip") { finish() }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .opacity(isLast ? 0 : 1)
                .disabled(isLast)
            Spacer()
            HStack(spacing: 7) {
                ForEach(Array(steps.enumerated()), id: \.offset) { i, _ in
                    Circle().fill(i == index ? Theme.accent : Theme.hairlineStrong).frame(width: 7, height: 7)
                        .onTapGesture { go(i - index) }
                }
            }
            Spacer()
            Button("Back") { go(-1) }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .disabled(index == 0)
            Button(isLast ? "Done" : "Next") { isLast ? finish() : go(1) }
                .buttonStyle(ActionButtonStyle(tier: .primary))
                .keyboardShortcut(.defaultAction)
        }
        .padding(.horizontal, 16)
        .frame(minHeight: DS.BarHeight.sheetBar(scale: textScale))
        .background(Theme.toolbar)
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
    var onSkip: () -> Void
    var onNewBoard: () -> Void

    @Environment(\.openSettings) private var openSettings
    @State private var keyDraft = ""
    @State private var testingKey = false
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
        if linear.isSignedIn || linear.isConfigured {
            done(linear.isSignedIn ? "Signed in with Linear" : "Linear API key saved")
        } else {
            HStack(spacing: 8) {
                Button(signingIn ? "Waiting for Linear in your browser…" : "Sign in with Linear") {
                    Task { await signIn() }
                }
                .buttonStyle(ActionButtonStyle(tier: .primary))
                .disabled(signingIn || testingKey)
                if signingIn { Spinner(color: Theme.textDim, size: 11) }
                Button("Skip for now") { onSkip() }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
            }
            Text("Or paste a personal API key").dsFont(.meta).foregroundStyle(Theme.textFaint).padding(.top, 2)
            HStack(spacing: 8) {
                SecureField("lin_api_…", text: $keyDraft)
                    .dsFont(.mono)
                    .panelField()
                    .frame(maxWidth: 300)
                Button("Save & Test") { Task { await saveKey() } }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .disabled(keyDraft.trimmingCharacters(in: .whitespaces).isEmpty || testingKey || signingIn)
                if testingKey { Spinner(color: Theme.textDim, size: 11) }
            }
            if let error { Text(error).dsFont(.meta).foregroundStyle(Theme.redText) }
            Button("Get a key from Linear") {
                LinearOpener.open(url: "https://linear.app/settings/account/security")
            }
            .buttonStyle(.link)
            .dsFont(.meta)
        }
    }

    @ViewBuilder private var agentsAction: some View {
        row(T3Client.isInstalled, IntegrationStatus.Kind.t3.name)
        row(rexFound, IntegrationStatus.Kind.rex.name)
        if !T3Client.isInstalled && !rexFound {
            Text("Neither is installed yet. Install one, then reopen this from Help.")
                .dsFont(.meta).foregroundStyle(Theme.textFaint)
        }
        Button("Agent settings…") { openSettings(for: .t3) }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
    }

    @ViewBuilder private var notificationsAction: some View {
        if NotificationStatusText.isAllowed(notificationStatus) {
            done("Notifications are on")
        } else if notificationStatus == .denied {
            Text("macOS has them turned off for Clawban.").dsFont(.body).foregroundStyle(Theme.textDim)
            Button("Open System Settings") { NSWorkspace.shared.open(NotificationSettingsSection.systemSettingsURL) }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
        } else {
            Button("Allow notifications") {
                Task {
                    _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge])
                    await refresh()
                }
            }
            .buttonStyle(ActionButtonStyle(tier: .primary))
        }
    }

    @ViewBuilder private var updatesAction: some View {
        if updates.enabled {
            Toggle("Check for updates automatically", isOn: Binding(get: { updates.automaticChecks },
                                                                    set: { updates.automaticChecks = $0 }))
                .dsFont(.body)
        }
        Toggle("Join the beta (every merged build)", isOn: Binding(get: { updates.betaUpdates },
                                                                  set: { updates.betaUpdates = $0 }))
            .dsFont(.body)
        Text(updates.enabled ? "You can change either one later in Settings → Updates."
                             : "This is a local build, so it doesn't update itself; the choice applies to released builds.")
            .dsFont(.meta).foregroundStyle(Theme.textFaint)
    }

    @ViewBuilder private var finishAction: some View {
        HStack(spacing: 8) {
            Button("Make my first board") { onNewBoard() }
                .buttonStyle(ActionButtonStyle(tier: .primary))
            Button("Open Settings…") { openSettings() }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
        }
    }

    private func done(_ text: String) -> some View {
        Label(text, systemImage: "checkmark.circle.fill").dsFont(.body).foregroundStyle(Theme.green)
    }

    private func row(_ ok: Bool, _ name: String) -> some View {
        Label(ok ? "\(name) found" : "\(name) not found", systemImage: ok ? "checkmark.circle.fill" : "circle.dashed")
            .dsFont(.body)
            .foregroundStyle(ok ? Theme.green : Theme.textDim)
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

    private func saveKey() async {
        testingKey = true
        error = nil
        defer { testingKey = false }
        let key = keyDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            _ = try await LinearClient(apiKey: key).viewerName()
            linear.saveKey(key)
            keyDraft = ""
            await linear.syncAll()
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
struct TourStage: View {
    var scene: TourStep.Scene
    var step: TourStep
    var animated: Bool
    @Environment(\.tourFilmTime) private var filmTime

    fileprivate var period: Double {
        switch scene {
        case .claw: 5.5
        case .board: 5
        case .mate: 9
        case .minion: 7
        case .mission: 10
        case .setup: 3
        }
    }

    /// How long one loop of the scene takes, in seconds. The README film plays each scene for this long.
    static func loopSeconds(_ scene: TourStep.Scene) -> Double {
        TourStage(scene: scene, step: .welcome, animated: false).period
    }

    /// The moment of a scene where the idea is clearest (also what Reduce Motion shows).
    static func stillTime(_ scene: TourStep.Scene) -> Double {
        TourStage(scene: scene, step: .welcome, animated: false).stillFrame
    }

    /// The frame shown when motion is reduced: the one where the idea is clearest.
    fileprivate var stillFrame: Double {
        switch scene {
        case .claw: 0.5
        case .board: 0.9
        case .mate: 0.85
        case .minion: 0.7
        case .mission: 0.8
        case .setup: 0
        }
    }

    var body: some View {
        TimelineView(.animation(paused: !animated || filmTime != nil)) { timeline in
            let t = filmTime ?? (animated ? (timeline.date.timeIntervalSinceReferenceDate / period).truncatingRemainder(dividingBy: 1)
                             : stillFrame)
            ZStack {
                Theme.column
                switch scene {
                case .claw: ClawScene(t: t)
                case .board: BoardScene(t: t).offset(y: 14)
                case .mate: MateScene(t: t).offset(y: 14)
                case .minion: MinionScene(t: t).offset(y: 14)
                case .mission: MissionScene(t: t).offset(y: 14)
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
    var fontSize: CGFloat = 12

    var body: some View {
        let shape = DentedCardShape(grip: grip)
        Text(text).uiFont(size: fontSize, weight: .medium).foregroundStyle(Theme.text)
            .lineLimit(1).padding(.horizontal, 10)
            .frame(width: width, height: 40, alignment: .leading)
            .background { shape.fill(Theme.card) }
            .overlay { shape.stroke(Theme.cardBorder, lineWidth: 1) }
            .overlay(alignment: .leading) { Capsule().fill(tint).frame(width: 3, height: 22).offset(x: 2) }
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

// MARK: A drawing of the real window

/// Where things are in the drawing, in the drawing's own points. They follow the real window: boards in the sidebar,
/// the Captain button at the top right, and the captain's panel (Chat, Minion, Inbox, Canvas, with a chip per mission under
/// Chat) sliding in over the board's right edge.
private enum Mock {
    static let size = CGSize(width: 560, height: 236)
    static let toolbar: CGFloat = 26
    static let sidebarW: CGFloat = 142
    static let panelW: CGFloat = 208
    static var panelX: CGFloat { size.width - panelW }
    static let tabNames = ["Chat", "Minion", "Inbox", "Canvas"]
    static func tab(_ i: Int) -> CGRect {
        let w = (panelW - 16) / CGFloat(tabNames.count)
        return CGRect(x: panelX + 8 + CGFloat(i) * w, y: toolbar + 8, width: w, height: 22)
    }
    static let chipsY = toolbar + 38
    static let mateButton = CGRect(x: size.width - 100, y: 3, width: 92, height: 20)
    static let boardRow = CGRect(x: 6, y: toolbar + 30, width: sidebarW - 12, height: 24)
    static let bodyTop = toolbar + 70
}

private struct MockCard: Identifiable {
    var column: Int
    var row: Int
    var text: String
    var tint: Color
    var working = false
    var pop: CGFloat = 1
    var id: String { "\(column)-\(row)-\(text)" }
}

private struct MockChip: Identifiable {
    var text: String
    var badge: String?
    var selected: Bool
    var id: String { text }
}

/// Points at one thing in the drawing: a pulsing ring, and a label above it.
private struct Callout {
    var rect: CGRect
    var text: String
}

private struct AppMock<PanelBody: View>: View {
    var t: Double
    /// 0 closed, 1 open.
    var panel: CGFloat = 0
    var tab = 0
    var chips: [MockChip] = []
    var cards: [MockCard] = []
    var boards = ["Website redesign", "Mobile app", "Chores"]
    var callout: Callout?
    @ViewBuilder var panelBody: PanelBody

    var body: some View {
        ZStack(alignment: .topLeading) {
            RoundedRectangle(cornerRadius: 10).fill(Theme.canvas)
            sidebar
            board
            toolbar
            panelView.offset(x: (1 - panel) * Mock.panelW)
            if let callout { pointer(callout) }
        }
        .frame(width: Mock.size.width, height: Mock.size.height, alignment: .topLeading)
        .clipShape(RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Theme.hairlineStrong, lineWidth: 1))
        .overlay(alignment: .topLeading) { if let callout { label(callout) } }
    }

    private var toolbar: some View {
        ZStack(alignment: .topLeading) {
            Rectangle().fill(Theme.toolbar).frame(width: Mock.size.width - Mock.sidebarW, height: Mock.toolbar)
                .offset(x: Mock.sidebarW)
            HStack(spacing: 5) {
                Circle().fill(.red.opacity(0.7)).frame(width: 7, height: 7)
                Circle().fill(.yellow.opacity(0.7)).frame(width: 7, height: 7)
                Circle().fill(.green.opacity(0.7)).frame(width: 7, height: 7)
            }
            .offset(x: 10, y: 9)
            Text(boards.first ?? "").uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.text)
                .offset(x: Mock.sidebarW + 10, y: 6)
            Label("Captain", systemImage: "sailboat.fill").uiFont(size: 11, weight: .medium)
                .foregroundStyle(panel > 0.5 ? Theme.accent : Theme.textDim)
                .padding(.horizontal, 8)
                .frame(width: Mock.mateButton.width, height: Mock.mateButton.height)
                .background(RoundedRectangle(cornerRadius: 6).fill(panel > 0.5 ? Theme.accent.opacity(0.16) : Theme.card))
                .offset(x: Mock.mateButton.minX, y: Mock.mateButton.minY)
        }
    }

    private var sidebar: some View {
        ZStack(alignment: .topLeading) {
            Rectangle().fill(Theme.sidebar).frame(width: Mock.sidebarW, height: Mock.size.height)
            Text("BOARDS").uiFont(size: 9, weight: .semibold).foregroundStyle(Theme.sidebarMuted).offset(x: 12, y: Mock.toolbar + 12)
            ForEach(Array(boards.enumerated()), id: \.offset) { i, name in
                HStack(spacing: 6) {
                    Image(systemName: "square.stack.3d.up.fill").font(.system(size: 9)).foregroundStyle(Theme.indigo)
                    Text(name).uiFont(size: 11, weight: i == 0 ? .semibold : .regular).lineLimit(1)
                        .foregroundStyle(i == 0 ? Theme.sidebarText : Theme.sidebarMuted)
                }
                .padding(.horizontal, 8)
                .frame(width: Mock.boardRow.width, height: Mock.boardRow.height, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 6).fill(i == 0 ? Theme.sidebarRowSelected : .clear))
                .offset(x: Mock.boardRow.minX, y: Mock.boardRow.minY + CGFloat(i) * 27)
            }
        }
    }

    private var board: some View {
        ZStack(alignment: .topLeading) {
            ForEach(Array(["To do", "Doing", "Done"].enumerated()), id: \.offset) { i, name in
                Text(name).uiFont(size: 9, weight: .semibold).foregroundStyle(Theme.textFaint)
                    .offset(x: Mock.sidebarW + 12 + CGFloat(i) * 96, y: Mock.toolbar + 10)
            }
            ForEach(cards) { c in
                MiniCard(text: c.text, width: 88, tint: c.tint, fontSize: 10.5)
                    .scaleEffect(0.8 + 0.2 * c.pop).opacity(Double(c.pop))
                    .overlay(alignment: .trailing) {
                        if c.working { AgentClaw(working: true, color: Theme.accent, size: 14).padding(.trailing, 6) }
                    }
                    .offset(x: Mock.sidebarW + 12 + CGFloat(c.column) * 96, y: Mock.toolbar + 28 + CGFloat(c.row) * 46)
            }
        }
    }

    private var panelView: some View {
        ZStack(alignment: .topLeading) {
            Rectangle().fill(Theme.column).frame(width: Mock.panelW, height: Mock.size.height - Mock.toolbar)
                .overlay(alignment: .leading) { Rectangle().fill(Theme.hairlineStrong).frame(width: 1) }
            HStack(spacing: 0) {
                ForEach(Array(Mock.tabNames.enumerated()), id: \.offset) { i, name in
                    Text(name).uiFont(size: 10, weight: i == tab ? .semibold : .regular)
                        .foregroundStyle(i == tab ? Theme.text : Theme.textDim)
                        .frame(width: Mock.tab(i).width, height: Mock.tab(i).height)
                        .background(RoundedRectangle(cornerRadius: 5).fill(i == tab ? Theme.cardHover : .clear))
                }
            }
            .background(RoundedRectangle(cornerRadius: 6).fill(Theme.canvas))
            .offset(x: 8, y: 8)
            if tab == 0 && !chips.isEmpty { chipRow.offset(x: 8, y: 38) }
            panelBody.frame(width: Mock.panelW - 20, alignment: .leading).offset(x: 10, y: 68)
        }
        .frame(width: Mock.panelW, height: Mock.size.height - Mock.toolbar, alignment: .topLeading)
        .offset(x: Mock.panelX, y: Mock.toolbar)
    }

    private var chipRow: some View {
        HStack(spacing: 4) {
            ForEach(chips) { chip in
                HStack(spacing: 3) {
                    Text(chip.text)
                    if let badge = chip.badge { Text(badge).foregroundStyle(Theme.green).monospacedDigit() }
                }
                .uiFont(size: 10, weight: chip.selected ? .semibold : .regular)
                .foregroundStyle(chip.selected ? Theme.text : Theme.textDim)
                .padding(.horizontal, 7).padding(.vertical, 4)
                .background(RoundedRectangle(cornerRadius: 6).fill(chip.selected ? Theme.cardHover : .clear))
                .fixedSize()
            }
            Spacer(minLength: 0)
            Label("Crew", systemImage: "bubble.left.and.bubble.right").uiFont(size: 10).foregroundStyle(Theme.textDim).fixedSize()
        }
        .frame(width: Mock.panelW - 16)
    }

    private func pointer(_ c: Callout) -> some View {
        let pulse = 0.55 + 0.45 * sin(t * .pi * 2 * 4)
        return RoundedRectangle(cornerRadius: 7).stroke(Theme.accent, lineWidth: 2)
            .frame(width: c.rect.width + 8, height: c.rect.height + 8)
            .opacity(pulse)
            .offset(x: c.rect.minX - 4, y: c.rect.minY - 4)
            .allowsHitTesting(false)
    }

    /// The words, above the window, joined to the ring by a line.
    private func label(_ c: Callout) -> some View {
        let x = min(max(c.rect.midX, 110), Mock.size.width - 110)
        return ZStack(alignment: .topLeading) {
            Rectangle().fill(Theme.accent).frame(width: 2, height: max(c.rect.minY - 4 + 14, 0))
                .offset(x: c.rect.midX - 1, y: -14)
            Text(c.text).uiFont(size: 12, weight: .semibold).foregroundStyle(Theme.accentForeground)
                .padding(.horizontal, 10).padding(.vertical, 5)
                .background(Capsule().fill(Theme.accent))
                .fixedSize()
                .position(x: x, y: -22)
        }
        .allowsHitTesting(false)
    }
}

// Boards are in the sidebar, and each one is a Linear project.
private struct BoardScene: View {
    var t: Double

    var body: some View {
        let pops = (0..<3).map { ramp(t, 0.2 + Double($0) * 0.12, 0.35 + Double($0) * 0.12) }
        AppMock(t: t,
                cards: [MockCard(column: 0, row: 0, text: "Sign-up page", tint: Theme.blue, pop: pops[0]),
                        MockCard(column: 0, row: 1, text: "Fix login bug", tint: Theme.amber, pop: pops[1]),
                        MockCard(column: 1, row: 0, text: "Write docs", tint: Theme.green, pop: pops[2])],
                callout: Callout(rect: Mock.boardRow, text: "Each board is a Linear project")) { EmptyView() }
    }
}

// The captain lives behind the Captain button, in the panel on the right.
private struct MateScene: View {
    var t: Double

    var body: some View {
        let open = ramp(t, 0.2, 0.32)
        let pops = (0..<3).map { ramp(t, 0.68 + Double($0) * 0.07, 0.76 + Double($0) * 0.07) }
        AppMock(t: t, panel: open, tab: 0,
                cards: [MockCard(column: 0, row: 0, text: "Colors", tint: Theme.accent, pop: pops[0]),
                        MockCard(column: 0, row: 1, text: "Toggle", tint: Theme.accent, pop: pops[1]),
                        MockCard(column: 1, row: 0, text: "Tests", tint: Theme.accent, pop: pops[2])],
                callout: open < 0.5 ? Callout(rect: Mock.mateButton, text: "Your captain lives behind this button")
                                    : Callout(rect: CGRect(x: Mock.panelX + 6, y: Mock.toolbar + 36, width: Mock.panelW - 12, height: 150),
                                              text: "Talk to it here")) {
            VStack(alignment: .leading, spacing: 8) {
                bubble("Add dark mode", mine: true).opacity(Double(ramp(t, 0.4, 0.48)))
                bubble("On it. Making 3 cards.", mine: false).opacity(Double(ramp(t, 0.55, 0.63)))
            }
        }
    }

    private func bubble(_ text: String, mine: Bool) -> some View {
        Text(text).uiFont(size: 11).foregroundStyle(mine ? Theme.accentForeground : Theme.text)
            .padding(.horizontal, 9).padding(.vertical, 6)
            .background(RoundedRectangle(cornerRadius: 9).fill(mine ? Theme.accent : Theme.card))
            .frame(maxWidth: .infinity, alignment: mine ? .trailing : .leading)
    }
}

// The minion has its own tab in the captain's panel, and an agent per card on the board.
private struct MinionScene: View {
    var t: Double

    var body: some View {
        let tab = t > 0.2 ? 1 : 0
        let lines = ["Started an agent on Colors", "Started an agent on Toggle", "Started an agent on Tests", "Watching their PRs"]
        let working = (0..<3).map { t > 0.35 + Double($0) * 0.1 }
        AppMock(t: t, panel: 1, tab: tab,
                chips: [MockChip(text: "Board", badge: nil, selected: true)],
                cards: [MockCard(column: 0, row: 0, text: "Colors", tint: Theme.green, working: working[0]),
                        MockCard(column: 0, row: 1, text: "Toggle", tint: Theme.green, working: working[1]),
                        MockCard(column: 1, row: 0, text: "Tests", tint: Theme.green, working: working[2])],
                callout: Callout(rect: Mock.tab(1), text: "The Minion tab: it runs the board")) {
            VStack(alignment: .leading, spacing: 7) {
                if tab == 1 {
                    ForEach(Array(lines.enumerated()), id: \.offset) { i, line in
                        Label(line, systemImage: i < 3 ? "play.fill" : "eye.fill").uiFont(size: 10.5)
                            .foregroundStyle(Theme.textDim).lineLimit(1)
                            .opacity(Double(ramp(t, 0.3 + Double(i) * 0.1, 0.38 + Double(i) * 0.1)))
                    }
                } else {
                    Text("The captain and you talk here.").uiFont(size: 10.5).foregroundStyle(Theme.textFaint)
                }
            }
        }
    }
}

// Each mission is a chip along the top of the captain's Chat, with its own steps.
private struct MissionScene: View {
    var t: Double

    var body: some View {
        let phases = MissionPhase.steps
        let shown = t > 0.12
        let active = min(Int(max(t - 0.25, 0) / 0.75 * Double(phases.count)), phases.count - 1)
        let chips = shown ? [MockChip(text: "Board", badge: nil, selected: false),
                             MockChip(text: "Dark mode", badge: active >= 2 ? "1/3" : nil, selected: true)]
                          : [MockChip(text: "Board", badge: nil, selected: true)]
        AppMock(t: t, panel: 1, tab: 0, chips: chips,
                callout: shown ? Callout(rect: CGRect(x: Mock.panelX + 52, y: Mock.toolbar + 36, width: 92, height: 22),
                                         text: "A mission gets its own tab") : nil) {
            VStack(alignment: .leading, spacing: 6) {
                if shown {
                    Text("Add dark mode").uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.text)
                    ForEach(Array(phases.enumerated()), id: \.offset) { i, phase in
                        HStack(spacing: 6) {
                            Image(systemName: i < active ? "checkmark.circle.fill" : i == active ? "circle.inset.filled" : "circle")
                                .font(.system(size: 10)).foregroundStyle(i <= active ? Theme.accent : Theme.textFaint)
                            VStack(alignment: .leading, spacing: 1) {
                                Text(phase.label).uiFont(size: 10.5, weight: i == active ? .semibold : .regular)
                                    .foregroundStyle(i == active ? Theme.text : Theme.textDim)
                                if i == active {
                                    Text(TourStep.whatHappens(in: phase)).uiFont(size: 9.5).foregroundStyle(Theme.textFaint)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                            }
                        }
                    }
                }
            }
            .animation(.easeInOut(duration: 0.25), value: active)
        }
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
        SettingsCard(
            section: .gettingStarted,
            footer: "The tour explains boards, the captain, the minion and missions. It only opens by itself the first time."
        ) {
            Button("Show Getting Started…") {
                openWindow(id: "main")
                GettingStarted.request()
            }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
        }
    }
}

// MARK: Filming

private struct TourFilmTimeKey: EnvironmentKey { static let defaultValue: Double? = nil }

extension EnvironmentValues {
    /// Pins every tour scene to one moment (0…1 of its loop) instead of the clock. Only `TourFilmTests` sets it, to
    /// render the frames of the video in the README from the real view.
    var tourFilmTime: Double? {
        get { self[TourFilmTimeKey.self] }
        set { self[TourFilmTimeKey.self] = newValue }
    }
}
