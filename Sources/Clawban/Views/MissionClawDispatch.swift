import SwiftUI
import AppKit

/// Coordinate space shared by the Mission Workbench, its decision controls, and the Captain Bay drop target.
enum MissionClawSpace {
    static let name = "missionWorkbench"
}

/// One answered decision or plan approval carried from the right rail to the Captain Bay by the gantry claw.
struct MissionCrate: Equatable, Identifiable {
    enum Kind: Equatable {
        case decision
        case approval
    }

    var id = UUID()
    /// Short badge printed on the crate, e.g. "D5" or "Approve".
    var tag: String
    /// One-line summary of what the user picked.
    var summary: String
    var kind: Kind = .decision

    @MainActor var tint: Color {
        switch kind {
        case .decision: Theme.amber
        case .approval: Theme.green
        }
    }
}

/// Parsed structure of one decision option so long options stay scannable in stacked rows.
struct ParsedDecisionOption: Equatable {
    var title: String
    var detail: String?
    var recommended: Bool
}

/// Pure geometry, text formatting, and trajectory helpers for the Mission Workbench claw delivery.
enum MissionClawPlan {
    static let crateSize = CGSize(width: 210, height: 42)
    /// Context strings longer than this start collapsed behind a teaser so options stay visible immediately.
    static let longContextThreshold = 150

    /// Height the crate lifts to before sliding horizontally across the workbench.
    static func carryY(from sourceY: CGFloat, to targetY: CGFloat) -> CGFloat {
        max(min(sourceY, targetY) - 46, 54)
    }

    /// Pendulum lean in degrees while the trolley moves across `dx`.
    static func tilt(dx: CGFloat) -> Double {
        guard abs(dx) >= 12 else { return 0 }
        return max(-10, min(10, Double(dx) / 38))
    }

    /// Snappy travel duration for `distance` points.
    static func duration(distance: CGFloat) -> Double {
        min(0.18 + abs(distance) / 1900, 0.50)
    }

    /// Compact single-line summary for the flying crate badge.
    static func summary(from raw: String, maxLength: Int = 34) -> String {
        let parsed = parseOption(raw)
        let collapsed = parsed.title
            .replacingOccurrences(of: "\\s+", with: " ", options: .regularExpression)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard collapsed.count > maxLength else { return collapsed }
        let idx = collapsed.index(collapsed.startIndex, offsetBy: max(maxLength - 1, 1))
        return String(collapsed[..<idx]).trimmingCharacters(in: .whitespaces) + "…"
    }

