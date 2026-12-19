import SwiftUI

/// The board as kanban columns, scrolling sideways. Tapping a card opens it (CardDetailView), where you can chat
/// with its agent.
struct BoardView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.hasSideRail) private var hasSideRail

    var body: some View {
        VStack(spacing: 0) {
            HeaderBar()
            ScrollView(.horizontal) {
                HStack(alignment: .top, spacing: 12) {
                    ForEach(Column.allCases) { column in
                        BoardColumn(column: column, items: store.board.items(in: column))
                            .frame(width: 252)
                    }
                }
                .padding(16)
            }
            .scrollIndicators(.hidden)
        }
        .background(Theme.background)
    }
}

private struct BoardColumn: View {
    let column: Column
    let items: [WorkItem]

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 7) {
                Circle().fill(column.tint).frame(width: 8, height: 8)
                SectionLabel(column.rawValue)
                Text("\(items.count)").font(.system(size: 11, weight: .bold)).foregroundStyle(Theme.label)
                Spacer()
            }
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
