import Foundation

/// Registers the `clawban-mcp` bridge with Claude Code: once for the config dir T3 Code's Claude provider
/// uses (`providerInstances.claudeAgent.config.homePath` in ~/.t3/userdata/settings.json, passed as
/// CLAUDE_CONFIG_DIR) and once for the user's default Claude config.
enum MCPSetup {
    static let serverName = "clawban"

    static var home: String { FileManager.default.homeDirectoryForCurrentUser.path }

    static func claudePath() -> String? {
        ["\(home)/.local/bin/claude", "/opt/homebrew/bin/claude", "/usr/local/bin/claude"]
            .first { FileManager.default.isExecutableFile(atPath: $0) }
    }

    /// The CLAUDE_CONFIG_DIR T3 Code runs Claude with, if T3 is set up with a custom one.
    static func t3ClaudeConfigDir() -> String? {
        let url = URL(fileURLWithPath: "\(home)/.t3/userdata/settings.json")
        guard let data = try? Data(contentsOf: url),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let instances = obj["providerInstances"] as? [String: Any],
              let claude = instances["claudeAgent"] as? [String: Any],
              let config = claude["config"] as? [String: Any],
              let path = (config["homePath"] as? String)?.trimmingCharacters(in: .whitespaces), !path.isEmpty
        else { return nil }
        return (path as NSString).expandingTildeInPath
    }

    struct Step: Sendable {
        var label: String
        var ok: Bool
        var output: String
    }

    /// Runs `claude mcp remove` (failure ignored) and `claude mcp add` for each config dir. Blocking: call off the main thread.
    static func register(bridge: String) -> [Step] {
        guard let claude = claudePath() else {
            return [Step(label: "claude", ok: false,
                         output: "Claude Code's CLI wasn't found in ~/.local/bin, /opt/homebrew/bin or /usr/local/bin.")]
        }
        var targets: [(String, String?)] = []
        if let dir = t3ClaudeConfigDir() { targets.append(("T3 Code (CLAUDE_CONFIG_DIR=\(dir.replacingOccurrences(of: home, with: "~")))", dir)) }
        targets.append(("Claude Code (default config)", nil))
        return targets.map { label, dir in
            _ = run(claude, ["mcp", "remove", "--scope", "user", serverName], configDir: dir)
            let (status, out) = run(claude, ["mcp", "add", "--scope", "user", serverName, "--", bridge], configDir: dir)
            return Step(label: label, ok: status == 0, output: out.trimmingCharacters(in: .whitespacesAndNewlines))
        }
    }

    static func run(_ exe: String, _ args: [String], configDir: String?) -> (Int32, String) {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: exe)
        p.arguments = args
        var env = ProcessInfo.processInfo.environment
        env["CLAUDE_CONFIG_DIR"] = configDir
        // GUI apps get a minimal PATH; claude's launcher may need the usual locations.
        env["PATH"] = ["\(home)/.local/bin", "/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", env["PATH"] ?? ""]
            .joined(separator: ":")
        p.environment = env
        let pipe = Pipe()
        p.standardOutput = pipe
        p.standardError = pipe
        p.standardInput = FileHandle.nullDevice
        do {
            try p.run()
        } catch {
            return (-1, error.localizedDescription)
        }
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        return (p.terminationStatus, String(decoding: data, as: UTF8.self))
    }

    static func codexSnippet(bridge: String) -> String {
        "[mcp_servers.clawban]\ncommand = \"\(bridge)\""
    }

    static func jsonSnippet(bridge: String) -> String {
        """
        {
          "mcpServers": {
            "clawban": { "command": "\(bridge)" }
          }
        }
        """
    }
}
