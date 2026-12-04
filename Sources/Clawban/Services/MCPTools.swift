import Foundation

/// What a tool call returns: MCP-style text plus, for tests, the structured value behind it.
struct ToolResult {
    var text: String
    var isError = false
    var data: Any?

    /// MCP `CallToolResult` shape.
    var mcpJSON: [String: Any] {
        var r: [String: Any] = ["content": [["type": "text", "text": text]]]
        if isError { r["isError"] = true }
        return r
    }
}

struct ToolError: LocalizedError {
    var message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

/// Context the bridge passes along with a call.
struct ToolContext {
    /// The T3 thread the calling agent runs in (from `T3CODE_THREAD_ID`), if known.
    var t3ThreadID: String?

    init(t3ThreadID: String? = nil) { self.t3ThreadID = t3ThreadID }

    init(json: [String: Any]?) {
        let id = (json?["t3ThreadId"] as? String)?.trimmingCharacters(in: .whitespaces)
        t3ThreadID = (id?.isEmpty ?? true) ? nil : id
    }
}

/// The Clawban MCP tools: definitions and handling in one place, independent of the HTTP server,
/// so they can be tested against a temporary store.
@MainActor
final class ToolRouter {
    let store: AppStore
    let linear: LinearSync?
    let agents: AgentMonitor?
    var t3Projects: () -> [T3Project] = { T3Client.projects() }
    var opener: (DeepLink) -> Bool

    init(store: AppStore, linear: LinearSync?, agents: AgentMonitor?) {
        self.store = store
        self.linear = linear
        self.agents = agents
        self.opener = { Navigator.open($0, store: store) }
    }

    // MARK: Dispatch

    func call(name: String, arguments: [String: Any], context: ToolContext = ToolContext()) async -> ToolResult {
        do {
            switch name {
            case "clawban_list_boards": return listBoards()
            case "clawban_get_board": return try getBoard(arguments)
            case "clawban_list_linear_teams": return try await listLinearTeams()
            case "clawban_list_linear_projects": return try await listLinearProjects(arguments)
            case "clawban_list_t3_projects": return listT3Projects()
            case "clawban_create_board": return try await createBoard(arguments, context: context)
            case "clawban_add_cards": return try addCards(arguments)
            case "clawban_update_card": return try updateCard(arguments)
            case "clawban_start_agent": return try await startAgent(arguments)
            case "clawban_board_status": return try boardStatus(arguments)
            case "clawban_set_master": return try setMaster(arguments, context: context)
            case "clawban_open": return try open(arguments)
            case "clawban_delete_board": return try deleteBoard(arguments)
            default:
                throw ToolError("Unknown tool \"\(name)\". Call tools/list to see the clawban_* tools.")
            }
        } catch {
            return ToolResult(text: error.localizedDescription, isError: true)
        }
    }

    // MARK: Definitions

