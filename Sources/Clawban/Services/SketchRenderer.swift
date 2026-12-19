import Foundation

/// Turns a small structured spec into a page: interactive flow diagrams (pan, zoom, drag, click a node for its detail,
/// and a camera-led walkthrough: see `CanvasFlow`), napkin-sketch option columns, checklists and sticky notes. The captain
/// and the minion describe *what* to draw and never write markup, so a drawing is a few lines of JSON, not a page of HTML.
/// Pure functions; no network. A flow's script is only a call to the runtime's fixed `clawban.diagram` with the spec as
/// JSON; spec text reaches the page escaped or as JSON data.
///
/// Spec: `{title?, subtitle?, blocks: [Block]}` where a block is one of
/// - `{type:"flow", caption?, direction?:"LR"|"TB", height?, legend?:{done:"live", …},
///    nodes:[{id, label, note?, detail?, status?, group?, tone?}], edges:[{from, to, label?, dashed?, live?}],
///    steps?:[{from, to, say, payload?} | {node, say, payload?}]}`: with `steps` the reader gets a Back / Play / Next bar and the
///    camera flies hop by hop while a dot travels the arrow and `say` is the caption.
/// - `{type:"compare", columns:[{title, points:[String], verdict?, tone?}]}`
/// - `{type:"steps", items:[{label, status?: todo|doing|done|blocked, note?}]}`
/// - `{type:"note", text, tone?}`
/// Status (or tone): done|good, running, review|ask, todo, blocked|bad, warn.
enum SketchRenderer {
    struct SpecError: LocalizedError {
        var message: String
        var errorDescription: String? { message }
        init(_ m: String) { message = m }
    }

    static let maxBlocks = 8
    static let maxNodes = 40
    static let maxWalkSteps = 20

    /// The HTML for a spec (body markup with its own <style>; Clawban's theme wraps it).
    static func html(_ spec: [String: Any]) throws -> String {
        guard let blocks = spec["blocks"] as? [[String: Any]], !blocks.isEmpty else {
            throw SpecError("The sketch needs `blocks`: a list of {type: flow|compare|steps|note, …}.")
        }
        var out = "<style>\(css)</style><div class=\"nk\">"
        if let t = clean(spec["title"]) { out += "<h1 class=\"nk-title\">\(esc(t))</h1>" }
        if let s = clean(spec["subtitle"]) { out += "<p class=\"nk-sub\">\(esc(s))</p>" }
        for (i, b) in blocks.prefix(maxBlocks).enumerated() {
            switch (b["type"] as? String)?.lowercased() {
            case "flow": out += try flow(b, i)
            case "compare": out += try compare(b)
            case "steps": out += try steps(b)
            case "note": out += note(b)
            default: throw SpecError("Unknown block type \"\((b["type"] as? String) ?? "")\". Use flow, compare, steps or note.")
            }
        }
        return out + "</div>"
    }

    // MARK: Flow

