// clawban-mcp: a stdio MCP server that forwards to the Clawban app's local HTTP API.
//
// Protocol: newline-delimited JSON-RPC 2.0 on stdin/stdout. stdout carries protocol messages only;
// every log line goes to stderr. Connection details (port, bearer token) come from
// ~/Library/Application Support/Clawban/mcp.json, which the app writes when it starts. If the app
// isn't running, the bridge launches it and waits for it.

import Foundation

let serverVersion = "0.1.0"
let defaultProtocolVersion = "2025-06-18"
let bundleID = "com.sidpremkumar.clawban"


func log(_ message: String) {
    FileHandle.standardError.write(Data("clawban-mcp: \(message)\n".utf8))
}

func send(_ object: [String: Any]) {
    guard let data = try? JSONSerialization.data(withJSONObject: object, options: [.withoutEscapingSlashes]) else {
        log("couldn't encode a response")
        return
    }
    FileHandle.standardOutput.write(data + Data("\n".utf8))
}

func reply(_ id: Any, result: Any) {
    send(["jsonrpc": "2.0", "id": id, "result": result])
}

func replyError(_ id: Any, code: Int, _ message: String) {
    send(["jsonrpc": "2.0", "id": id, "error": ["code": code, "message": message]])
}

// MARK: - App connection

struct AppConfig {
    var port: Int
    var token: String
}

enum BridgeError: Error, CustomStringConvertible {
    case appUnavailable(String)
    case http(Int, String)
    case transport(String)

    var description: String {
        switch self {
        case .appUnavailable(let s): s
        case .http(let code, let s): "Clawban returned HTTP \(code): \(s)"
        case .transport(let s): s
        }
    }
}

let configURL = FileManager.default.homeDirectoryForCurrentUser
    .appendingPathComponent("Library/Application Support/Clawban/mcp.json")

func readConfig() -> AppConfig? {
    guard let data = try? Data(contentsOf: configURL),
          let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
          let port = obj["port"] as? Int, let token = obj["token"] as? String, !token.isEmpty else { return nil }
    return AppConfig(port: port, token: token)
}

let session: URLSession = {
    let c = URLSessionConfiguration.ephemeral
    c.timeoutIntervalForRequest = 300
    c.timeoutIntervalForResource = 300
    c.connectionProxyDictionary = [:]
    return URLSession(configuration: c)
}()

/// One blocking HTTP request to the app.
func request(_ config: AppConfig, method: String, path: String, body: [String: Any]? = nil,
             timeout: TimeInterval) -> Result<Any, BridgeError> {
    var req = URLRequest(url: URL(string: "http://127.0.0.1:\(config.port)\(path)")!, timeoutInterval: timeout)
    req.httpMethod = method
    req.setValue("Bearer \(config.token)", forHTTPHeaderField: "Authorization")
    if let body {
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try? JSONSerialization.data(withJSONObject: body)
    }
    let done = DispatchSemaphore(value: 0)
    var outcome: Result<Any, BridgeError> = .failure(.transport("No response from Clawban."))
    session.dataTask(with: req) { data, response, error in
        defer { done.signal() }
        if let error {
            outcome = .failure(.transport("Couldn't reach Clawban on port \(config.port): \(error.localizedDescription)"))
            return
        }
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        let json = data.flatMap { try? JSONSerialization.jsonObject(with: $0) }
        guard status == 200, let json else {
            let msg = (json as? [String: Any])?["error"] as? String ?? data.map { String(decoding: $0, as: UTF8.self) } ?? ""
            outcome = .failure(.http(status, msg))
            return
        }
        outcome = .success(json)
    }.resume()
    done.wait()
    return outcome
}

func healthy(_ config: AppConfig) -> Bool {
    if case .success = request(config, method: "GET", path: "/health", timeout: 2) { return true }
    return false
}

/// The .app bundle this executable lives in (Clawban.app/Contents/MacOS/clawban-mcp), if any.
func enclosingAppBundle() -> URL? {
    var url = URL(fileURLWithPath: CommandLine.arguments[0]).resolvingSymlinksInPath()
    if let exe = Bundle.main.executableURL { url = exe.resolvingSymlinksInPath() }
    while url.path != "/" {
        url.deleteLastPathComponent()
        if url.pathExtension == "app" { return url }
    }
    return nil
}

@discardableResult
func run(_ path: String, _ args: [String]) -> Int32 {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: path)
    p.arguments = args
    p.standardOutput = FileHandle.standardError  // never pollute the protocol stream
    p.standardError = FileHandle.standardError
    do {
        try p.run()
        p.waitUntilExit()
        return p.terminationStatus
    } catch {
        log("couldn't run \(path): \(error.localizedDescription)")
        return -1
    }
}

