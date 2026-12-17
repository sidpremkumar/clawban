import Foundation

/// The Getting Started tour, as data. The view (`GettingStartedView`) only draws what's here, and everything that can
/// drift from the code is read from the code instead of retyped:
///
/// - the mission steps come from `MissionPhase.steps`,
/// - the services come from `IntegrationStatus.Kind`, and `step(for:)` switches over it with no `default`, so adding
///   a service doesn't compile until the tour says where it's covered,
/// - whether a setup step is done comes from the real state (signed in, permission granted, checks on).
///
/// `GettingStartedTests` fails when a step is empty, wordy, or points at something that no longer exists.
enum TourStep: String, CaseIterable, Identifiable {
    case welcome, board, mate, minion, mission, linear, agents, notifications, updates, finish

    var id: String { rawValue }

    /// What the animation above the text shows.
    enum Scene: Equatable {
        case claw, board, mate, minion, mission
        /// A setup step: the claw waits while the user does the thing.
        case setup
    }

    var scene: Scene {
        switch self {
        case .welcome: .claw
        case .board: .board
        case .mate: .mate
        case .minion: .minion
        case .mission: .mission
        case .linear, .agents, .notifications, .updates, .finish: .setup
        }
    }

    /// True for the steps where the user sets something up (they get an action and a "done" tick).
    var isSetup: Bool { scene == .setup && self != .finish }

    var title: String {
        switch self {
        case .welcome: "Meet the claw"
        case .board: "A board is a Linear project"
        case .mate: "Your mate plans with you"
        case .minion: "Your minion runs the board"
        case .mission: "A mission is a big goal"
        case .linear: "Connect Linear"
        case .agents: "Pick who does the work"
        case .notifications: "Let it tap your shoulder"
        case .updates: "Updates and the beta"
        case .finish: "That's it"
        }
    }

    /// Short sentences, plain words. `GettingStartedTests` keeps them short.
    var lines: [String] {
        switch self {
        case .welcome:
            ["Clawban is a to-do board for you and a team of AI agents.",
             "The claw picks up a card. Whoever holds a card is working on it: you, when you drag it, or an agent."]
        case .board:
            ["Each board mirrors one project in Linear.",
             "Every Linear issue is a card. Move a card here and it moves in Linear too."]
        case .mate:
            ["The mate is an AI that lives on one board. It's the one you talk to.",
             "Say what you want. It makes the cards, and asks when it's stuck."]
        case .minion:
            ["The minion is the mate's helper. It does the boring part.",
             "It starts an agent on each card, watches them, and only bugs the mate when something needs you."]
        case .mission:
            ["A mission is a goal too big for one card, like \"add dark mode\".",
             "You and the mate go through these steps, one at a time: \(Self.missionSteps.joined(separator: ", ")).",
             "Nothing gets built until you say yes."]
        case .linear:
            ["Sign in so your Linear projects show up as boards.",
             "No key to copy: it opens Linear in your browser."]
        case .agents:
            ["Agents are the coding tools that do the work on a card.",
             "Clawban uses \(Self.agentNames.joined(separator: " or ")). Install one and it shows up here."]
        case .notifications:
            ["Agents take a while. Clawban tells you when one needs you or is done.",
             "Allow notifications so you don't have to watch the board."]
        case .updates:
            ["Clawban can check for new versions and update itself.",
             "It waits until you've been away for a bit before restarting.",
             "Want new stuff sooner? Join the beta and get every build as soon as it's merged, before it's released."]
        case .finish:
            ["Everything else lives in Settings: look, Linear, agents, notifications.",
             "Make your first board, and say hi to the mate."]
        }
    }

    /// The mission steps by name, straight from `MissionPhase`.
    static var missionSteps: [String] { MissionPhase.steps.map(\.label) }

    /// What happens in each mission step, one line. No `default`: a new `MissionPhase` must be described here.
    static func whatHappens(in phase: MissionPhase) -> String {
        switch phase {
        case .proposed: "The mate suggests it."
        case .planning: "You and the mate talk it through, one question at a time."
        case .approve: "You read the plan and say yes."
        case .build: "Agents build it, one card each."
        case .checks: "Final checks run. Then it's done."
        case .done: "All done."
        case .cancelled: "Called off."
        }
    }

    /// The agent tools by name, straight from `IntegrationStatus.Kind`.
    static var agentNames: [String] { IntegrationStatus.Kind.allCases.filter(Self.isAgentRuntime).map(\.name) }

    private static func isAgentRuntime(_ kind: IntegrationStatus.Kind) -> Bool {
        switch kind {
        case .t3, .rex: true
        case .linear, .grafana: false
        }
    }

    /// The step that covers a service. Switching with no `default` is the point: a new `Kind` must be placed here, or
    /// the app doesn't build. Services with no step of their own (nil) are found under Settings, which `finish` says.
    static func step(for kind: IntegrationStatus.Kind) -> TourStep? {
        switch kind {
        case .t3, .rex: .agents
        case .linear: .linear
        case .grafana: nil
        }
    }
}

/// When the tour opens by itself.
enum GettingStarted {
    /// Set once the tour has been opened or skipped, so it only greets you the first time.
    static let seenKey = "gettingStarted.seen"

    /// Someone asked for the tour (Help, Settings) while the main window may not exist yet. The window takes it when it
    /// appears; one that's already open hears the notification.
    @MainActor static var requested = false

    @MainActor static func request() {
        requested = true
        NotificationCenter.default.post(name: .showGettingStarted, object: nil)
    }

    enum Launch: Equatable {
        case show
        /// Not a first run (the user already has boards): don't greet them, and remember that.
        case markSeen
        case nothing
    }

    /// A fresh install with no boards gets the tour. Someone updating from an older build already has boards and
    /// doesn't; it's in Help for them.
    static func launch(seen: Bool, boardCount: Int, isDemo: Bool, isTesting: Bool) -> Launch {
        guard !seen, !isDemo, !isTesting else { return .nothing }
        return boardCount == 0 ? .show : .markSeen
    }
}