    /// Splits a raw option string into a scannable title, optional detail, and `(Recommended)` flag.
    static func parseOption(_ raw: String) -> ParsedDecisionOption {
        var text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        var recommended = false
        let markers = ["(Recommended)", "[Recommended]", "(recommended)", "[recommended]"]
        for marker in markers {
            if let range = text.range(of: marker, options: [.backwards, .caseInsensitive]) {
                let after = text[range.upperBound...].trimmingCharacters(in: .whitespacesAndNewlines)
                if after.isEmpty || after == "." {
                    recommended = true
                    text = String(text[..<range.lowerBound]).trimmingCharacters(in: .whitespacesAndNewlines)
                    break
                }
            }
        }
        // Only split long options into title + detail so concise labels stay on one clean line.
        if text.count > 56 {
            for sep in [" — ", " – ", ": "] {
                if let range = text.range(of: sep) {
                    let head = String(text[..<range.lowerBound]).trimmingCharacters(in: .whitespacesAndNewlines)
                    let tail = String(text[range.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
                    if head.count >= 6, head.count <= 68, !tail.isEmpty {
                        return ParsedDecisionOption(title: head, detail: tail, recommended: recommended)
                    }
                }
            }
        }
        return ParsedDecisionOption(title: text, detail: nil, recommended: recommended)
    }
}

/// Live animation state for one crate currently carried by the workbench gantry claw.
@MainActor
@Observable
final class MissionClawFlight: Identifiable {
    let id = UUID()
    let crate: MissionCrate
    let size: CGSize
    var x: CGFloat
    var y: CGFloat
    /// Distance the claw hangs above the crate (0 while gripping it).
    var reach: CGFloat
    var held = false
    var lifted = false
    var tilt: Double = 0
    var crateVisible = false
    var absorbing = false
    var clawVisible = true

    init(crate: MissionCrate, at source: CGPoint, size: CGSize = MissionClawPlan.crateSize) {
        self.crate = crate
        self.size = size
        self.x = source.x
        self.y = source.y
        self.reach = max(source.y, 0) + CarryingClaw.size + CarryingClaw.grip + 24
    }
}

/// Drives the overhead gantry claw in `MissionWorkbenchView`: lowers to the user's pick, clamps & dents the crate,
/// swings it over to the Captain Bay, pops `DoneSpark`, and updates the bay's status beat.
@MainActor
@Observable
final class MissionClawDispatcher {
    private(set) var flight: MissionClawFlight?
    /// Incremented each time a crate lands in the Captain Bay (triggers `DoneSpark` on `MateBayPill`).
    private(set) var arrivals = 0
    /// Short feedback string shown in the Captain Bay right after a delivery, then cleared.
    private(set) var statusNote: String?
    /// True while a crate is mid-flight toward the Captain Bay.
    var isDelivering: Bool { flight != nil }

    /// Reported by `MateBayPill` in `MissionClawSpace.name`. Ignored by Observation so geometry updates never redraw.
    @ObservationIgnored var mateBayCenter: CGPoint = .zero
    /// Option row centers reported by the active `DecisionCard`, so keyboard 1–4 picks lift from the exact button.
    @ObservationIgnored var optionCenters: [Int: CGPoint] = [:]
    @ObservationIgnored private var flightTask: Task<Void, Never>?
    @ObservationIgnored private var noteTask: Task<Void, Never>?

    /// Dispatches `crate` from `source` (in `MissionClawSpace.name`) to `mateBayCenter`.
    func dispatch(_ crate: MissionCrate, from source: CGPoint?, reduceMotion: Bool? = nil) {
        flightTask?.cancel()
        noteTask?.cancel()

        let skipMotion = reduceMotion ?? NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        let target = mateBayCenter
        guard !skipMotion, let source, source != .zero, target != .zero else {
            flight = nil
            arrivals += 1
            showStatusNote(for: crate)
            return
        }

        let f = MissionClawFlight(crate: crate, at: source)
        flight = f
        statusNote = "Catching \(crate.tag)…"

        flightTask = Task { @MainActor [weak self] in
            defer {
                if self?.flight === f { self?.flight = nil }
            }
            do {
                try await self?.animate(f, to: target)
            } catch {
                // Cancelled mid-flight: clean up silently.
            }
        }
    }

    func cancel() {
        flightTask?.cancel()
        noteTask?.cancel()
        flightTask = nil
        noteTask = nil
        flight = nil
        statusNote = nil
    }

    private func animate(_ f: MissionClawFlight, to target: CGPoint) async throws {
        // 1. Lower open claw from the overhead gantry rail onto the picked option.
        let dropIn = MissionClawPlan.duration(distance: f.reach)
        withAnimation(.easeOut(duration: dropIn)) { f.reach = 0 }
        try await Task.sleep(for: .seconds(dropIn))

        // 2. Clamp onto the crate (dents its top edge via DentedCardShape).
        f.crateVisible = true
        withAnimation(.spring(response: 0.24, dampingFraction: 0.62)) { f.held = true }
        try await Task.sleep(for: .seconds(0.14))

        // 3. Hoist up to clear the split panes.
        let carryY = MissionClawPlan.carryY(from: f.y, to: target.y)
        let hoist = MissionClawPlan.duration(distance: f.y - carryY)
        withAnimation(.easeInOut(duration: hoist)) {
            f.lifted = true
            f.y = carryY
        }
        try await Task.sleep(for: .seconds(hoist * 0.8))

        // 4. Trolley across horizontally to the Captain Bay with pendulum tilt.
        let dx = target.x - f.x
        let slide = MissionClawPlan.duration(distance: dx) + 0.08
        let lean = MissionClawPlan.tilt(dx: dx)
        withAnimation(.easeInOut(duration: slide)) { f.x = target.x }
        withAnimation(.spring(response: 0.34, dampingFraction: 0.68)) { f.tilt = lean }
        try await Task.sleep(for: .seconds(slide * 0.6))
        withAnimation(.spring(response: 0.52, dampingFraction: 0.36)) { f.tilt = 0 }
        try await Task.sleep(for: .seconds(slide * 0.42))

        // 5. Lower into the Captain Bay, release fingers, pop DoneSpark.
        let dropY = target.y + 18
        let lower = MissionClawPlan.duration(distance: dropY - f.y)
        withAnimation(.smooth(duration: lower)) {
            f.y = dropY
            f.lifted = false
        }
        try await Task.sleep(for: .seconds(lower))

        withAnimation(.spring(response: 0.20, dampingFraction: 0.72)) {
            f.held = false
            f.absorbing = true
        }
        arrivals += 1
        showStatusNote(for: f.crate)
        try await Task.sleep(for: .seconds(0.14))

        // 6. Retract the claw up above the top rail.
        let retract = MissionClawPlan.duration(distance: f.y + 60)
        withAnimation(.easeIn(duration: retract)) {
            f.reach = max(f.y, 0) + CarryingClaw.size + CarryingClaw.grip + 40
            f.clawVisible = false
        }
        try await Task.sleep(for: .seconds(retract))
    }

    private func showStatusNote(for crate: MissionCrate) {
        statusNote = switch crate.kind {
        case .decision: "Sent \(crate.tag) to captain"
        case .approval: "Plan approved · sent to captain"
        }
        noteTask?.cancel()
        noteTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(4))
            guard !Task.isCancelled else { return }
            withAnimation(Theme.snappy) { self?.statusNote = nil }
        }
    }
}

