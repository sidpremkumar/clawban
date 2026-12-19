import SwiftUI

/// Everything waiting on you on this board, each one actionable in place: the captain's planning decisions, agents'
/// questions, and PRs to review. Each item says which mission it belongs to.
struct InboxView: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        VStack(spacing: 0) {
            HeaderBar()
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    SectionHeader(title: "Needs you", count: store.inbox.count, tint: Theme.needsYou)
                    if store.inbox.isEmpty { AllClear() }
                    ForEach(store.inbox) { item in
                        switch item {
                        case .card(let card): InboxCard(item: card)
                        case .decision(let mission, let question): DecisionCard(mission: mission, question: question)
                        }
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 14)
            }
        }
        .background(Theme.background)
    }
}

/// Board name (tap to switch boards) and settings. Without the side rail it also carries the
/// Captain / Inbox / Board picker.
struct HeaderBar: View {
    @Environment(AppStore.self) private var store
    @Environment(\.hasSideRail) private var hasSideRail

    var body: some View {
        VStack(spacing: 10) {
            HStack(spacing: 10) {
                Button { store.showSwitcher = true } label: {
                    HStack(spacing: 9) {
                        RoundedRectangle(cornerRadius: 7).fill(store.board.color).frame(width: 24, height: 24)
                        Text(store.board.name).font(.system(size: 22, weight: .bold)).foregroundStyle(Theme.text)
                        Image(systemName: "chevron.down").font(.system(size: 12, weight: .bold)).foregroundStyle(Theme.dim)
                    }
                }
                .accessibilityLabel("Switch board, current board \(store.board.name)")
                Spacer()
                if !hasSideRail {
                    Button { store.showSettings = true } label: {
                        Image(systemName: "gearshape").font(.system(size: 17)).foregroundStyle(Theme.dim)
                            .frame(width: 34, height: 34)
                    }
                    .accessibilityLabel("Settings")
                }
            }
            if !hasSideRail {
                Picker("View", selection: Binding(get: { store.screen }, set: { store.go($0) })) {
                    Text("Captain").tag(Screen.mate)
                    Text(store.inbox.isEmpty ? "Inbox" : "Inbox \(store.inbox.count)").tag(Screen.inbox)
                    Text("Board").tag(Screen.board)
                }
                .pickerStyle(.segmented)
            }
        }
        .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 10)
        .background(Theme.bar)
    }
}

/// "NEEDS YOU  3" with a coloured dot.
struct SectionHeader: View {
    let title: String
    let count: Int
    let tint: Color

    var body: some View {
        HStack(spacing: 7) {
            Circle().fill(tint).frame(width: 8, height: 8)
            SectionLabel(title)
            Text("\(count)").font(.system(size: 11, weight: .bold)).foregroundStyle(Theme.label)
            Spacer()
        }
    }
}

private struct AllClear: View {
    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "checkmark.circle.fill").font(.system(size: 22)).foregroundStyle(Theme.green)
            VStack(alignment: .leading, spacing: 2) {
                Text("All clear").font(.system(size: 15, weight: .semibold)).foregroundStyle(Theme.text)
                Text("Nothing is waiting on you on this board.").font(.system(size: 13)).foregroundStyle(Theme.dim)
            }
            Spacer()
        }
        .padding(14)
        .cardSurface()
    }
}

/// "QUESTION · Review before merge · CLW-212" — what kind of item, and where it comes from.
private struct ItemKicker: View {
    let kind: String
    let tint: Color
    let detail: String

    var body: some View {
        HStack(spacing: 6) {
            Text(kind).font(.system(size: 10, weight: .heavy)).tracking(0.8).foregroundStyle(tint)
            Text("· \(detail)").font(.system(size: 11, weight: .medium)).foregroundStyle(Theme.label).lineLimit(1)
            Spacer()
            Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(Theme.label)
        }
    }
}

/// The captain needs a decision for a mission it's planning. Tap an option to decide.
struct DecisionCard: View {
    @Environment(AppStore.self) private var store
    let mission: Mission
    let question: AgentQuestion
    var showsMission = true

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Button { store.openThread(.mission(mission.id)) } label: {
                VStack(alignment: .leading, spacing: 5) {
                    ItemKicker(kind: "DECISION", tint: Theme.needsYou,
                               detail: showsMission ? "\(mission.title) · planning" : "the captain is planning")
                    Text(question.prompt).font(.system(size: 16, weight: .semibold)).foregroundStyle(Theme.text)
                        .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            AnswerButtons(options: question.options) { store.decide(mission.id, with: $0) }
        }
        .padding(14)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: Theme.cardRadius))
        .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius).stroke(Theme.needsYou.opacity(0.35), lineWidth: 0.75))
        .transition(.asymmetric(insertion: .opacity, removal: .move(edge: .leading).combined(with: .opacity)))
    }
}

