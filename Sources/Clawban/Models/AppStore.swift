import Foundation
import Observation

/// Single source of truth. Every mutation goes through here so it is saved and,
/// for Linear boards, marked dirty for the next push.
@MainActor
@Observable
final class AppStore {
    private(set) var data: AppData
    var selectedBoardID: UUID?
    var selectedCardID: UUID?
    /// Whether the board's master chat panel is open (not persisted).
    var masterPanelOpen = false

    @ObservationIgnored private let fileURL: URL
    @ObservationIgnored private var saveTask: Task<Void, Never>?
    /// Called after a local edit to a Linear-backed card, so the sync engine can push soon.
    @ObservationIgnored var onLocalLinearChange: (() -> Void)?

    init(fileURL: URL? = nil) {
        let url = fileURL ?? AppStore.defaultFileURL()
        self.fileURL = url
        if let raw = try? Data(contentsOf: url) {
            if let decoded = try? AppStore.decoder.decode(AppData.self, from: raw) {
                data = decoded
            } else {
                // Never overwrite data we couldn't read: keep a copy next to it.
                let backup = url.deletingPathExtension()
                    .appendingPathExtension("unreadable-\(Int(Date.now.timeIntervalSince1970)).json")
                try? FileManager.default.copyItem(at: url, to: backup)
                data = AppData()
            }
        } else {
            data = AppData()
        }
        if data.boards.isEmpty { seed() }
        selectedBoardID = data.boards.sorted { $0.sortOrder < $1.sortOrder }.first?.id
    }

    static func defaultFileURL() -> URL {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Clawban", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let url = dir.appendingPathComponent("store.json")
        migrateLegacyStore(to: url)
        return url
    }

    /// The app used to be called Clawverview. Copy (never move) its store over on first launch as Clawban.
    private static func migrateLegacyStore(to url: URL) {
        let fm = FileManager.default
        guard !fm.fileExists(atPath: url.path) else { return }
        let legacy = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Clawverview", isDirectory: true)
            .appendingPathComponent("store.json")
        guard fm.fileExists(atPath: legacy.path) else { return }
        try? fm.copyItem(at: legacy, to: url)
    }

    static let encoder: JSONEncoder = {
        let e = JSONEncoder()
        e.dateEncodingStrategy = .iso8601
        e.outputFormatting = [.prettyPrinted, .sortedKeys]
        return e
    }()