/// Overlay mounted over `MissionWorkbenchView` in `MissionClawSpace.name`. Renders the overhead track + flying crate.
struct MissionClawOverlay: View {
    var dispatcher: MissionClawDispatcher

    var body: some View {
        if let f = dispatcher.flight {
            ZStack(alignment: .topLeading) {
                Color.clear
                // Subtle top gantry rail while the crane is active.
                LinearGradient(colors: [.clear, Theme.accent.opacity(0.55), .clear],
                               startPoint: .leading, endPoint: .trailing)
                    .frame(height: 2.5)
                    .frame(maxWidth: .infinity)
                    .transition(.opacity)
                FlyingMissionCrate(flight: f)
            }
            .clipped()
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }
}

private struct FlyingMissionCrate: View {
    var flight: MissionClawFlight

    var body: some View {
        let shape = DentedCardShape(cornerRadius: 8, grip: flight.held ? 1 : 0)
        HStack(spacing: 6) {
            Text(flight.crate.tag)
                .uiFont(size: 10, weight: .bold, design: .monospaced)
                .foregroundStyle(flight.crate.tint)
                .padding(.horizontal, 5).padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: 4).fill(flight.crate.tint.opacity(0.16)))
            Text(flight.crate.summary)
                .uiFont(size: 11, weight: .semibold)
                .foregroundStyle(Theme.text)
                .lineLimit(1)
        }
        .padding(.horizontal, 10)
        .frame(width: flight.size.width, height: flight.size.height, alignment: .leading)
        .background {
            shape.fill(Theme.card)
            DentShade(grip: flight.held ? 1 : 0)
        }
        .overlay { shape.stroke(flight.crate.tint.opacity(0.85), lineWidth: 1.25) }
        .scaleEffect(flight.absorbing ? 0.55 : (flight.lifted ? 1.045 : 1), anchor: .top)
        .opacity(flight.crateVisible && !flight.absorbing ? 1 : 0)
        .overlay(alignment: .top) {
            CarryingClaw(open: flight.held ? CarryingClaw.holding : 1, hoisted: true)
                .offset(y: -flight.reach)
                .opacity(flight.clawVisible ? 1 : 0)
        }
        .rotationEffect(.degrees(flight.tilt), anchor: CarryingClaw.pivot(cardHeight: flight.size.height))
        .shadow(color: .black.opacity(Theme.shadowOpacity(flight.lifted ? 0.5 : 0.25)),
                radius: flight.lifted ? 18 : 6, y: flight.lifted ? 12 : 3)
        .overlay(alignment: .top) {
            HoistCable()
                .offset(y: -flight.reach)
                .opacity(flight.clawVisible ? 1 : 0)
        }
        .position(x: flight.x, y: flight.y)
    }
}

