import Foundation

/// A Claude Code skill or slash command the New T3 Session composer can offer after `/`.
struct T3Skill: Hashable, Identifiable {
    enum Kind: String { case skill, command }
    enum Source: String { case user, project, plugin }

    var name: String
    var description: String
    var kind: Kind
    var source: Source

    var id: String { name }
}

/// Finds the skills and commands T3 Code's Claude provider offers, the way T3 does (`discoverClaudeSkills`):
/// user skills in `<config>/skills`, project skills in `<project>/.claude/skills`, then skills of enabled plugins,
/// then commands in `<config>/commands` and `<project>/.claude/commands`. The first of a name wins.
/// A picked skill is sent as `/name args` at the start of the prompt; Claude Code expands it.
enum T3Skills {
    /// The config dir T3 runs Claude with: T3's `homePath`, else `$CLAUDE_CONFIG_DIR`, else `~/.claude`.
    static func configDir(t3HomePath: String? = MCPSetup.t3ClaudeConfigDir(),
                          environment: [String: String] = ProcessInfo.processInfo.environment,
                          home: String = FileManager.default.homeDirectoryForCurrentUser.path) -> String {
        if let p = t3HomePath?.trimmingCharacters(in: .whitespaces), !p.isEmpty { return (p as NSString).expandingTildeInPath }
        if let p = environment["CLAUDE_CONFIG_DIR"]?.trimmingCharacters(in: .whitespaces), !p.isEmpty {
            return (p as NSString).expandingTildeInPath
        }
        return (home as NSString).appendingPathComponent(".claude")
    }

    /// Everything offered for a project. Blocking file reads: call off the main thread for big setups.
    static func discover(configDir: String, workspaceRoot: String?, fileManager fm: FileManager = .default) -> [T3Skill] {
        let settings = readSettings(configDir: configDir, workspaceRoot: workspaceRoot)
        var out: [T3Skill] = []
        var seen = Set<String>()
        func add(_ s: T3Skill) {
            guard !seen.contains(s.name), settings.overrides[s.name] != "off" else { return }
            seen.insert(s.name)
            out.append(s)
        }
        let project = workspaceRoot.map { ($0 as NSString).appendingPathComponent(".claude") }

        for s in skills(in: join(configDir, "skills"), prefix: nil, source: .user, fm: fm) { add(s) }
        if let project { for s in skills(in: join(project, "skills"), prefix: nil, source: .project, fm: fm) { add(s) } }
        for root in pluginRoots(configDir: configDir, workspaceRoot: workspaceRoot, enabled: settings.enabledPlugins, fm: fm) {
            for s in skills(in: root.directory, prefix: root.prefix, source: .plugin, fm: fm) { add(s) }
        }
        for s in commands(in: join(configDir, "commands"), source: .user, fm: fm) { add(s) }
        if let project { for s in commands(in: join(project, "commands"), source: .project, fm: fm) { add(s) } }
        return out
    }

    // MARK: Picking

    /// Skills whose name (or, after those, description) contains `query`, names starting with it first.
    static func filter(_ skills: [T3Skill], query: String) -> [T3Skill] {
        let q = query.lowercased()
        guard !q.isEmpty else { return skills }
        let byName = skills.filter { $0.name.lowercased().contains(q) }
            .sorted { a, b in
                let ap = a.name.lowercased().hasPrefix(q), bp = b.name.lowercased().hasPrefix(q)
                return ap != bp ? ap : false
            }
        let byDescription = skills.filter { !$0.name.lowercased().contains(q) && $0.description.lowercased().contains(q) }
        return byName + byDescription
    }

    /// The `/word` being typed at `cursor` (UTF-16 offset): its range including the slash, and the text after the
    /// slash. Nil unless the slash starts a word (start of text or after whitespace) and the cursor is inside it.
    static func slashToken(in text: String, cursor: Int) -> (range: NSRange, query: String)? {
        let ns = text as NSString
        guard cursor >= 1, cursor <= ns.length else { return nil }
        var i = cursor - 1
        let whitespace = CharacterSet.whitespacesAndNewlines
        while i >= 0 {
            let c = ns.character(at: i)
            if c == UInt16(UInt8(ascii: "/")) { break }
            guard let scalar = Unicode.Scalar(c), !whitespace.contains(scalar) else { return nil }
            i -= 1
        }
        guard i >= 0 else { return nil }
        if i > 0, let prev = Unicode.Scalar(ns.character(at: i - 1)), !whitespace.contains(prev) { return nil }
        let query = ns.substring(with: NSRange(location: i + 1, length: cursor - i - 1))
        // A path like /usr/bin isn't a command being typed.
        guard !query.contains("/") else { return nil }
        return (NSRange(location: i, length: cursor - i), query)
    }