    static let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.dateDecodingStrategy = .iso8601
        return d
    }()

    private func seed() {
        let chores = Board(name: "Chores", symbol: "house", columns: Board.personalColumns(), sortOrder: 0)
        data.boards = [chores]
        let todo = chores.columns[0].id
        data.cards = [
            Card(boardID: chores.id, columnID: todo, title: "Drag me to Doing", sortOrder: 0),
            Card(boardID: chores.id, columnID: todo, title: "Make a Linear board from the + button",
                 notes: "Add your Linear API key in Settings (⌘,) first.", sortOrder: 1),
        ]
        save()
    }

    // MARK: Persistence

    func save() {
        saveTask?.cancel()
        let snapshot = data
        let url = fileURL
        saveTask = Task.detached(priority: .utility) {
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            if let raw = try? AppStore.encoder.encode(snapshot) {
                try? raw.write(to: url, options: .atomic)
            }
        }
    }

    func saveNow() {
        saveTask?.cancel()
        if let raw = try? AppStore.encoder.encode(data) {
            try? raw.write(to: fileURL, options: .atomic)
        }
    }

    // MARK: Queries

    var boards: [Board] { data.boards.sorted { $0.sortOrder < $1.sortOrder } }

    func board(_ id: UUID?) -> Board? {
        guard let id else { return nil }
        return data.boards.first { $0.id == id }
    }

    func card(_ id: UUID?) -> Card? {
        guard let id else { return nil }
        return data.cards.first { $0.id == id }
    }

    func cards(in boardID: UUID, column columnID: UUID) -> [Card] {
        data.cards
            .filter { $0.boardID == boardID && $0.columnID == columnID && !$0.pendingArchive }
            .sorted { $0.sortOrder < $1.sortOrder }
    }

    func cards(in boardID: UUID) -> [Card] {
        data.cards.filter { $0.boardID == boardID && !$0.pendingArchive }
    }

    var cardsWithAgents: [Card] {
        data.cards.filter { $0.agent != nil && !$0.pendingArchive }
    }

    var cardsNeedingInput: [Card] {
        cardsWithAgents.filter { $0.agent?.needsInput == true }
    }

    // MARK: Boards

    @discardableResult
    func addBoard(_ board: Board) -> Board {
        var b = board
        b.sortOrder = (data.boards.map(\.sortOrder).max() ?? -1) + 1
        data.boards.append(b)
        selectedBoardID = b.id
        save()
        return b
    }

    func updateBoard(_ board: Board) {
        guard let i = data.boards.firstIndex(where: { $0.id == board.id }) else { return }
        data.boards[i] = board
        save()
    }

    func setMaster(_ master: MasterLink?, for boardID: UUID) {
        guard let i = data.boards.firstIndex(where: { $0.id == boardID }) else { return }
        data.boards[i].master = master
        save()
    }

    func deleteBoard(_ id: UUID) {
        data.boards.removeAll { $0.id == id }
        data.cards.removeAll { $0.boardID == id }
        if selectedBoardID == id { selectedBoardID = boards.first?.id }
        save()
    }

    func moveBoards(from source: IndexSet, to destination: Int) {
        var ordered = boards
        ordered.move(fromOffsets: source, toOffset: destination)
        for (i, b) in ordered.enumerated() {
            if let j = data.boards.firstIndex(where: { $0.id == b.id }) { data.boards[j].sortOrder = Double(i) }
        }
        save()
    }

    // MARK: Cards

    @discardableResult
    func addCard(title: String, boardID: UUID, columnID: UUID, notes: String = "", priority: Priority = .none) -> Card? {
        guard let board = board(boardID) else { return nil }
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let maxOrder = cards(in: boardID, column: columnID).map(\.sortOrder).max() ?? -1
        let card = Card(boardID: boardID, columnID: columnID, title: trimmed, notes: notes,
                        priority: priority, sortOrder: maxOrder + 1, dirty: board.isLinear)
        data.cards.append(card)
        touched(board)
        return card
    }

    /// Replace a card with an edited copy (from the detail view).
    func updateCard(_ card: Card) {
        guard let i = data.cards.firstIndex(where: { $0.id == card.id }) else { return }
        let old = data.cards[i]
        var c = card
        let contentChanged = old.title != c.title || old.notes != c.notes || old.priority != c.priority
            || old.dueDate != c.dueDate || old.columnID != c.columnID
        if contentChanged {
            c.updatedAt = .now
            if board(c.boardID)?.isLinear == true { c.dirty = true }
        }
        data.cards[i] = c
        if contentChanged, let b = board(c.boardID) { touched(b) } else { save() }
    }

    /// Move a card to a column, placing it before `beforeCardID` (or at the end).
    func moveCard(_ cardID: UUID, toColumn columnID: UUID, before beforeCardID: UUID? = nil) {
        guard let i = data.cards.firstIndex(where: { $0.id == cardID }) else { return }
        let boardID = data.cards[i].boardID
        var siblings = cards(in: boardID, column: columnID).filter { $0.id != cardID }
        let insertAt = beforeCardID.flatMap { id in siblings.firstIndex { $0.id == id } } ?? siblings.count
        siblings.insert(data.cards[i], at: insertAt)
        for (n, s) in siblings.enumerated() {
            if let j = data.cards.firstIndex(where: { $0.id == s.id }) { data.cards[j].sortOrder = Double(n) }
        }
        if data.cards[i].columnID != columnID {
            data.cards[i].columnID = columnID
            data.cards[i].updatedAt = .now
            if board(boardID)?.isLinear == true { data.cards[i].dirty = true }
            if let b = board(boardID) { touched(b) }
        } else {
            save()
        }
    }

    func moveCard(_ cardID: UUID, toRole role: ColumnRole) {
        guard let c = card(cardID), let b = board(c.boardID), let col = b.column(for: role),
              col.id != c.columnID else { return }
        moveCard(cardID, toColumn: col.id)
    }

    func deleteCard(_ id: UUID) {
        guard let i = data.cards.firstIndex(where: { $0.id == id }) else { return }
        if data.cards[i].linear != nil {
            // Keep a tombstone until the sync engine archives the issue in Linear.
            data.cards[i].pendingArchive = true
            onLocalLinearChange?()
        } else {
            data.cards.remove(at: i)
        }
        if selectedCardID == id { selectedCardID = nil }
        save()
    }

    func setAgent(_ agent: CardAgent?, for cardID: UUID) {
        guard let i = data.cards.firstIndex(where: { $0.id == cardID }) else { return }
        data.cards[i].agent = agent
        save()
    }

    private func touched(_ board: Board) {
        save()
        if board.isLinear { onLocalLinearChange?() }
    }

    // MARK: Sync engine access (no dirty marking)

    func syncMutate(_ body: (inout AppData) -> Void) {
        body(&data)
        save()
    }
}