    /// A flow is drawn by the canvas runtime's interactive diagram (pan, zoom, drag, click for detail, walkthrough; see
    /// `CanvasFlow`). This only validates the spec and hands it over as JSON; a plain list of the arrows stays in the page
    /// underneath for anything that can't run script.
    private static func flow(_ b: [String: Any], _ n: Int) throws -> String {
        guard let raw = b["nodes"] as? [[String: Any]], !raw.isEmpty else { throw SpecError("A flow needs `nodes`: [{id, label}].") }
        var nodes: [[String: Any]] = [], ids: [String] = [], labels: [String: String] = [:]
        for node in raw.prefix(maxNodes) {
            guard let id = clean(node["id"]) ?? clean(node["label"]), !ids.contains(id) else { continue }
            let label = clean(node["label"]) ?? id
            var o: [String: Any] = ["id": id, "label": label]
            if let sub = clean(node["note"]) ?? clean(node["sub"]) { o["sub"] = sub }
            if let d = clean(node["detail"], 700) { o["detail"] = d }
            if let g = clean(node["group"]) { o["group"] = g }
            if let st = status(node["status"]) ?? status(node["tone"]) { o["status"] = st }
            nodes.append(o); ids.append(id); labels[id] = label
        }
        var edges: [[String: Any]] = [], list = ""
        for e in (b["edges"] as? [[String: Any]]) ?? [] {
            guard let f = clean(e["from"]), let t = clean(e["to"]), f != t, let fl = labels[f], let tl = labels[t] else { continue }
            var o: [String: Any] = ["from": f, "to": t]
            if let l = clean(e["label"]) { o["label"] = l }
            if (e["dashed"] as? Bool) == true { o["dashed"] = true }
            if (e["live"] as? Bool) == true { o["live"] = true }
            edges.append(o)
            list += "<li>\(esc(fl)) → \(esc(tl))\(clean(e["label"]).map { " (\(esc($0)))" } ?? "")</li>"
        }
        var walk: [[String: Any]] = []
        for st in ((b["steps"] as? [[String: Any]]) ?? []).prefix(maxWalkSteps) {
            guard let say = clean(st["say"], 400) else { continue }
            var o: [String: Any] = ["say": say]
            if let p = clean(st["payload"], 400) { o["payload"] = p }
            if let f = clean(st["from"]), let t = clean(st["to"]), f != t, ids.contains(f), ids.contains(t) {
                o["from"] = f; o["to"] = t
            } else if let nd = clean(st["node"]), ids.contains(nd) { o["node"] = nd } else { continue }
            walk.append(o)
        }
        var spec: [String: Any] = ["nodes": nodes, "edges": edges]
        if !walk.isEmpty { spec["steps"] = walk }
        if (clean(b["direction"]) ?? "").uppercased() == "TB" { spec["direction"] = "TB" }
        if let h = b["height"] as? Double, h >= 240, h <= 900 { spec["height"] = h }
        if let l = b["legend"] as? [String: Any] {
            let m = l.compactMapValues { clean($0, 40) }.filter { status($0.key) != nil }
            if !m.isEmpty { spec["legend"] = m }
        }
        guard let data = try? JSONSerialization.data(withJSONObject: spec, options: [.sortedKeys]),
              let json = String(data: data, encoding: .utf8) else { throw SpecError("The flow couldn't be encoded.") }
        // JSONSerialization already writes "/" as "\/", so "</script>" can't appear; the rest keeps the script block well-formed.
        let safe = json.replacingOccurrences(of: "<!--", with: "<\\u0021--").replacingOccurrences(of: "\u{2028}", with: "\\u2028")
            .replacingOccurrences(of: "\u{2029}", with: "\\u2029")
        let id = "nkf\(n)"
        var out = "<figure class=\"nk-fig\"><div id=\"\(id)\"><ul class=\"nk-flow-fallback\">\(list)</ul></div>"
        out += "<script>(function(){var s=\(safe);if(window.clawban&&clawban.diagram)clawban.diagram('#\(id)',s)})()</script>"
        if let cap = clean(b["caption"]) { out += "<figcaption>\(esc(cap))</figcaption>" }
        return out + "</figure>"
    }

    // MARK: Other blocks

    private static func compare(_ b: [String: Any]) throws -> String {
        guard let cols = b["columns"] as? [[String: Any]], !cols.isEmpty else { throw SpecError("A compare needs `columns`: [{title, points}].") }
        var out = "<div class=\"nk-cols\">"
        for c in cols.prefix(4) {
            out += "<div class=\"nk-card \(toneClass(c["tone"]))\">"
            if let t = clean(c["title"]) { out += "<h2>\(esc(t))</h2>" }
            let pts = ((c["points"] as? [Any]) ?? []).compactMap { clean($0) }.prefix(6)
            if !pts.isEmpty { out += "<ul>" + pts.map { "<li>\(esc($0))</li>" }.joined() + "</ul>" }
            if let v = clean(c["verdict"]) { out += "<p class=\"nk-verdict\">\(esc(v))</p>" }
            out += "</div>"
        }
        return out + "</div>"
    }

    private static func steps(_ b: [String: Any]) throws -> String {
        guard let items = b["items"] as? [[String: Any]], !items.isEmpty else { throw SpecError("Steps needs `items`: [{label, status?}].") }
        var out = "<ol class=\"nk-steps\">"
        for it in items.prefix(14) {
            guard let label = clean(it["label"]) else { continue }
            let status = (clean(it["status"]) ?? "todo").lowercased()
            let mark = ["done": "✓", "doing": "…", "blocked": "✗"][status] ?? " "
            out += "<li class=\"st-\(["done", "doing", "blocked"].contains(status) ? status : "todo")\"><span class=\"nk-box\">\(mark)</span>"
                + "<span>\(esc(label))\(clean(it["note"]).map { "<small>\(esc($0))</small>" } ?? "")</span></li>"
        }
        return out + "</ol>"
    }

    private static func note(_ b: [String: Any]) -> String {
        guard let t = clean(b["text"]) else { return "" }
        return "<p class=\"nk-sticky \(toneClass(b["tone"]))\">\(esc(t))</p>"
    }

    // MARK: Helpers