    /// `text` with the `/word` at `range` replaced by `/name `, and the cursor position after it.
    static func insert(_ skill: T3Skill, into text: String, replacing range: NSRange) -> (text: String, cursor: Int) {
        let ns = text as NSString
        let insertion = "/\(skill.name) "
        var end = range.location + range.length
        // Don't double the space the user already has after the word.
        if end < ns.length, ns.character(at: end) == UInt16(UInt8(ascii: " ")) { end += 1 }
        let result = ns.replacingCharacters(in: NSRange(location: range.location, length: end - range.location), with: insertion)
        return (result, range.location + (insertion as NSString).length)
    }

    // MARK: Files

    private struct Settings {
        var overrides: [String: String] = [:]
        var enabledPlugins: [String: Bool] = [:]
    }

    /// User settings, then the project's shared and local settings; later files win.
    private static func readSettings(configDir: String, workspaceRoot: String?) -> Settings {
        var paths = [join(configDir, "settings.json")]
        if let root = workspaceRoot {
            paths += [join(root, ".claude/settings.json"), join(root, ".claude/settings.local.json")]
        }
        var s = Settings()
        for path in paths {
            guard let data = FileManager.default.contents(atPath: path),
                  let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { continue }
            if let overrides = obj["skillOverrides"] as? [String: String] {
                for (k, v) in overrides { s.overrides[k] = v }
            }
            if let enabled = obj["enabledPlugins"] as? [String: Any] {
                for (k, v) in enabled {
                    if let b = v as? Bool { s.enabledPlugins[k] = b } else { s.enabledPlugins.removeValue(forKey: k) }
                }
            }
        }
        return s
    }

    private struct PluginRoot {
        var directory: String
        var prefix: String
    }

    private static func pluginRoots(configDir: String, workspaceRoot: String?, enabled: [String: Bool],
                                    fm: FileManager) -> [PluginRoot] {
        let pluginsDir = join(configDir, "plugins")
        guard let data = fm.contents(atPath: join(pluginsDir, "installed_plugins.json")),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let plugins = obj["plugins"] as? [String: Any] else { return [] }
        let workspace = workspaceRoot.map { URL(fileURLWithPath: $0).standardizedFileURL.path }
        var roots: [PluginRoot] = []
        for key in plugins.keys.sorted() where enabled[key] == true {
            let entries = (plugins[key] as? [[String: Any]]) ?? []
            let applicable = entries.filter { e in
                guard let scope = e["scope"] as? String, e["installPath"] is String else { return false }
                if scope == "user" || scope == "managed" { return true }
                guard let p = e["projectPath"] as? String, let workspace else { return false }
                return URL(fileURLWithPath: p).standardizedFileURL.path == workspace
            }
            guard let install = applicable.first(where: { fm.fileExists(atPath: $0["installPath"] as? String ?? "") })
                    ?? applicable.first,
                  let installPath = install["installPath"] as? String else { continue }
            var manifest: [String: Any] = [:]
            if let d = fm.contents(atPath: join(installPath, ".claude-plugin/plugin.json")),
               let m = try? JSONSerialization.jsonObject(with: d) as? [String: Any] { manifest = m }
            let name = (manifest["name"] as? String).flatMap { $0.isEmpty ? nil : $0 }
            let prefix = name ?? String(key.split(separator: "@").first ?? "")
            guard !prefix.isEmpty else { continue }
            let defaultDir = join(installPath, "skills")
            let hasDefault = fm.fileExists(atPath: defaultDir)
            if hasDefault { roots.append(PluginRoot(directory: defaultDir, prefix: prefix)) }
            let declared = (manifest["skills"] as? [String]) ?? (manifest["skills"] as? String).map { [$0] }
            if declared == nil, !hasDefault, fm.fileExists(atPath: join(installPath, "SKILL.md")) {
                roots.append(PluginRoot(directory: installPath, prefix: prefix))
            }
            let base = URL(fileURLWithPath: installPath).standardizedFileURL.path
            for rel in declared ?? [] {
                let dir = URL(fileURLWithPath: rel, relativeTo: URL(fileURLWithPath: installPath + "/")).standardizedFileURL.path
                guard dir == base || dir.hasPrefix(base + "/") else { continue }
                roots.append(PluginRoot(directory: dir, prefix: prefix))
            }
        }
        return roots
    }

