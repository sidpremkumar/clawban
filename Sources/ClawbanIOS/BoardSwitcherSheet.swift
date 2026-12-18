import SwiftUI

struct BoardSwitcherSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var query = ""

    private func boards(in section: BoardSection) -> [Board] {
        store.boards.filter {
            $0.section == section && (query.isEmpty || $0.name.localizedCaseInsensitiveContains(query))
        }
    }

    var body: some View {
        VStack(spacing: 14) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(Theme.label)
                TextField("", text: $query, prompt: Text("Search boards").foregroundStyle(Theme.label))
                    .foregroundStyle(Theme.text)
            }
            .padding(11)
            .cardSurface()
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    ForEach(BoardSection.allCases, id: \.self) { section in
                        let list = boards(in: section)
                        if !list.isEmpty {
                            VStack(alignment: .leading, spacing: 8) {
                                SectionLabel(section.rawValue)
                                ForEach(list) { board in row(board) }
                            }
                        }
                    }
                }
            }
        }
        .padding(16)
        .background(Theme.sheet)
        .presentationDetents([.large])
    }

    private func row(_ board: Board) -> some View {
        let current = board.id == store.currentBoardID
        return Button {
            store.currentBoardID = board.id
            dismiss()
        } label: {
            HStack(spacing: 12) {
                RoundedRectangle(cornerRadius: 8).fill(board.color).frame(width: 32, height: 32)
                Text(board.name).font(.system(size: 15, weight: .semibold)).foregroundStyle(Theme.text)
                Spacer()
                if board.waitingCount > 0 {
                    TintChip(text: "\(board.waitingCount) waiting", tint: Theme.needsYou)
                }
                if board.workingCount > 0 {
                    TintChip(text: "\(board.workingCount) working", tint: Theme.working, textColor: Theme.workingText)
                }
                if current { Image(systemName: "checkmark").foregroundStyle(Theme.accentText) }
            }
            .padding(11)
            .cardSurface(current ? Theme.cardSelected : Theme.card)
        }
    }
}

struct SettingsSheet: View {
    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: "gearshape").font(.system(size: 34)).foregroundStyle(Theme.dim)
            Text("Settings").font(.system(size: 17, weight: .semibold)).foregroundStyle(Theme.text)
            Text("Sync, notifications and the Mac connection will live here.")
                .font(.system(size: 14)).foregroundStyle(Theme.dim).multilineTextAlignment(.center)
        }
        .padding(32)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.sheet)
        .presentationDetents([.medium])
    }
}