    private static func clean(_ v: Any?, _ max: Int = 240) -> String? {
        guard let s = (v as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !s.isEmpty else { return nil }
        return String(s.prefix(max))
    }

    /// A node's status colour: the runtime's names, plus the sketch tones (good = done, warn, bad = blocked, ask = review).
    private static func status(_ v: Any?) -> String? {
        guard let s = clean(v)?.lowercased() else { return nil }
        switch s {
        case "done", "running", "review", "todo", "blocked", "warn": return s
        case "good": return "done"
        case "bad": return "blocked"
        case "ask": return "review"
        default: return nil
        }
    }

    private static func tone(_ v: Any?) -> String? {
        guard let s = clean(v)?.lowercased(), ["good", "warn", "bad", "ask"].contains(s) else { return nil }
        return s
    }

    private static func toneClass(_ v: Any?) -> String { tone(v).map { "t-\($0)" } ?? "" }

    private static func toneColor(_ t: String?) -> (stroke: String, fill: String) {
        switch t {
        case "good": return ("#4DCC85", "rgba(77,204,133,.12)")
        case "warn": return ("#FAB838", "rgba(250,184,56,.12)")
        case "bad": return ("#F56161", "rgba(245,97,97,.12)")
        case "ask": return ("#B37AFA", "rgba(179,122,250,.14)")
        default: return ("var(--text, #e8e4d6)", "var(--subtle, rgba(255,255,255,.04))")
        }
    }

    /// Word-wraps to at most `lines` lines of `width` characters; the last line is cut with an ellipsis.
    static func wrap(_ s: String, _ width: Int, _ lines: Int) -> [String] {
        var out: [String] = [], cur = ""
        for w in s.split(whereSeparator: \.isWhitespace).map(String.init) {
            if cur.isEmpty { cur = w } else if cur.count + 1 + w.count <= width { cur += " " + w } else { out.append(cur); cur = w }
        }
        if !cur.isEmpty { out.append(cur) }
        if out.count > lines {
            out = Array(out.prefix(lines))
            out[lines - 1] = String(out[lines - 1].prefix(max(1, width - 1))) + "…"
        }
        return out.map { $0.count > width + 4 ? String($0.prefix(width + 3)) + "…" : $0 }
    }

    private static func f(_ d: Double) -> String { String(format: "%.1f", d) }

    private static func esc(_ s: String) -> String {
        s.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;").replacingOccurrences(of: "\"", with: "&quot;")
    }

    /// The shapes keep the hand-drawn wobble; the text is the system font, so it reads easily.
    private static let css = #"""
    .nk{--sk:var(--font,-apple-system,BlinkMacSystemFont,"SF Pro Text",system-ui,sans-serif);font:14.5px/1.5 var(--sk);color:var(--text,#e8e4d6);max-width:900px;margin:0 auto}
    .nk .nk-title{font:600 22px/1.25 var(--sk);margin:0 0 2px}
    .nk .nk-sub{font:14.5px/1.4 var(--sk);color:var(--dim,rgba(232,228,214,.62));margin:0 0 14px}
    .nk-fig{margin:10px 0 18px}.nk-fig figcaption{font:13px/1.4 var(--sk);color:var(--dim,rgba(232,228,214,.62));margin-top:6px}
    .nk-flow-fallback{margin:0;padding-left:18px;font-size:13px;color:var(--dim,rgba(232,228,214,.62))}
    .nk-cols{display:grid;gap:14px;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));margin:10px 0 18px}
    .nk-card{border:2px solid var(--text,#e8e4d6);border-radius:255px 18px 225px 18px/18px 225px 18px 255px;padding:12px 16px 14px;background:var(--subtle,rgba(255,255,255,.035))}
    .nk-card h2{font:600 16px/1.3 var(--sk);margin:0 0 6px}.nk-card ul{margin:0;padding-left:18px;font-size:14px;line-height:1.5}
    .nk-card .nk-verdict{margin:10px 0 0;font:600 14px/1.4 var(--sk);color:var(--amber,#e6c46a)}
    .nk-steps{list-style:none;margin:10px 0 18px;padding:0;font-size:14.5px}.nk-steps li{display:flex;gap:10px;align-items:flex-start;padding:3px 0}
    .nk-steps small{display:block;font-size:12.5px;color:var(--dim,rgba(232,228,214,.55))}
    .nk-box{flex:none;width:18px;height:18px;margin-top:1px;border:2px solid var(--text,#e8e4d6);border-radius:5px 3px 6px 3px;text-align:center;font-size:12px;line-height:18px;font-weight:700}
    .st-done .nk-box{border-color:#4DCC85;color:#4DCC85}.st-done>span:last-child{text-decoration:line-through;opacity:.6}
    .st-doing .nk-box{border-color:#FAB838;color:#FAB838}.st-blocked .nk-box{border-color:#F56161;color:#F56161}
    .nk-sticky{display:inline-block;max-width:520px;margin:6px 0 16px;padding:10px 14px;font:13px/1.45 var(--sk);color:#2a2415;background:#f3e29b;
      border-radius:3px 6px 4px 8px;box-shadow:2px 3px 0 rgba(0,0,0,.22)}
    .nk-sticky.t-good{background:#aee8c4}.nk-sticky.t-bad{background:#f5b3b3}.nk-sticky.t-ask{background:#d9c2fa}
    .nk-card.t-good{border-color:#4DCC85}.nk-card.t-warn{border-color:#FAB838}.nk-card.t-bad{border-color:#F56161}.nk-card.t-ask{border-color:#B37AFA}
    """#
}