/// The Captain drop-off station in the Workbench header: reports its center to `MissionClawDispatcher` and pops
/// `DoneSpark` whenever the claw lands a crate here.
struct MateBayPill: View {
    var chat: MateChat
    var mission: Mission
    var dispatcher: MissionClawDispatcher

    private var tint: Color {
        if dispatcher.isDelivering { return Theme.accent }
        if dispatcher.statusNote != nil { return Theme.green }
        if !mission.questions.isEmpty || chat.needsInput { return Theme.amber }
        if chat.isActive { return Theme.working }
        return Theme.textFaint
    }

    private var label: String {
        if let note = dispatcher.statusNote { return note }
        if chat.isActive { return chat.isSending ? "Captain · sending" : "Captain · updating blueprint" }
        if !mission.questions.isEmpty { return "Captain · waiting on D\(mission.nextDecisionNumber)" }
        if mission.phase == .approve { return "Captain · ready for approval" }
        return "Captain · ready"
    }

    var body: some View {
        HStack(spacing: 6) {
            if dispatcher.isDelivering || chat.isActive {
                AgentClaw(working: true, color: tint, size: 13)
            } else if dispatcher.statusNote != nil {
                Image(systemName: "checkmark.circle.fill").uiFont(size: 11).foregroundStyle(Theme.green)
            } else if !mission.questions.isEmpty || chat.needsInput {
                PulseDot(color: Theme.amber, size: 6)
            } else {
                Image(systemName: "sailboat.fill").uiFont(size: 10.5).foregroundStyle(Theme.textDim)
            }
            Text(label)
                .uiFont(size: 11, weight: .medium)
                .foregroundStyle(dispatcher.statusNote != nil ? Theme.green : Theme.text)
                .lineLimit(1)
        }
        .padding(.horizontal, 9).padding(.vertical, 4)
        .background(Capsule().fill(tint.opacity(dispatcher.isDelivering || dispatcher.statusNote != nil ? 0.16 : 0.10)))
        .overlay(Capsule().strokeBorder(tint.opacity(0.45), lineWidth: 0.75))
        .keyframeAnimator(initialValue: 0.0, trigger: dispatcher.arrivals) { pill, time in
            pill
                .scaleEffect(1 + (DoneSpark.scale(at: time) - 1) * 0.25)
                .overlay(alignment: .top) { SparkLines(time: time).offset(y: 2) }
        } keyframes: { _ in
            MoveKeyframe(0)
            LinearKeyframe(DoneSpark.duration, duration: DoneSpark.duration)
        }
        .onGeometryChange(for: CGPoint.self) { proxy in
            let frame = proxy.frame(in: .named(MissionClawSpace.name))
            return CGPoint(x: frame.midX, y: frame.midY)
        } action: { center in
            dispatcher.mateBayCenter = center
        }
        .fixedSize()
        .help("Answers you lock are delivered here to the mission's mate")
    }
}
