import AppKit
import Foundation
import SQLite3

/// Where Linear links open. With Donzo as the target, a ticket Donzo already tracks opens as that task in the
/// Donzo app (`donzo://task/<id>`); anything Donzo doesn't track (or when Linear app is selected) opens directly in
/// the Linear desktop app (`linear://…`) when installed, falling back to the browser. Browser always uses the web URL.
enum LinearOpener {
    enum Target: String, CaseIterable {
        case donzo, linearApp, browser
    }

    static let targetKey = "linearOpenTarget"
    static let donzoScheme = "donzo"
    static let linearScheme = "linear"
    /// Donzo ids look like `tsk:…`; its own links leave the colon bare.
    private static let idAllowed: CharacterSet = CharacterSet.urlPathAllowed.union(CharacterSet(charactersIn: ":")).subtracting(CharacterSet(charactersIn: "/"))

    /// Donzo's local database (the main app, which owns the `donzo://` scheme). Read-only; never written.
    static var donzoDBPath: String = NSHomeDirectory() + "/Library/Application Support/app.donzo.sidpremkumar/donzo.db"

    /// `KEY-123` from a `linear.app/<workspace>/issue/KEY-123/…` URL.
    static func identifier(fromURL url: String) -> String? {
        guard let u = URL(string: url), let host = u.host?.lowercased(),
              host == "linear.app" || host == "www.linear.app" else { return nil }
        let c = u.pathComponents.filter { $0 != "/" }
        guard c.count >= 3, c[1] == "issue" else { return nil }
        let id = c[2]
        guard id.range(of: #"^[A-Za-z][A-Za-z0-9]*-[0-9]+$"#, options: .regularExpression) != nil else { return nil }
        return id
    }

    /// Maps a `linear.app` or `linear.review` PR URL to its `linear://` desktop deep link; nil for anything else
    /// (including OAuth consent URLs, which Linear itself forces to the browser).
    static func appURL(for url: String) -> URL? {
        guard var parts = URLComponents(string: url),
              let scheme = parts.scheme?.lowercased(), scheme == "https" || scheme == "http",
              let host = parts.host?.lowercased(),
              parts.user == nil, parts.password == nil else { return nil }
        if host == "linear.app" || host == "www.linear.app" {
            let trimmedPath = parts.path.hasSuffix("/") ? String(parts.path.dropLast()) : parts.path
            guard trimmedPath != "/oauth/authorize" else { return nil }
            parts.scheme = linearScheme
            parts.host = "linear.app"
            if parts.percentEncodedPath.isEmpty { parts.percentEncodedPath = "/" }
            return parts.url
        }
        if host == "linear.review" || host == "www.linear.review" {
            let segments = parts.path.split(separator: "/")
            guard segments.count >= 4, segments[2] == "pull",
                  !segments[3].isEmpty, segments[3].allSatisfy(\.isNumber) else { return nil }
            parts.scheme = linearScheme
            parts.host = "linear.app"
            parts.percentEncodedPath = "/review" + parts.percentEncodedPath
            return parts.url
        }
        return nil
    }

    /// Donzo's task id for a Linear identifier, from its link table; nil when Donzo isn't there or doesn't track it.
    static func donzoTaskID(forIdentifier identifier: String, dbPath: String = donzoDBPath) -> String? {
        guard FileManager.default.fileExists(atPath: dbPath) else { return nil }
        var db: OpaquePointer?
        guard sqlite3_open_v2(dbPath, &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else { sqlite3_close(db); return nil }
        defer { sqlite3_close(db) }
        sqlite3_busy_timeout(db, 500)
        var stmt: OpaquePointer?
        let sql = "SELECT task_id FROM linear_issue_links WHERE identifier = ?1 COLLATE NOCASE AND deleted_at IS NULL LIMIT 1"
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return nil }
        defer { sqlite3_finalize(stmt) }
        sqlite3_bind_text(stmt, 1, identifier, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        guard sqlite3_step(stmt) == SQLITE_ROW, let c = sqlite3_column_text(stmt, 0) else { return nil }
        let id = String(cString: c)
        return id.isEmpty ? nil : id
    }

    /// The URL to open for a Linear link. `taskID` looks an issue up in Donzo; `hasHandler` reports whether a custom
    /// URL scheme (`donzo://` or `linear://`) has a local app registered.
    static func destination(identifier: String?, url: String, target: Target,
                            taskID: (String) -> String?, hasHandler: (URL) -> Bool) -> URL? {
        let original = URL(string: url)
        switch target {
        case .browser:
            return original
        case .donzo:
            if let identifier,
               let id = taskID(identifier),
               let encoded = id.addingPercentEncoding(withAllowedCharacters: Self.idAllowed),
               let mapped = URL(string: "\(donzoScheme)://task/\(encoded)"),
               hasHandler(mapped) {
                return mapped
            }
            if let app = appURL(for: url), hasHandler(app) {
                return app
            }
            return original
        case .linearApp:
            if let app = appURL(for: url), hasHandler(app) {
                return app
            }
            return original
        }
    }

    static var handlerExists: (URL) -> Bool = { NSWorkspace.shared.urlForApplication(toOpen: $0) != nil }

    static var donzoInstalled: Bool {
        guard let u = URL(string: "\(donzoScheme)://task/x") else { return false }
        return handlerExists(u)
    }

    static var linearAppInstalled: Bool {
        guard let u = URL(string: "\(linearScheme)://linear.app/") else { return false }
        return handlerExists(u)
    }

    /// Default when the user hasn't picked a target: Donzo if installed, else the Linear app if installed, else browser.
    static func defaultTarget(donzoInstalled: Bool = donzoInstalled, linearAppInstalled: Bool = linearAppInstalled) -> Target {
        if donzoInstalled { return .donzo }
        if linearAppInstalled { return .linearApp }
        return .browser
    }

    static var currentTarget: Target {
        Target(rawValue: UserDefaults.standard.string(forKey: targetKey) ?? "") ?? defaultTarget()
    }

    /// Opens a Linear link per the user's setting. `identifier` defaults to the issue key in `url`, if any.
    static func open(url: String, identifier: String? = nil) {
        let key = identifier ?? Self.identifier(fromURL: url)
        let dest = destination(identifier: key, url: url, target: currentTarget,
                               taskID: { donzoTaskID(forIdentifier: $0) }, hasHandler: handlerExists)
        if let dest { NSWorkspace.shared.open(dest) }
    }

    /// Always opens the Linear web page in the browser.
    static func openInBrowser(_ url: String) {
        if let u = URL(string: url) { NSWorkspace.shared.open(u) }
    }
}