    /// `<dir>/*/SKILL.md` (or `<dir>/SKILL.md` for a plugin whose root is a skill).
    private static func skills(in dir: String, prefix: String?, source: T3Skill.Source, fm: FileManager) -> [T3Skill] {
        var files: [(dirName: String, path: String)] = []
        let rootSkill = join(dir, "SKILL.md")
        if prefix != nil, fm.fileExists(atPath: rootSkill) {
            files.append(((dir as NSString).lastPathComponent, rootSkill))
        }
        let children = ((try? fm.contentsOfDirectory(atPath: dir)) ?? []).sorted()
        for child in children where !child.hasPrefix(".") {
            let path = join(join(dir, child), "SKILL.md")
            if fm.fileExists(atPath: path) { files.append((child, path)) }
        }
        return files.compactMap { dirName, path in
            guard let text = try? String(contentsOfFile: path, encoding: .utf8) else { return nil }
            let fields = frontmatter(text)
            if fields["user-invocable"]?.lowercased() == "false" { return nil }
            // Plugin skills are namespaced by their directory; others use the frontmatter name, else the directory.
            let base = prefix != nil ? dirName : (fields["name"].flatMap { $0.isEmpty ? nil : $0 } ?? dirName)
            let name = prefix.map { "\($0):\(base)" } ?? base
            return T3Skill(name: name, description: fields["description"] ?? firstLine(body(text)),
                           kind: .skill, source: source)
        }
    }

    /// `<dir>/*.md` as `/name` commands.
    private static func commands(in dir: String, source: T3Skill.Source, fm: FileManager) -> [T3Skill] {
        let files = ((try? fm.contentsOfDirectory(atPath: dir)) ?? []).filter { $0.hasSuffix(".md") && !$0.hasPrefix(".") }.sorted()
        return files.compactMap { file in
            guard let text = try? String(contentsOfFile: join(dir, file), encoding: .utf8) else { return nil }
            let fields = frontmatter(text)
            if fields["user-invocable"]?.lowercased() == "false" { return nil }
            return T3Skill(name: String(file.dropLast(3)), description: fields["description"] ?? firstLine(body(text)),
                           kind: .command, source: source)
        }
    }

    /// Simple `key: value` lines of a leading `---` YAML block (quotes stripped; nested values ignored).
    static func frontmatter(_ text: String) -> [String: String] {
        let lines = text.components(separatedBy: .newlines)
        guard lines.first?.trimmingCharacters(in: .whitespaces) == "---" else { return [:] }
        var out: [String: String] = [:]
        for line in lines.dropFirst() {
            if line.trimmingCharacters(in: .whitespaces) == "---" { break }
            guard !line.hasPrefix(" "), !line.hasPrefix("\t"), let colon = line.firstIndex(of: ":") else { continue }
            let key = line[..<colon].trimmingCharacters(in: .whitespaces)
            var value = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
            if value.count >= 2, let f = value.first, let l = value.last, (f == "\"" && l == "\"") || (f == "'" && l == "'") {
                value = String(value.dropFirst().dropLast())
            }
            out[key] = value
        }
        return out
    }

    /// The text after the frontmatter.
    private static func body(_ text: String) -> String {
        let lines = text.components(separatedBy: .newlines)
        guard lines.first?.trimmingCharacters(in: .whitespaces) == "---",
              let end = lines.dropFirst().firstIndex(where: { $0.trimmingCharacters(in: .whitespaces) == "---" }) else { return text }
        return lines[(end + 1)...].joined(separator: "\n")
    }

    private static func firstLine(_ text: String) -> String {
        let line = text.split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .first { !$0.isEmpty } ?? ""
        let trimmed = line.drop { $0 == "#" }.trimmingCharacters(in: .whitespaces)
        return trimmed.count > 120 ? String(trimmed.prefix(119)) + "…" : trimmed
    }

    private static func join(_ a: String, _ b: String) -> String { (a as NSString).appendingPathComponent(b) }
}
