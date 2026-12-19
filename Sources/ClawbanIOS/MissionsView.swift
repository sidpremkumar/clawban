import SwiftUI

/// Home: what's being built on this board and where each piece stands.
/// - The mate's latest word (tap for the board chat).
/// - One card per mission: phase, progress through its stages, and what it's waiting on.
/// - Work that isn't part of a mission, as one line into the Board.
struct MissionsView: View {
    @Environment(AppStore.self) private var store
    @State private var draft = ""

    private var active: [Mission] { store.boardMissions.filter { $0.phase != .done } }

    var body: some View {
        VStack(spacing: 0) {
            HeaderBar()
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    MateSummary()
                    VStack(alignment: .leading, spacing: 10) {
                        SectionHeader(title: "Missions", count: active.count, tint: Theme.working)
                        if active.isEmpty {
                            EmptyMissions()
                        }
                        ForEach(active) { MissionCard(mission: $0) }
                    }
                    if !store.looseCards.filter({ $0.state != nil }).isEmpty { LooseWork() }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 14)
            }
            ComposerBar(placeholder: "Ask the mate… or start a mission", text: $draft) { text in
                store.send(text)
                draft = ""
                store.push(.boardChat)
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
        }
        .background(Theme.background)
    }
}

/// The mate's newest message on this board, as a one-tap way into the board chat.
private struct MateSummary: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        Button { store.push(.boardChat) } label: {
            HStack(alignment: .top, spacing: 12) {
                MateAvatar()
                VStack(alignment: .leading, spacing: 4) {
                    Text("Mate").font(.system(size: 12, weight: .bold)).foregroundStyle(Theme.label)
                    Text(store.chat.last(where: { !$0.fromUser })?.text ?? "Ask me anything about this board.")
                        .font(.system(size: 14)).foregroundStyle(Theme.text)
                        .multilineTextAlignment(.leading).lineLimit(3)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(Theme.label)
            }
            .padding(14)
            .cardSurface()
        }
        .buttonStyle(.plain)
    }
}

struct MateAvatar: View {
    var size: CGFloat = 30

    var body: some View {
        Image(systemName: "sparkles").font(.system(size: size * 0.45, weight: .semibold))
            .foregroundStyle(Theme.accentText)
            .frame(width: size, height: size)
            .background(Theme.accent.opacity(0.15), in: Circle())
    }
}

/// A mission at a glance: phase and stage, title, a progress bar made of its cards, and what it needs from you.
struct MissionCard: View {
    @Environment(AppStore.self) private var store
    let mission: Mission

    var body: some View {
        let cards = store.cards(of: mission)
        let waiting = store.waitingCount(of: mission)
        Button { store.open(mission) } label: {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    PhasePill(mission: mission, cards: cards)
                    Spacer()
                    Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(Theme.label)
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(mission.title).font(.system(size: 18, weight: .bold)).foregroundStyle(Theme.text)
                    Text(mission.goal).font(.system(size: 13)).foregroundStyle(Theme.dim)
                        .multilineTextAlignment(.leading)
                }
                if !cards.isEmpty { StageBar(cards: cards) }
                HStack(spacing: 8) {
                    if waiting > 0 {
                        Circle().fill(Theme.needsYou).frame(width: 7, height: 7)
                        Text(waiting == 1 ? "1 thing needs you" : "\(waiting) things need you")
                            .font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.needsYou)
                    } else {
                        Circle().fill(Theme.green).frame(width: 7, height: 7)
                        Text("Running on its own").font(.system(size: 13, weight: .medium)).foregroundStyle(Theme.dim)
                    }
                    Spacer()
                }
            }
            .padding(14)
            .background(Theme.card, in: RoundedRectangle(cornerRadius: Theme.cardRadius))
            .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius)
                .stroke(waiting > 0 ? Theme.needsYou.opacity(0.4) : Theme.border, lineWidth: waiting > 0 ? 0.75 : 0.5))
        }
        .buttonStyle(.plain)
    }
}

/// "BUILD · stage 2 of 4" or "PLAN".
struct PhasePill: View {
    let mission: Mission
    let cards: [WorkItem]

    var body: some View {
        let done = cards.filter { $0.column == .done }.count
        HStack(spacing: 5) {
            Text(mission.phase.rawValue.uppercased()).font(.system(size: 10, weight: .heavy)).tracking(0.8)
            if mission.phase == .build, !cards.isEmpty {
                Text("· stage \(min(done + 1, cards.count)) of \(cards.count)").font(.system(size: 11, weight: .semibold))
            }
        }
        .foregroundStyle(mission.phase.tint)
        .padding(.horizontal, 8).padding(.vertical, 4)
        .background(mission.phase.tint.opacity(0.13), in: Capsule())
    }
}

/// One segment per stage (card), coloured by where it is: done, review, needs you, working, not started.
struct StageBar: View {
    let cards: [WorkItem]

    var body: some View {
        let done = cards.filter { $0.column == .done }.count
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 4) {
                ForEach(cards) { card in
                    Capsule().fill(card.column == .backlog ? Theme.border : card.column.tint)
                        .frame(height: 6)
                }
            }
            Text("\(done) of \(cards.count) stages done").font(.system(size: 11, weight: .medium))
                .foregroundStyle(Theme.label)
        }
    }
}

private struct EmptyMissions: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("No missions on this board").font(.system(size: 15, weight: .semibold)).foregroundStyle(Theme.text)
            Text("Tell the mate what you want built. Big jobs become a mission: a plan you approve, then agents build it stage by stage.")
                .font(.system(size: 13)).foregroundStyle(Theme.dim)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .cardSurface()
    }
}

/// Cards that aren't part of a mission, as one row into the Board.
private struct LooseWork: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let active = store.looseCards.filter { $0.state != nil }
        let waiting = active.filter { $0.state == .waiting }.count
        VStack(alignment: .leading, spacing: 10) {
            SectionLabel("Other work")
            Button { store.go(.board) } label: {
                HStack(spacing: 12) {
                    Image(systemName: "rectangle.split.3x1").font(.system(size: 16)).foregroundStyle(Theme.dim)
                        .frame(width: 36, height: 36)
                        .background(Theme.cardSelected, in: RoundedRectangle(cornerRadius: 9))
                    VStack(alignment: .leading, spacing: 2) {
                        Text("\(active.count) \(active.count == 1 ? "card" : "cards") outside a mission")
                            .font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                        Text(waiting > 0 ? "\(waiting) waiting on you · see the board" : "See the board")
                            .font(.system(size: 12)).foregroundStyle(waiting > 0 ? Theme.needsYou : Theme.dim)
                    }
                    Spacer()
                    Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(Theme.label)
                }
                .padding(12)
                .cardSurface()
            }
            .buttonStyle(.plain)
        }
    }
}
