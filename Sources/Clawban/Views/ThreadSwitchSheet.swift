import SwiftUI

/// "Switch Thread…": link the card to another of its T3 threads (see `ThreadSwitch`), e.g. one still running after
/// the card was linked to a later start. The current thread is kept in the card's past threads, so it can be
/// switched back. Nothing is renamed, settled or messaged in T3.
struct ThreadSwitchSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.dismiss) private var dismiss
    var cardID: UUID
    @State private var listing: T3ThreadListing?
    @State private var picked: String?
    @State private var error: String?
    @State private var switching = false

    private var card: Card? { store.card(cardID) }

    private var rows: [T3ThreadSummary] {
        guard let listing, let card else { return [] }
        return ThreadSwitch.candidates(for: card, threads: listing.threads, data: store.data)
    }

    private var current: T3ThreadSummary? { rows.first { $0.id == picked } ?? rows.first }

    var body: some View {
        SheetChrome(
            title: "Switch Thread",
            systemImage: "arrow.triangle.swap",
            subtitle: card.map { "Pick which T3 thread “\($0.title)” follows. Use this when the work moved to a new thread." }
                ?? "Pick which T3 thread this card follows.",
            cancelTitle: "Cancel",
            cancelShortcut: .cancelAction,
            onCancel: { dismiss() },
            primaryTitle: "Switch",
            primaryDisabled: current == nil || switching,
            primaryShortcut: .defaultAction,
            onPrimary: { if let current { pick(current) } }
        ) {
            VStack(alignment: .leading, spacing: 10) {
                list
                if let error {
                    Label(error, systemImage: "exclamationmark.triangle.fill")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.amberText)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                }
            }
            .padding(16)
        } footerLeading: {
            Text("Its current thread stays in T3 and can be switched back to.")
                .dsFont(.meta)
                .foregroundStyle(Theme.textFaint)
                .lineLimit(2)
        }
        .frame(width: 560, height: 390)
        .task { await load() }
    }

    @ViewBuilder
    private var list: some View {
        let rows = rows
        ScrollView {
            VStack(alignment: .leading, spacing: 2) {
                if listing == nil {
                    HStack(spacing: 6) {
                        Spinner(color: Theme.indigo, size: 10)
                        Text("Loading T3 sessions…").dsFont(.meta).foregroundStyle(Theme.textDim)
                    }
                    .padding(.vertical, 8)
                } else if rows.isEmpty {
                    Text("No other T3 threads for this card.")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                        .padding(.vertical, 8)
                }
                ForEach(rows) { t in rowView(t, highlighted: t.id == current?.id) }
            }
        }
        .frame(maxHeight: .infinity)
    }

    private func rowView(_ t: T3ThreadSummary, highlighted: Bool) -> some View {
        let agent = T3Import.agent(for: t)
        return HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                Text(ThreadTitle.stripped(t.title))
                    .dsFont(.body, weight: highlighted ? .medium : .regular)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    Text(T3Import.key(t.id).prefix(8)).dsFont(.mono)
                    if let started = t.createdAt { Text("started " + started.formatted(.relative(presentation: .named))) }
                    if let updated = t.updatedAt { Text("· updated " + updated.formatted(.relative(presentation: .named))) }
                    if !t.pullRequests.isEmpty { Text("· " + t.pullRequests.map { "#\($0.number)" }.joined(separator: " ")) }
                }
                .dsFont(.meta)
                .foregroundStyle(Theme.textFaint)
                .lineLimit(1)
            }
            Spacer(minLength: 4)
            if agent.isSettled { Chip(text: "Settled") }
            Chip(text: agent.displayState, tint: agent.needsInput ? Theme.amberText : agent.status.isActive ? Theme.blue : nil)
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 6)
        .background(highlighted ? Theme.selectionFill : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.md)
                .strokeBorder(highlighted ? Theme.selectionBorder : .clear, lineWidth: 1)
        )
        .contentShape(Rectangle())
        .gesture(TapGesture(count: 2).onEnded { pick(t) }
            .exclusively(before: TapGesture().onEnded { picked = t.id }))
        .help("Double-click or press Return to switch the card to this thread")
    }

    private func load() async {
        guard T3Client.isInstalled else {
            error = "T3 Code's CLI isn't installed (~/.t3/bin/t3)."
            listing = T3ThreadListing()
            return
        }
        let result = await T3Client.allThreads(projects: T3Client.projects())
        listing = result
        if !result.errors.isEmpty {
            error = "Couldn't list some projects' sessions: " + result.errors.joined(separator: "; ")
        }
    }

    private func pick(_ thread: T3ThreadSummary) {
        switching = true
        Task {
            await agents.switchThread(cardID: cardID, to: thread)
            dismiss()
        }
    }
}