/// A card waiting on you, with its action inline: tap an answer to send it, or approve a review.
/// Tapping the title opens the card (chat with the agent, PR details).
struct InboxCard: View {
    @Environment(AppStore.self) private var store
    let item: WorkItem
    var showsMission = true

    private var detail: String {
        let mission = showsMission ? store.mission(forCard: item.id).map { "\($0.title) · " } ?? "" : ""
        return "\(mission)\(item.id)"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Button { store.open(item) } label: {
                VStack(alignment: .leading, spacing: 5) {
                    ItemKicker(kind: item.column == .needsYou ? "QUESTION" : "REVIEW",
                               tint: item.column == .needsYou ? Theme.needsYou : Theme.accentText, detail: detail)
                    Text(item.title).font(.system(size: 16, weight: .semibold)).foregroundStyle(Theme.text)
                        .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if let question = item.question {
                Text(question.prompt).font(.system(size: 14)).foregroundStyle(Theme.dim)
                    .fixedSize(horizontal: false, vertical: true)
                AnswerButtons(options: question.options) { store.answer(item.id, with: $0) }
            } else if item.column == .review {
                Text(item.summary).font(.system(size: 14)).foregroundStyle(Theme.dim)
                    .fixedSize(horizontal: false, vertical: true)
                if let pr = item.pr { PRLine(pr: pr) }
                HStack(spacing: 8) {
                    Button { store.approve(item.id) } label: {
                        Label("Approve & merge", systemImage: "checkmark")
                            .font(.system(size: 14, weight: .bold)).foregroundStyle(.black)
                            .frame(maxWidth: .infinity).padding(.vertical, 11)
                            .background(Theme.green, in: RoundedRectangle(cornerRadius: 11))
                    }
                    Button { store.open(item) } label: {
                        Text("Look first").font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                            .padding(.horizontal, 16).padding(.vertical, 11)
                            .cardSurface(Theme.cardSelected, radius: 11)
                    }
                }
                .buttonStyle(.plain)
            }
        }
        .padding(14)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: Theme.cardRadius))
        .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius)
            .stroke((item.column == .needsYou ? Theme.needsYou : Theme.accent).opacity(0.35), lineWidth: 0.75))
        .transition(.asymmetric(insertion: .opacity, removal: .move(edge: .leading).combined(with: .opacity)))
    }
}

/// Options as buttons: one tap picks it.
struct AnswerButtons: View {
    let options: [String]
    let onPick: (String) -> Void

    var body: some View {
        VStack(spacing: 8) {
            ForEach(options, id: \.self) { option in
                Button { onPick(option) } label: {
                    HStack(spacing: 10) {
                        Text(option).font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                            .multilineTextAlignment(.leading)
                        Spacer(minLength: 8)
                        Image(systemName: "arrow.up.circle.fill").font(.system(size: 18))
                            .foregroundStyle(Theme.needsYou)
                    }
                    .padding(.horizontal, 13).padding(.vertical, 11)
                    .background(Theme.needsYou.opacity(0.10), in: RoundedRectangle(cornerRadius: 11))
                    .overlay(RoundedRectangle(cornerRadius: 11).stroke(Theme.needsYou.opacity(0.30), lineWidth: 0.5))
                }
                .buttonStyle(.plain)
                .accessibilityHint("Sends this answer")
            }
        }
    }
}

/// "#170 · checks pass · +214 −38"
struct PRLine: View {
    let pr: PullRequest

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "arrow.triangle.pull").font(.system(size: 11, weight: .semibold))
            Text("#\(pr.number)").fontWeight(.semibold)
            Text("·")
            Image(systemName: pr.checksPass ? "checkmark.circle.fill" : "xmark.circle.fill")
                .foregroundStyle(pr.checksPass ? Theme.green : Theme.red)
            Text(pr.checksPass ? "checks pass" : "checks failing")
            Text("·")
            Text("+\(pr.additions) −\(pr.deletions)").font(.system(size: 12, design: .monospaced))
        }
        .font(.system(size: 12))
        .foregroundStyle(Theme.dim)
    }
}