/// A config whose app answers /health, launching Clawban if needed.
func connect() -> Result<AppConfig, BridgeError> {
    if let c = readConfig(), healthy(c) { return .success(c) }

    log("Clawban isn't running; launching it")
    var launched = run("/usr/bin/open", ["-g", "-b", bundleID]) == 0
    if !launched, let app = enclosingAppBundle() {
        log("open -b failed; opening \(app.path)")
        launched = run("/usr/bin/open", ["-g", app.path]) == 0
    }
    if !launched {
        return .failure(.appUnavailable("Couldn't launch Clawban. Open the Clawban app, then try again."))
    }
    let deadline = Date().addingTimeInterval(12)
    while Date() < deadline {
        Thread.sleep(forTimeInterval: 0.4)
        if let c = readConfig(), healthy(c) { return .success(c) }
    }
    return .failure(.appUnavailable("Clawban was launched but its local server didn't come up within 12 s. "
                                    + "Open Clawban and check Settings → MCP."))
}

var cachedConfig: AppConfig?

/// Calls the app, reconnecting once if it restarted (new port or token) or went away.
func callApp(method: String, path: String, body: [String: Any]? = nil, timeout: TimeInterval = 280) -> Result<Any, BridgeError> {
    for attempt in 0..<2 {
        let config: AppConfig
        if attempt == 0, let c = cachedConfig {
            config = c
        } else {
            switch connect() {
            case .success(let c): config = c
            case .failure(let e): return .failure(e)
            }
        }
        cachedConfig = config
        let r = request(config, method: method, path: path, body: body, timeout: timeout)
        switch r {
        case .success: return r
        case .failure(.http(let code, _)) where code == 401:
            cachedConfig = nil  // the app restarted with a new token
        case .failure(.transport):
            cachedConfig = nil
        case .failure:
            return r
        }
        if attempt == 1 { return r }
    }
    return .failure(.transport("Couldn't reach Clawban."))
}

// MARK: - MCP methods

func handle(_ msg: [String: Any]) {
    let method = msg["method"] as? String ?? ""
    let id = msg["id"]
    let params = msg["params"] as? [String: Any] ?? [:]

    // Notifications (no id) never get a response.
    guard let id, !(id is NSNull) else {
        if !method.hasPrefix("notifications/") && !method.isEmpty { log("ignoring notification \(method)") }
        return
    }

    switch method {
    case "initialize":
        let version = (params["protocolVersion"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? defaultProtocolVersion
        reply(id, result: [
            "protocolVersion": version,
            "capabilities": ["tools": [String: Any]()],
            "serverInfo": ["name": "clawban", "version": serverVersion],
            "instructions": "Clawban is the user's kanban app. Use these tools to plan work as boards and cards, "
                + "link Linear projects, start T3 Code agents on cards, and report progress. Include the "
                + "clawban:// links from tool results in replies so the user can open the board. "
                + "Cards are handed to agents that see only the card, so write every card's notes as a complete, "
                + "explicit brief: Goal, Context, numbered Steps with exact files and commands, Done when "
                + "(checklist), Verify, Out of scope.",
        ])
    case "ping":
        reply(id, result: [String: Any]())
    case "tools/list":
        switch callApp(method: "GET", path: "/tools", timeout: 15) {
        case .success(let json):
            let tools = (json as? [String: Any])?["tools"] as? [Any] ?? []
            reply(id, result: ["tools": tools])
        case .failure(let e):
            replyError(id, code: -32603, e.description)
        }
    case "tools/call":
        guard let name = params["name"] as? String else {
            replyError(id, code: -32602, "tools/call needs params.name")
            return
        }
        var context: [String: Any] = [:]
        if let thread = ProcessInfo.processInfo.environment["T3CODE_THREAD_ID"], !thread.isEmpty {
            context["t3ThreadId"] = thread
        }
        let body: [String: Any] = ["name": name, "arguments": params["arguments"] as? [String: Any] ?? [:], "context": context]
        switch callApp(method: "POST", path: "/call", body: body) {
        case .success(let json):
            let obj = json as? [String: Any] ?? [:]
            reply(id, result: ["content": obj["content"] ?? [], "isError": obj["isError"] as? Bool ?? false])
        case .failure(let e):
            // A tool-level error lets the agent read the message and tell the user what to do.
            reply(id, result: ["content": [["type": "text", "text": e.description]], "isError": true])
        }
    default:
        replyError(id, code: -32601, "Method not found: \(method)")
    }
}

// MARK: - Main loop

if CommandLine.arguments.contains("--version") {
    print("clawban-mcp \(serverVersion)")
    exit(0)
}

while let line = readLine(strippingNewline: true) {
    let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
    if trimmed.isEmpty { continue }
    guard let data = trimmed.data(using: .utf8),
          let parsed = try? JSONSerialization.jsonObject(with: data) else {
        send(["jsonrpc": "2.0", "id": NSNull(), "error": ["code": -32700, "message": "Parse error"]])
        continue
    }
    if let batch = parsed as? [[String: Any]] {
        batch.forEach(handle)
    } else if let msg = parsed as? [String: Any] {
        handle(msg)
    } else {
        send(["jsonrpc": "2.0", "id": NSNull(), "error": ["code": -32600, "message": "Invalid Request"]])
    }
}
