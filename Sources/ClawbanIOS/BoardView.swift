import SwiftUI

/// The board as kanban columns, scrolling sideways. Tapping a card opens it (CardDetailView), where you can chat
/// with its agent.
struct BoardView: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        VStack(spacing: 0) {
            HeaderBar()
            GeometryReader { geo in
                // Two columns side by side when there's room (a phone in landscape); otherwise one, with the next
                // one peeking in from the right so it's clear the board scrolls sideways. (The Duo's open screen
                // is 466pt wide, about 380pt beside the rail, so it gets one.)
                let available = geo.size.width - 32
                let width = available >= 500 ? (available - 12) / 2 : available * 0.86
                ScrollView(.horizontal) {
                    HStack(alignment: .top, spacing: 12) {
                        ForEach(Column.boardOrder) { column in
                            BoardColumn(column: column, items: store.board.items(in: column))
                                .frame(width: width)
                        }
                    }
                    .scrollTargetLayout()
                    .padding(.horizontal, 16).padding(.top, 14)
                }
                .scrollTargetBehavior(.viewAligned)
                .scrollIndicators(.hidden)
            }
        }
        .background(Theme.background)
    }
}

private struct BoardColumn: View {
    let column: Column
    let items: [WorkItem]

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionHeader(title: column.rawValue, count: items.count, tint: column.tint)
                .padding(.horizontal, 4)
            ScrollView {
                VStack(spacing: 8) {
                    ForEach(items) { CardTile(item: $0) }
                    if items.isEmpty {
                        Text("Nothing here").font(.system(size: 13)).foregroundStyle(Theme.label)
                            .frame(maxWidth: .infinity).padding(.vertical, 18)
                            .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius)
                                .stroke(Theme.border, style: StrokeStyle(lineWidth: 1, dash: [4, 4])))
                    }
                }
            }
            .scrollIndicators(.hidden)
        }
    }
}

private struct CardTile: View {
    @Environment(AppStore.self) private var store
    let item: WorkItem

    var body: some View {
        Button { store.open(item) } label: {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text(item.id).font(.system(size: 11, weight: .semibold, design: .monospaced))
                        .foregroundStyle(Theme.label)
                    Spacer()
                    if let priority = item.priority {
                        Image(systemName: "flag.fill").font(.system(size: 10)).foregroundStyle(Theme.red)
                            .accessibilityLabel(priority)
                    }
                }
                Text(item.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                    .multilineTextAlignment(.leading).lineLimit(3)
                if item.state != nil {
                    Text(item.summary).font(.system(size: 12)).foregroundStyle(Theme.dim)
                        .multilineTextAlignment(.leading).lineLimit(2)
                }
                HStack(spacing: 6) {
                    TintChip(text: item.runtime, systemImage: "terminal", tint: Theme.accent, textColor: Theme.accentText)
                    if let pr = item.pr {
                        TintChip(text: "#\(pr.number)", systemImage: "arrow.triangle.pull", tint: Theme.green)
                    }
                    Spacer(minLength: 0)
                }
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .cardSurface()
            .overlay(alignment: .leading) {
                if item.state == .waiting {
                    RoundedRectangle(cornerRadius: 2).fill(Theme.needsYou).frame(width: 3).padding(.vertical, 12)
                }
            }
        }
        .buttonStyle(.plain)
    }
}