    static var tools: [[String: Any]] {
        let boardArg = str("Board id (UUID), clawban://board/<id> link, or the board's name (case-insensitive).")
        let cardArg = str("Card id (UUID), Linear identifier like ENG-12, or the card's exact title.")
        let priority = enumStr(["urgent", "high", "medium", "low", "none"], "Priority.")
        let column = str("Column name, or a role: backlog, todo, inProgress, review, done.")
        let due = str("Due date as yyyy-mm-dd. An empty string clears it.")
        return [
            tool("clawban_list_boards",
                 "List every Clawban board: id, name, kind (personal or linear), linked Linear team/project, linked T3 "
                 + "project, master thread, card counts per column, and a clawban:// deep link.",
                 [:]),
            tool("clawban_get_board",
                 "Get one board in full: its columns with their cards (id, title, Linear identifier, priority, column, "
                 + "agent status, PRs), the master thread, and deep links.",
                 ["board": boardArg], required: ["board"]),
            tool("clawban_list_linear_teams",
                 "List the Linear teams the user's API key can see (id, key, name). Needs the Linear key in Clawban's Settings.",
                 [:]),
            tool("clawban_list_linear_projects",
                 "List the projects of a Linear team (id, name, state).",
                 ["team": str("Team id, key (e.g. ENG) or name.")], required: ["team"]),
            tool("clawban_list_t3_projects",
                 "List T3 Code projects (repos) that boards can be linked to, so agents can be started on cards.",
                 [:]),
            tool("clawban_create_board",
                 "Create a Clawban board. kind \"personal\" stays on this Mac; kind \"linear\" mirrors a Linear team, "
                 + "optionally limited to one project (existing via linear_project_id, or a new one via "
                 + "create_linear_project). Link a T3 project so agents can be started on cards. By default the calling "
                 + "T3 thread becomes the board's master. Returns the board id and an Open in Clawban link.",
                 [
                    "name": str("Board name."),
                    "kind": enumStr(["personal", "linear"], "personal (local) or linear (two-way synced with Linear)."),
                    "linear_team": str("For kind linear: team id, key or name."),
                    "linear_project_id": str("For kind linear: limit the board to this existing Linear project."),
                    "create_linear_project": obj(["name": str("Project name."), "description": str("Project description.")],
                                                 required: ["name"],
                                                 "For kind linear: create a new Linear project in the team and limit the board to it."),
                    "t3_project": str("T3 Code project id or repo path (see clawban_list_t3_projects)."),
                    "base_branch": str("Branch agent worktrees are cut from. Default main."),
                    "make_me_master": ["type": "boolean", "description": "Make the calling T3 thread the board's master. Default true."],
                    "master_thread_id": str("T3 thread id to use as master, if not the calling thread."),
                 ], required: ["name", "kind"]),
            tool("clawban_add_cards",
                 "Add up to 50 cards to a board. On Linear boards each card becomes a Linear issue on the next sync "
                 + "(a few seconds). Cards go to the To Do column unless a column is given.",
                 [
                    "board": boardArg,
                    "cards": ["type": "array", "maxItems": 50, "description": "Cards to add.",
                              "items": obj([
                                "title": str("Card title."),
                                "notes": str("Description (markdown). Include what, why and acceptance criteria."),
                                "priority": priority,
                                "column": column,
                                "labels": ["type": "array", "items": ["type": "string"], "description": "Labels (local only)."],
                                "due_date": due,
                              ], required: ["title"], nil)],
                 ], required: ["board", "cards"]),
            tool("clawban_update_card",
                 "Edit a card: title, notes, priority, due date, labels, or move it to another column. Only the fields "
                 + "given change.",
                 [
                    "card": cardArg,
                    "board": str("Optional board (id or name) to narrow the card lookup."),
                    "title": str("New title."),
                    "notes": str("New notes (replaces the old ones)."),
                    "priority": priority,
                    "column": column,
                    "due_date": due,
                    "labels": ["type": "array", "items": ["type": "string"], "description": "Replace the labels."],
                 ], required: ["card"]),
            tool("clawban_start_agent",
                 "Start a T3 Code agent on a card: a new thread in its own git worktree, with the card's title and notes "
                 + "as the prompt. The card then tracks the thread's status and PRs. The board must be linked to a T3 project.",
                 ["card": cardArg, "board": str("Optional board to narrow the card lookup."),
                  "instructions": str("Extra instructions appended to the prompt.")],
                 required: ["card"]),
            tool("clawban_board_status",
                 "Compact progress report for a board: cards per column, running agents, agents waiting on the user, "
                 + "open and merged PRs, failed agents, blocked and overdue cards. The master's main tool.",
                 ["board": boardArg], required: ["board"]),
            tool("clawban_set_master",
                 "Set (or clear) the T3 thread that coordinates a board. Without thread_id, the calling thread is used.",
                 ["board": boardArg, "thread_id": str("T3 thread id. Omit to use the calling thread."),
                  "clear": ["type": "boolean", "description": "Remove the board's master instead."]],
                 required: ["board"]),
            tool("clawban_open",
                 "Bring the Clawban app to the front on a board or card. Returns the deep link.",
                 ["board": boardArg, "card": cardArg]),
            tool("clawban_delete_board",
                 "Delete a personal board and its cards from Clawban. Only for boards the user asked to delete. "
                 + "Linear boards can't be deleted here (the user can remove them in the app). confirm_name must "
                 + "repeat the board's exact name.",
                 ["board": boardArg, "confirm_name": str("The board's exact name, as a safety check.")],
                 required: ["board", "confirm_name"]),
        ]
    }

    private static func tool(_ name: String, _ description: String, _ props: [String: Any],
                             required: [String] = []) -> [String: Any] {
        ["name": name, "description": description, "inputSchema": obj(props, required: required, nil)]
    }

    private static func obj(_ props: [String: Any], required: [String], _ description: String?) -> [String: Any] {
        var o: [String: Any] = ["type": "object", "properties": props]
        if !required.isEmpty { o["required"] = required }
        if let description { o["description"] = description }
        return o
    }

    private static func str(_ description: String) -> [String: Any] { ["type": "string", "description": description] }

    private static func enumStr(_ values: [String], _ description: String) -> [String: Any] {
        ["type": "string", "enum": values, "description": description]
    }

    // MARK: Lookup

    func resolveBoard(_ value: Any?) throws -> Board {
        guard let raw = (value as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else {
            throw ToolError("Missing `board`. Pass a board id or name (see clawban_list_boards).")
        }
        if let url = URL(string: raw), let link = DeepLink(url: url) {
            switch link {
            case .board(let id), .master(let id): if let b = store.board(id) { return b }
            case .card(let id): if let c = store.card(id), let b = store.board(c.boardID) { return b }
            }
        }
        if let id = UUID(uuidString: raw), let b = store.board(id) { return b }
        let boards = store.boards
        let exact = boards.filter { $0.name.compare(raw, options: [.caseInsensitive, .diacriticInsensitive]) == .orderedSame }
        if exact.count == 1 { return exact[0] }
        if exact.count > 1 { throw ToolError("Several boards are named \"\(raw)\". Use the board id: \(exact.map(\.id.uuidString).joined(separator: ", "))") }
        let partial = boards.filter { $0.name.localizedCaseInsensitiveContains(raw) }
        if partial.count == 1 { return partial[0] }
        let names = boards.map { "\"\($0.name)\"" }.joined(separator: ", ")
        if partial.count > 1 { throw ToolError("\"\(raw)\" matches several boards: \(partial.map { "\"\($0.name)\"" }.joined(separator: ", ")). Be more specific.") }
        throw ToolError("No board \"\(raw)\". Boards: \(names.isEmpty ? "none" : names).")
    }

    func resolveCard(_ value: Any?, board: Board? = nil) throws -> Card {
        guard let raw = (value as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else {
            throw ToolError("Missing `card`. Pass a card id, Linear identifier (ENG-12) or exact title.")
        }
        let pool = store.data.cards.filter { !$0.pendingArchive && (board == nil || $0.boardID == board!.id) }
        if let url = URL(string: raw), case .card(let id)? = DeepLink(url: url), let c = pool.first(where: { $0.id == id }) { return c }
        if let id = UUID(uuidString: raw), let c = pool.first(where: { $0.id == id }) { return c }
        if let c = pool.first(where: { $0.linear?.identifier.caseInsensitiveCompare(raw) == .orderedSame }) { return c }
        let titled = pool.filter { $0.title.caseInsensitiveCompare(raw) == .orderedSame }
        if titled.count == 1 { return titled[0] }
        if titled.count > 1 {
            throw ToolError("Several cards are titled \"\(raw)\". Use the card id: \(titled.map(\.id.uuidString).joined(separator: ", "))")
        }
        throw ToolError("No card \"\(raw)\"\(board.map { " on board \"\($0.name)\"" } ?? ""). Use clawban_get_board to see card ids.")
    }

    static func normalize(_ s: String) -> String {
        s.lowercased().filter { $0.isLetter || $0.isNumber }
    }

    func resolveColumn(_ value: Any?, board: Board) throws -> BoardColumn {
        guard let raw = (value as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else {
            if let c = board.column(for: .todo) ?? board.column(for: .backlog) ?? board.columns.first(where: { !$0.hidden }) {
                return c
            }
            throw ToolError("Board \"\(board.name)\" has no columns yet\(board.isLinear ? " (Linear sync hasn't run; check the Linear key in Settings)" : "").")
        }
        let n = Self.normalize(raw)
        if let id = UUID(uuidString: raw), let c = board.columns.first(where: { $0.id == id }) { return c }
        if let c = board.columns.first(where: { Self.normalize($0.name) == n }) { return c }
        let aliases: [String: ColumnRole] = ["doing": .inProgress, "wip": .inProgress, "started": .inProgress,
                                             "inreview": .review, "unstarted": .todo, "completed": .done,
                                             "cancelled": .canceled]
        let role = ColumnRole.allCases.first { Self.normalize($0.rawValue) == n || Self.normalize($0.label) == n } ?? aliases[n]
        if let role, let c = board.column(for: role) { return c }
        throw ToolError("No column \"\(raw)\" on \"\(board.name)\". Columns: \(board.columns.filter { !$0.hidden }.map(\.name).joined(separator: ", ")).")
    }

    static func parsePriority(_ value: Any?) throws -> Priority? {
        if value == nil || value is NSNull { return nil }
        if let i = value as? Int, let p = Priority(rawValue: i) { return p }
        guard let s = value as? String else { throw ToolError("priority must be urgent, high, medium, low or none.") }
        switch normalize(s) {
        case "urgent": return .urgent
        case "high": return .high
        case "medium", "normal": return .medium
        case "low": return .low
        case "none", "nopriority", "": return Priority.none
        default: throw ToolError("Unknown priority \"\(s)\". Use urgent, high, medium, low or none.")
        }
    }

    /// nil: not given. .some(nil): clear.
    static func parseDue(_ value: Any?) throws -> Date?? {
        guard let value, !(value is NSNull) else { return nil }
        guard let s = (value as? String)?.trimmingCharacters(in: .whitespaces) else { throw ToolError("due_date must be yyyy-mm-dd.") }
        if s.isEmpty { return .some(nil) }
        guard let d = LinearDates.fromDay(s) else { throw ToolError("due_date \"\(s)\" isn't yyyy-mm-dd.") }
        return .some(d)
    }

    // MARK: Presentation

    private func columnName(_ card: Card, _ board: Board) -> String {
        board.columns.first { $0.id == card.columnID }?.name ?? "?"
    }

    func cardInfo(_ c: Card, board: Board, includeNotes: Bool = true) -> [String: Any] {
        var d: [String: Any] = [
            "id": c.id.uuidString, "title": c.title, "column": columnName(c, board),
            "priority": c.priority == .none ? "none" : c.priority.label.lowercased(),
            "link": DeepLink.card(c.id).string,
        ]
        if let l = c.linear { d["linear"] = ["identifier": l.identifier, "url": l.url] }
        else if board.isLinear { d["linear"] = "pending sync" }
        if !c.labels.isEmpty { d["labels"] = c.labels }
        if let due = LinearDates.day(c.dueDate) { d["due_date"] = due }
        if includeNotes, !c.notes.isEmpty { d["notes"] = c.notes.count > 400 ? String(c.notes.prefix(400)) + "…" : c.notes }
        if let a = c.agent {
            var ad: [String: Any] = ["thread_id": a.threadID, "status": a.status.rawValue, "state": a.displayState,
                                     "needs_input": a.needsInput]
            if let link = a.link { ad["t3_link"] = link }
            if !a.pullRequests.isEmpty {
                ad["pull_requests"] = a.pullRequests.map { ["number": $0.number, "url": $0.url, "state": $0.state ?? "unknown"] }
            }
            d["agent"] = ad
        }
        return d
    }

    func boardInfo(_ b: Board) -> [String: Any] {
        let cards = store.cards(in: b.id)
        var d: [String: Any] = [
            "id": b.id.uuidString, "name": b.name, "kind": b.isLinear ? "linear" : "personal",
            "link": DeepLink.board(b.id).string,
            "card_counts": Dictionary(b.columns.filter { !$0.hidden }.map { col in
                (col.name, cards.filter { $0.columnID == col.id }.count)
            }, uniquingKeysWith: { a, _ in a }),
        ]
        if let l = b.linear {
            var ld: [String: Any] = ["team": l.teamName, "team_key": l.teamKey, "team_id": l.teamID]
            if let p = l.projectName { ld["project"] = p }
            if let p = l.projectID { ld["project_id"] = p }
            if let e = l.lastSyncError { ld["sync_error"] = e }
            d["linear"] = ld
        }
        if let t = b.t3 {
            d["t3_project"] = ["id": t.projectID, "title": t.projectTitle, "path": t.workspaceRoot, "base_branch": t.baseBranch]
        }
        if let m = b.master {
            var md: [String: Any] = ["thread_id": m.threadID]
            if let link = m.link { md["t3_link"] = link }
            d["master"] = md
        }
        return d
    }

    static func json(_ value: Any) -> String {
        guard JSONSerialization.isValidJSONObject(value),
              let data = try? JSONSerialization.data(withJSONObject: value, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])
        else { return String(describing: value) }
        return String(decoding: data, as: UTF8.self)
    }

    private func result(_ summary: String, _ data: Any) -> ToolResult {
        ToolResult(text: summary + "\n\n" + Self.json(data), data: data)
    }

    // MARK: Read tools

    private func listBoards() -> ToolResult {
        let boards = store.boards.map { b -> [String: Any] in
            var info = boardInfo(b)
            if b.id == store.selectedBoardID { info["selected_in_app"] = true }
            return info
        }
        return result("\(boards.count) board(s).", ["boards": boards])
    }

    private func getBoard(_ args: [String: Any]) throws -> ToolResult {
        let b = try resolveBoard(args["board"])
        var info = boardInfo(b)
        info["columns"] = b.columns.filter { !$0.hidden }.map { col -> [String: Any] in
            ["name": col.name, "role": col.role.rawValue,
             "cards": store.cards(in: b.id, column: col.id).map { cardInfo($0, board: b) }]
        }
        return result("Board \"\(b.name)\". \(DeepLink.board(b.id).markdown)", info)
    }

    private func requireLinear() throws -> (LinearSync, LinearClient) {
        guard let linear, let client = linear.client else {
            throw ToolError("Linear isn't connected. Ask the user to paste a Linear API key in Clawban → Settings (⌘,) → Linear.")
        }
        return (linear, client)
    }

    private func listLinearTeams() async throws -> ToolResult {
        let (_, client) = try requireLinear()
        let teams = try await client.teams()
        return result("\(teams.count) team(s).", ["teams": teams.map { ["id": $0.id, "key": $0.key, "name": $0.name] }])
    }

    private func resolveTeam(_ value: Any?, client: LinearClient) async throws -> LinearTeam {
        guard let raw = (value as? String)?.trimmingCharacters(in: .whitespaces), !raw.isEmpty else {
            throw ToolError("Missing `linear_team`. Pass a team id, key or name (see clawban_list_linear_teams).")
        }
        let teams = try await client.teams()
        if let t = teams.first(where: { $0.id == raw || $0.key.caseInsensitiveCompare(raw) == .orderedSame
            || $0.name.caseInsensitiveCompare(raw) == .orderedSame }) { return t }
        throw ToolError("No Linear team \"\(raw)\". Teams: \(teams.map { "\($0.key) (\($0.name))" }.joined(separator: ", ")).")
    }

    private func listLinearProjects(_ args: [String: Any]) async throws -> ToolResult {
        let (_, client) = try requireLinear()
        let team = try await resolveTeam(args["team"], client: client)
        let projects = try await client.projects(teamID: team.id)
        return result("\(projects.count) project(s) in \(team.name).",
                      ["team": team.name, "projects": projects.map { ["id": $0.id, "name": $0.name, "state": $0.state ?? ""] }])
    }

    private func listT3Projects() -> ToolResult {
        let projects = t3Projects()
        if projects.isEmpty {
            return ToolResult(text: T3Client.isInstalled
                              ? "No T3 Code projects found. Add the repo in T3 Code first."
                              : "T3 Code's CLI isn't installed (~/.t3/bin/t3). Open T3 Code once to install it.",
                              isError: !T3Client.isInstalled, data: ["projects": []])
        }
        return result("\(projects.count) T3 project(s).",
                      ["projects": projects.map { ["id": $0.id, "title": $0.title, "path": $0.workspaceRoot] }])
    }

    private func resolveT3Project(_ raw: String) throws -> T3Project {
        let projects = t3Projects()
        let trimmed = raw.trimmingCharacters(in: .whitespaces)
        let path = (trimmed as NSString).expandingTildeInPath
        let std = { (p: String) in URL(fileURLWithPath: p).standardizedFileURL.path }
        if let p = projects.first(where: { $0.id == trimmed || std($0.workspaceRoot) == std(path)
            || $0.title.caseInsensitiveCompare(trimmed) == .orderedSame }) { return p }
        throw ToolError("No T3 Code project \"\(raw)\". Projects: \(projects.map { "\($0.title) (\($0.id))" }.joined(separator: ", ")). "
                        + "Add the repo in T3 Code if it's missing.")
    }

    // MARK: Write tools

    private func createBoard(_ args: [String: Any], context: ToolContext) async throws -> ToolResult {
        guard let name = (args["name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !name.isEmpty else {
            throw ToolError("Missing `name`.")
        }
        let kind = (args["kind"] as? String ?? "personal").lowercased()
        guard kind == "personal" || kind == "linear" else { throw ToolError("kind must be \"personal\" or \"linear\".") }

        var t3: T3Link?
        if let raw = args["t3_project"] as? String, !raw.trimmingCharacters(in: .whitespaces).isEmpty {
            let p = try resolveT3Project(raw)
            let base = (args["base_branch"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? "main"
            t3 = T3Link(projectID: p.id, projectTitle: p.title, workspaceRoot: p.workspaceRoot, baseBranch: base)
        }

        var board: Board
        var notes: [String] = []
        if kind == "linear" {
            let (_, client) = try requireLinear()
            let team = try await resolveTeam(args["linear_team"], client: client)
            var link = LinearLink(teamID: team.id, teamKey: team.key, teamName: team.name)
            if let create = args["create_linear_project"] as? [String: Any] {
                guard let pname = (create["name"] as? String)?.trimmingCharacters(in: .whitespaces), !pname.isEmpty else {
                    throw ToolError("create_linear_project needs a `name`.")
                }
                let p = try await client.createProject(name: pname, description: create["description"] as? String, teamIDs: [team.id])
                link.projectID = p.id
                link.projectName = p.name
                notes.append("Created Linear project \"\(p.name)\"\(p.url.map { " (\($0))" } ?? "").")
            } else if let pid = (args["linear_project_id"] as? String)?.trimmingCharacters(in: .whitespaces), !pid.isEmpty {
                let projects = try await client.projects(teamID: team.id)
                guard let p = projects.first(where: { $0.id == pid || $0.name.caseInsensitiveCompare(pid) == .orderedSame }) else {
                    throw ToolError("No project \"\(pid)\" in team \(team.name). Use clawban_list_linear_projects.")
                }
                link.projectID = p.id
                link.projectName = p.name
            }
            board = Board(name: name, symbol: "point.3.connected.trianglepath.dotted", columns: [], linear: link, t3: t3)
        } else {
            board = Board(name: name, symbol: "square.grid.3x1.below.line.grid.1x2", columns: Board.projectColumns(), t3: t3)
        }

        let makeMaster = args["make_me_master"] as? Bool ?? true
        let masterID = (args["master_thread_id"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? context.t3ThreadID
        if makeMaster, let masterID {
            board.master = MasterLink(threadID: masterID, link: nil, startedAt: .now)
        }
        board = store.addBoard(board)

        if board.isLinear, let linear {
            await linear.sync(boardID: board.id)
            if let err = store.board(board.id)?.linear?.lastSyncError {
                notes.append("The first Linear sync failed: \(err)")
            }
        }
        if makeMaster {
            notes.append(masterID == nil
                         ? "No master set: the calling thread's id is unknown. Use clawban_set_master with a thread_id."
                         : "Master thread: \(masterID!).")
        }
        if t3 == nil { notes.append("No T3 project linked, so agents can't be started on its cards yet.") }
        let b = store.board(board.id) ?? board
        return result("Created board \"\(b.name)\" (\(b.isLinear ? "Linear" : "personal")). \(DeepLink.board(b.id).markdown)\n"
                      + notes.joined(separator: "\n"), boardInfo(b))
    }

    private func addCards(_ args: [String: Any]) throws -> ToolResult {
        let board = try resolveBoard(args["board"])
        guard let specs = args["cards"] as? [[String: Any]], !specs.isEmpty else {
            throw ToolError("`cards` must be a non-empty array of {title, notes?, priority?, column?, labels?, due_date?}.")
        }
        guard specs.count <= 50 else { throw ToolError("At most 50 cards per call (got \(specs.count)). Split them up.") }
        // Validate everything first so a bad card doesn't leave a half-added batch.
        struct Planned { var title: String; var notes: String; var priority: Priority; var column: BoardColumn; var labels: [String]; var due: Date? }
        var planned: [Planned] = []
        for (i, spec) in specs.enumerated() {
            guard let title = (spec["title"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !title.isEmpty else {
                throw ToolError("Card \(i + 1) has no title.")
            }
            do {
                planned.append(Planned(title: title, notes: spec["notes"] as? String ?? "",
                                       priority: try Self.parsePriority(spec["priority"]) ?? .none,
                                       column: try resolveColumn(spec["column"], board: board),
                                       labels: spec["labels"] as? [String] ?? [],
                                       due: try Self.parseDue(spec["due_date"]) ?? nil))
            } catch {
                throw ToolError("Card \(i + 1) (\"\(title)\"): \(error.localizedDescription)")
            }
        }
        var added: [Card] = []
        for p in planned {
            guard var card = store.addCard(title: p.title, boardID: board.id, columnID: p.column.id,
                                           notes: p.notes, priority: p.priority) else { continue }
            if !p.labels.isEmpty || p.due != nil {
                card.labels = p.labels
                card.dueDate = p.due
                store.updateCard(card)
            }
            added.append(store.card(card.id) ?? card)
        }
        var summary = "Added \(added.count) card(s) to \"\(board.name)\". \(DeepLink.board(board.id).markdown)"
        if board.isLinear {
            linear?.scheduleSoon()
            summary += "\nThey will appear in Linear as issues within a few seconds (identifiers show up in clawban_get_board after the sync)."
        }
        return result(summary, ["board": board.name, "cards": added.map { cardInfo($0, board: board, includeNotes: false) }])
    }

    private func updateCard(_ args: [String: Any]) throws -> ToolResult {
        let scope = try (args["board"] as? String).map { try resolveBoard($0) }
        var card = try resolveCard(args["card"], board: scope)
        guard let board = store.board(card.boardID) else { throw ToolError("The card's board no longer exists.") }
        var changed: [String] = []
        if let t = (args["title"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty, t != card.title {
            card.title = t; changed.append("title")
        }
        if let n = args["notes"] as? String, n != card.notes { card.notes = n; changed.append("notes") }
        if let p = try Self.parsePriority(args["priority"]), p != card.priority { card.priority = p; changed.append("priority") }
        if let due = try Self.parseDue(args["due_date"]), due != card.dueDate { card.dueDate = due; changed.append("due date") }
        if let labels = args["labels"] as? [String], labels != card.labels { card.labels = labels; changed.append("labels") }
        let target = args["column"] != nil ? try resolveColumn(args["column"], board: board) : nil
        if !changed.isEmpty { store.updateCard(card) }
        if let target, target.id != card.columnID {
            store.moveCard(card.id, toColumn: target.id)
            changed.append("column → \(target.name)")
        }
        let now = store.card(card.id) ?? card
        let summary = changed.isEmpty ? "Nothing changed on \"\(now.title)\"."
            : "Updated \"\(now.title)\": \(changed.joined(separator: ", "))." + (board.isLinear ? " Syncing to Linear." : "")
        return result(summary + " \(DeepLink.card(now.id).markdown)", cardInfo(now, board: board))
    }

    private func startAgent(_ args: [String: Any]) async throws -> ToolResult {
        let scope = try (args["board"] as? String).map { try resolveBoard($0) }
        let card = try resolveCard(args["card"], board: scope)
        guard let board = store.board(card.boardID) else { throw ToolError("The card's board no longer exists.") }
        guard board.t3 != nil else {
            throw ToolError("Board \"\(board.name)\" isn't linked to a T3 Code project. Link one in Clawban's Board Settings "
                            + "(or create the board with t3_project).")
        }
        guard let agents else { throw ToolError("Agents aren't available in this Clawban session.") }
        if let a = card.agent, a.status.isActive || a.needsInput {
            throw ToolError("An agent is already working on \"\(card.title)\" (\(a.displayState), thread \(a.threadID)).")
        }
        guard T3Client.isInstalled else { throw ToolError("T3 Code's CLI isn't installed (~/.t3/bin/t3).") }
        let before = card.agent?.threadID
        await agents.startAgent(cardID: card.id, extraInstructions: args["instructions"] as? String ?? "")
        guard let now = store.card(card.id), let agent = now.agent, agent.threadID != before else {
            throw ToolError("Couldn't start the agent: \(agents.lastError ?? "unknown error"). Is T3 Code running?")
        }
        return result("Started an agent on \"\(now.title)\" (thread \(agent.threadID)). \(DeepLink.card(now.id).markdown)",
                      cardInfo(now, board: board, includeNotes: false))
    }

    func boardStatus(_ args: [String: Any]) throws -> ToolResult {
        let b = try resolveBoard(args["board"])
        let cards = store.cards(in: b.id)
        let doneIDs = Set(b.columns.filter { $0.role == .done || $0.role == .canceled }.map(\.id))
        let today = Calendar.current.startOfDay(for: .now)
        let label = { (c: Card) in (c.linear.map { "\($0.identifier) " } ?? "") + c.title }

        let counts = b.columns.filter { !$0.hidden }.map { col in (col.name, cards.filter { $0.columnID == col.id }.count) }
        let running = cards.filter { $0.agent?.status.isActive == true && $0.agent?.needsInput != true }
        let waiting = cards.filter { $0.agent?.needsInput == true }
        let failed = cards.filter { $0.agent?.status.isFinishedBadly == true }
        let prs = cards.flatMap { c in (c.agent?.pullRequests ?? []).map { (c, $0) } }
        let openPRs = prs.filter { $0.1.state == "open" }
        let mergedPRs = prs.filter { $0.1.state == "merged" }
        let blocked = cards.filter { c in !doneIDs.contains(c.columnID) && c.labels.contains { $0.localizedCaseInsensitiveContains("block") } }
        let overdue = cards.filter { c in !doneIDs.contains(c.columnID) && (c.dueDate.map { $0 < today } ?? false) }

        var lines = ["Board \"\(b.name)\" — " + counts.map { "\($0.0): \($0.1)" }.joined(separator: " · ")]
        func section(_ title: String, _ items: [String]) {
            guard !items.isEmpty else { return }
            lines.append("\(title) (\(items.count)):")
            lines += items.map { "  - \($0)" }
        }
        section("Running agents", running.map { "\(label($0)) [\(columnName($0, b))]" })
        section("Waiting on the user", waiting.map { "\(label($0)) — \($0.agent?.link ?? "")" })
        section("Agents that stopped badly", failed.map { "\(label($0)): \($0.agent?.status.rawValue ?? "")" })
        section("Open PRs", openPRs.map { "#\($0.1.number) \($0.1.url) (\(label($0.0)))" })
        section("Merged PRs", mergedPRs.map { "#\($0.1.number) (\(label($0.0)))" })
        section("Blocked", blocked.map(label))
        section("Overdue", overdue.map { "\(label($0)) (due \(LinearDates.day($0.dueDate) ?? ""))" })
        if running.isEmpty && waiting.isEmpty && failed.isEmpty { lines.append("No agents running.") }
        if let e = b.linear?.lastSyncError { lines.append("Linear sync error: \(e)") }
        if let m = b.master { lines.append("Master thread: \(m.threadID)") }
        lines.append(DeepLink.board(b.id).markdown)

        let data: [String: Any] = [
            "board": b.name,
            "counts": Dictionary(counts, uniquingKeysWith: { a, _ in a }),
            "running": running.map(\.id.uuidString), "waiting": waiting.map(\.id.uuidString),
            "failed": failed.map(\.id.uuidString), "open_prs": openPRs.count, "merged_prs": mergedPRs.count,
            "blocked": blocked.map(\.id.uuidString), "overdue": overdue.map(\.id.uuidString),
        ]
        return ToolResult(text: lines.joined(separator: "\n"), data: data)
    }

    private func setMaster(_ args: [String: Any], context: ToolContext) throws -> ToolResult {
        let b = try resolveBoard(args["board"])
        if args["clear"] as? Bool == true {
            store.setMaster(nil, for: b.id)
            return result("Removed the master from \"\(b.name)\". \(DeepLink.board(b.id).markdown)", boardInfo(store.board(b.id) ?? b))
        }
        let given = (args["thread_id"] as? String)?.trimmingCharacters(in: .whitespaces)
        guard let id = (given?.isEmpty == false ? given : nil) ?? context.t3ThreadID else {
            throw ToolError("Pass `thread_id`: this call didn't come from a T3 thread Clawban could identify.")
        }
        store.setMaster(MasterLink(threadID: id, link: b.master?.threadID == id ? b.master?.link : nil, startedAt: .now), for: b.id)
        return result("Thread \(id) is now the master of \"\(b.name)\". \(DeepLink.master(b.id).markdown)", boardInfo(store.board(b.id) ?? b))
    }

    private func deleteBoard(_ args: [String: Any]) throws -> ToolResult {
        let b = try resolveBoard(args["board"])
        guard (args["confirm_name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) == b.name else {
            throw ToolError("confirm_name must be exactly \"\(b.name)\" to delete this board.")
        }
        guard !b.isLinear else {
            throw ToolError("\"\(b.name)\" is a Linear board. Clawban won't delete it over MCP; the user can remove it in the app.")
        }
        let cards = store.cards(in: b.id)
        if let busy = cards.first(where: { $0.agent?.status.isActive == true || $0.agent?.needsInput == true }) {
            throw ToolError("An agent is still working on \"\(busy.title)\". Stop it before deleting the board.")
        }
        store.deleteBoard(b.id)
        return ToolResult(text: "Deleted board \"\(b.name)\" and its \(cards.count) card(s).",
                          data: ["deleted": b.id.uuidString, "cards": cards.count])
    }

    private func open(_ args: [String: Any]) throws -> ToolResult {
        let link: DeepLink
        if args["card"] != nil {
            let scope = try (args["board"] as? String).map { try resolveBoard($0) }
            link = .card(try resolveCard(args["card"], board: scope).id)
        } else if args["board"] != nil {
            link = .board(try resolveBoard(args["board"]).id)
        } else if let id = store.selectedBoardID {
            link = .board(id)
        } else {
            throw ToolError("Pass `board` or `card`.")
        }
        _ = opener(link)
        return ToolResult(text: "Opened Clawban. \(link.markdown)", data: ["link": link.string])
    }
}
