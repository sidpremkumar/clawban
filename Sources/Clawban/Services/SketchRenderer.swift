import Foundation

/// Turns a small structured spec into a napkin-sketch HTML page: hand-wobbled boxes and arrows, the system font,
/// sticky notes. The mate and the minion describe *what* to draw (nodes, edges, columns, steps) and never write
/// markup, so a drawing is a few lines of JSON, not a page of HTML. Pure functions; no network. The only script is
/// the fixed walkthrough player below, and only when a flow has `steps`; spec text reaches the page as escaped markup.
///
/// Spec: `{title?, subtitle?, blocks: [Block]}` where a block is one of
/// - `{type:"flow", caption?, nodes:[{id, label, note?, tone?}], edges:[{from, to, label?, dashed?}],
///    steps?:[{from, to, say, payload?} | {node, say, payload?}]}`: with `steps` the drawing gets a Back / Play / Next bar that
///    walks the reader along the arrows one hop at a time (the rest dims, a dot travels the arrow, `say` is the caption).
/// - `{type:"compare", columns:[{title, points:[String], verdict?, tone?}]}`
/// - `{type:"steps", items:[{label, status?: todo|doing|done|blocked, note?}]}`
/// - `{type:"note", text, tone?}`
/// Tones: good, warn, bad, ask (default is plain).
enum SketchRenderer {
    struct SpecError: LocalizedError {
        var message: String
        var errorDescription: String? { message }
        init(_ m: String) { message = m }
    }

    static let maxBlocks = 8
    static let maxNodes = 24
    static let maxWalkSteps = 12

    /// The HTML for a spec (body markup with its own <style>; Clawban's theme wraps it).
    static func html(_ spec: [String: Any]) throws -> String {
        guard let blocks = spec["blocks"] as? [[String: Any]], !blocks.isEmpty else {
            throw SpecError("The sketch needs `blocks`: a list of {type: flow|compare|steps|note, …}.")
        }
        var out = "<style>\(css)</style><div class=\"nk\">"
        if let t = clean(spec["title"]) { out += "<h1 class=\"nk-title\">\(esc(t))</h1>" }
        if let s = clean(spec["subtitle"]) { out += "<p class=\"nk-sub\">\(esc(s))</p>" }
        for b in blocks.prefix(maxBlocks) {
            switch (b["type"] as? String)?.lowercased() {
            case "flow": out += try flow(b)
            case "compare": out += try compare(b)
            case "steps": out += try steps(b)
            case "note": out += note(b)
            default: throw SpecError("Unknown block type \"\((b["type"] as? String) ?? "")\". Use flow, compare, steps or note.")
            }
        }
        if out.contains("data-walk") { out += "<script>\(walkScript)</script>" }
        return out + "</div>"
    }

    // MARK: Flow

    private struct Node { var id: String; var label: [String]; var note: [String]; var tone: String?
        /// The whole label and note, unwrapped: what a ⌘-click on the node quotes in the chat.
        var ask = ""
        var level = 0; var x = 0.0; var y = 0.0
        var h: Double { 22 + 18 * Double(label.count) + (note.isEmpty ? 0 : 15 * Double(note.count) + 4) } }

    private static let nodeW = 190.0, gapX = 96.0, gapY = 28.0, pad = 18.0

    private static func flow(_ b: [String: Any]) throws -> String {
        guard let raw = b["nodes"] as? [[String: Any]], !raw.isEmpty else { throw SpecError("A flow needs `nodes`: [{id, label}].") }
        var nodes: [Node] = []
        for n in raw.prefix(maxNodes) {
            guard let id = clean(n["id"]) ?? clean(n["label"]) else { continue }
            guard !nodes.contains(where: { $0.id == id }) else { continue }
            let label = clean(n["label"]) ?? id, note = clean(n["note"])
            nodes.append(Node(id: id, label: wrap(label, 21, 3), note: wrap(note ?? "", 27, 2), tone: tone(n["tone"]),
                              ask: label + (note.map { " — \($0)" } ?? "")))
        }
        let index = Dictionary(uniqueKeysWithValues: nodes.enumerated().map { ($1.id, $0) })
        var edges: [(Int, Int, String?, Bool)] = []
        for e in (b["edges"] as? [[String: Any]]) ?? [] {
            guard let f = clean(e["from"]).flatMap({ index[$0] }), let t = clean(e["to"]).flatMap({ index[$0] }), f != t else { continue }
            edges.append((f, t, clean(e["label"]), (e["dashed"] as? Bool) ?? false))
        }
        // Levels: longest path from the sources; the pass cap keeps a cycle from looping.
        for _ in 0..<nodes.count {
            var moved = false
            for (f, t, _, _) in edges where nodes[t].level <= nodes[f].level && nodes[f].level < nodes.count {
                nodes[t].level = nodes[f].level + 1; moved = true
            }
            if !moved { break }
        }
        let levels = (nodes.map(\.level).max() ?? 0) + 1
        var colHeights = [Double](repeating: 0, count: levels)
        for n in nodes { colHeights[n.level] += n.h + gapY }
        let tallest = (colHeights.max() ?? 0) - gapY
        var cursor = [Double](repeating: 0, count: levels)
        for i in nodes.indices {
            let l = nodes[i].level
            let colH = colHeights[l] - gapY
            if cursor[l] == 0 { cursor[l] = pad + (tallest - colH) / 2 + 6 }
            nodes[i].x = pad + Double(l) * (nodeW + gapX)
            nodes[i].y = cursor[l]
            cursor[l] += nodes[i].h + gapY
        }
        let width = pad * 2 + Double(levels) * nodeW + Double(levels - 1) * gapX
        let height = tallest + pad * 2 + 12

        // Walkthrough steps: a hop along an edge (from, to) or a stop at one node. Unknown ids drop the step.
        struct Walk { var from: String?, to: String?, node: String?, say: String, payload: String? }
        var walk: [Walk] = []
        for st in ((b["steps"] as? [[String: Any]]) ?? []).prefix(maxWalkSteps) {
            guard let say = clean(st["say"]) else { continue }
            let pay = clean(st["payload"])
            if let f = clean(st["from"]), let t = clean(st["to"]), f != t, index[f] != nil, index[t] != nil {
                walk.append(Walk(from: f, to: t, node: nil, say: say, payload: pay))
            } else if let n = clean(st["node"]), index[n] != nil {
                walk.append(Walk(from: nil, to: nil, node: n, say: say, payload: pay))
            }
        }

        // Each node is one group (its box and its words), so ⌘-clicking any part of it picks the whole node.
        var nodeGroups = "", arrows = "", arrowLabels = "", badges = ""
        var badged = Set<Int>()
        for n in nodes {
            let c = toneColor(n.tone)
            var g = "<g class=\"nk-node\" data-id=\"\(esc(n.id))\" data-ask=\"\(esc(n.ask))\">"
            g += "<path d=\"\(box(n.x, n.y, nodeW, n.h))\" fill=\"\(c.fill)\" stroke=\"\(c.stroke)\" stroke-width=\"2\" stroke-linejoin=\"round\" filter=\"url(#nk-rough)\"/>"
            var ty = n.y + 26
            for l in n.label { g += "<text x=\"\(f(n.x + nodeW / 2))\" y=\"\(f(ty))\" class=\"lbl\">\(esc(l))</text>"; ty += 18 }
            ty += 1
            for l in n.note { g += "<text x=\"\(f(n.x + nodeW / 2))\" y=\"\(f(ty))\" class=\"nt\">\(esc(l))</text>"; ty += 15 }
            nodeGroups += g + "</g>"
        }
        for (fi, ti, label, dashed) in edges {
            let a = nodes[fi], t = nodes[ti]
            let p0: (Double, Double), p3: (Double, Double), c1: (Double, Double), c2: (Double, Double)
            if t.level > a.level {
                p0 = (a.x + nodeW, a.y + a.h / 2); p3 = (t.x - 4, t.y + t.h / 2)
                c1 = (p0.0 + gapX / 2, p0.1); c2 = (p3.0 - gapX / 2, p3.1)
            } else if t.level == a.level {
                let down = t.y > a.y
                p0 = (a.x + nodeW / 2, down ? a.y + a.h : a.y); p3 = (t.x + nodeW / 2, down ? t.y - 4 : t.y + t.h + 4)
                c1 = (p0.0, p0.1 + (down ? 14 : -14)); c2 = (p3.0, p3.1 + (down ? -14 : 14))
            } else {   // back edge: loop over the top
                p0 = (a.x + nodeW / 2, a.y); p3 = (t.x + nodeW / 2, t.y - 4)
                c1 = (p0.0, min(p0.1, p3.1) - 46); c2 = (p3.0, min(p0.1, p3.1) - 46)
            }
            arrows += "<path class=\"nk-edge\" data-from=\"\(esc(a.id))\" data-to=\"\(esc(t.id))\" d=\"M\(f(p0.0)) \(f(p0.1)) C\(f(c1.0)) \(f(c1.1)) \(f(c2.0)) \(f(c2.1)) \(f(p3.0)) \(f(p3.1))\" "
                + "fill=\"none\" stroke=\"var(--dim, #cfcabb)\" stroke-width=\"2\" stroke-linecap=\"round\"\(dashed ? " stroke-dasharray=\"7 6\"" : "") marker-end=\"url(#nk-arrow)\"/>"
            if let n = walk.firstIndex(where: { $0.from == a.id && $0.to == t.id }), badged.insert(n).inserted {
                // A number on the arrow, a quarter of the way along, so it clears the arrow's label.
                let bx = 0.421875 * p0.0 + 0.421875 * c1.0 + 0.140625 * c2.0 + 0.015625 * p3.0
                let by = 0.421875 * p0.1 + 0.421875 * c1.1 + 0.140625 * c2.1 + 0.015625 * p3.1
                badges += "<g class=\"nk-badge\" data-step=\"\(n)\"><circle cx=\"\(f(bx))\" cy=\"\(f(by))\" r=\"9\"/>"
                    + "<text x=\"\(f(bx))\" y=\"\(f(by + 0.5))\" class=\"bn\">\(n + 1)</text></g>"
            }
            if let label {
                let mx = 0.125 * p0.0 + 0.375 * c1.0 + 0.375 * c2.0 + 0.125 * p3.0
                let my = 0.125 * p0.1 + 0.375 * c1.1 + 0.375 * c2.1 + 0.125 * p3.1
                arrowLabels += "<text x=\"\(f(mx))\" y=\"\(f(my - 6))\" class=\"el\">\(esc(label))</text>"
            }
        }
        var out = "<figure class=\"nk-fig\"\(walk.isEmpty ? "" : " data-walk")>"
        out += "<svg viewBox=\"0 0 \(f(width)) \(f(height))\" width=\"\(f(width))\" style=\"max-width:100%;height:auto\" xmlns=\"http://www.w3.org/2000/svg\">"
        out += "<defs><filter id=\"nk-rough\" filterUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"\(f(width))\" height=\"\(f(height))\"><feTurbulence type=\"fractalNoise\" baseFrequency=\"0.03\" numOctaves=\"2\" seed=\"4\" result=\"n\"/>"
        out += "<feDisplacementMap in=\"SourceGraphic\" in2=\"n\" scale=\"3.2\"/></filter>"
        out += "<marker id=\"nk-arrow\" viewBox=\"0 0 10 10\" refX=\"8\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto-start-reverse\">"
        out += "<path d=\"M1 1 L9 5 L1 9\" fill=\"none\" stroke=\"var(--dim, #cfcabb)\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></marker>"
        out += "<marker id=\"nk-arrow-on\" viewBox=\"0 0 10 10\" refX=\"8\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto-start-reverse\">"
        out += "<path d=\"M1 1 L9 5 L1 9\" fill=\"none\" stroke=\"var(--accent, #8E9BFF)\" stroke-width=\"2.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></marker></defs>"
        out += "<g filter=\"url(#nk-rough)\">\(arrows)</g>\(nodeGroups)\(arrowLabels)\(badges)</svg>"
        if !walk.isEmpty {
            // Hidden until the player script runs, so a page without script (or a reader that ignores it) just shows the drawing.
            out += "<div class=\"nk-walk\" hidden><div class=\"nk-walk-bar\"><button type=\"button\" data-a=\"back\">Back</button>"
                + "<button type=\"button\" data-a=\"play\">Play</button><button type=\"button\" data-a=\"next\">Next</button>"
                + "<span class=\"nk-walk-n\"></span></div><p class=\"nk-walk-say\"></p><code class=\"nk-walk-pay\"></code></div>"
            out += "<ol class=\"nk-walk-steps\">"
            for w in walk {
                out += "<li\(w.from.map { " data-from=\"\(esc($0))\"" } ?? "")\(w.to.map { " data-to=\"\(esc($0))\"" } ?? "")"
                    + "\(w.node.map { " data-node=\"\(esc($0))\"" } ?? "")><span>\(esc(w.say))</span>"
                    + "\(w.payload.map { "<code>\(esc($0))</code>" } ?? "")</li>"
            }
            out += "</ol>"
        }
        if let cap = clean(b["caption"]) { out += "<figcaption>\(esc(cap))</figcaption>" }
        return out + "</figure>"
    }

    /// A slightly off-true rectangle outline, so it reads as drawn by hand (the filter wobbles it further).
    private static func box(_ x: Double, _ y: Double, _ w: Double, _ h: Double) -> String {
        let r = 9.0
        return "M\(f(x + r)) \(f(y + 1)) L\(f(x + w - r)) \(f(y)) Q\(f(x + w)) \(f(y)) \(f(x + w)) \(f(y + r)) "
            + "L\(f(x + w - 1)) \(f(y + h - r)) Q\(f(x + w)) \(f(y + h)) \(f(x + w - r)) \(f(y + h)) "
            + "L\(f(x + r)) \(f(y + h - 1)) Q\(f(x)) \(f(y + h)) \(f(x)) \(f(y + h - r)) "
            + "L\(f(x + 1)) \(f(y + r)) Q\(f(x)) \(f(y)) \(f(x + r)) \(f(y + 1)) Z"
    }

    // MARK: Other blocks

    private static func compare(_ b: [String: Any]) throws -> String {
        guard let cols = b["columns"] as? [[String: Any]], !cols.isEmpty else { throw SpecError("A compare needs `columns`: [{title, points}].") }
        var out = "<div class=\"nk-cols\">"
        for c in cols.prefix(4) {
            out += "<div class=\"nk-card \(toneClass(c["tone"]))\">"
            if let t = clean(c["title"]) { out += "<h2>\(esc(t))</h2>" }
            let pts = ((c["points"] as? [Any]) ?? []).compactMap(clean).prefix(6)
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

    private static func clean(_ v: Any?) -> String? {
        guard let s = (v as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !s.isEmpty else { return nil }
        return String(s.prefix(240))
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

    /// The walkthrough player: fixed text, no spec data. It reads the hidden step list and the data-* ids already in the page.
    /// Starts un-dimmed (so a still picture of the page shows the whole drawing); honours Reduce Motion by not animating the dot.
    private static let walkScript = #"""
    (function(){var NS='http://www.w3.org/2000/svg',calm=window.matchMedia&&matchMedia('(prefers-reduced-motion: reduce)').matches;
    function all(r,s){return Array.prototype.slice.call(r.querySelectorAll(s))}
    all(document,'.nk-fig[data-walk]').forEach(function(fig){
     var svg=fig.querySelector('svg'),bar=fig.querySelector('.nk-walk');if(!svg||!bar)return;
     var steps=all(fig,'.nk-walk-steps li').map(function(li){var c=li.querySelector('code');
      return{from:li.getAttribute('data-from'),to:li.getAttribute('data-to'),node:li.getAttribute('data-node'),say:li.querySelector('span').textContent,pay:c?c.textContent:''}});
     if(!steps.length)return;
     var nodes=all(fig,'.nk-node'),edges=all(fig,'.nk-edge'),badges=all(fig,'.nk-badge');
     var say=bar.querySelector('.nk-walk-say'),pay=bar.querySelector('.nk-walk-pay'),num=bar.querySelector('.nk-walk-n');
     var back=bar.querySelector('[data-a=back]'),play=bar.querySelector('[data-a=play]'),next=bar.querySelector('[data-a=next]');
     var cur=-1,timer=null;
     function edgeOf(s){return s.from?edges.filter(function(e){return e.getAttribute('data-from')===s.from&&e.getAttribute('data-to')===s.to})[0]:null}
     function ids(s){return s.node?[s.node]:s.from?[s.from,s.to]:[]}
     function draw(){
      fig.classList.toggle('nk-walking',cur>=0);
      var seen={},on={};steps.forEach(function(s,j){ids(s).forEach(function(i){if(j<cur)seen[i]=1;if(j===cur)on[i]=1})});
      nodes.forEach(function(n){var i=n.getAttribute('data-id');n.classList.toggle('on',!!on[i]);n.classList.toggle('seen',!!seen[i]&&!on[i])});
      edges.forEach(function(e){e.classList.remove('on','done');e.setAttribute('marker-end','url(#nk-arrow)')});
      steps.forEach(function(s,j){var e=edgeOf(s);if(e&&j<cur)e.classList.add('done')});
      var ce=cur>=0?edgeOf(steps[cur]):null;if(ce){ce.classList.add('on');ce.setAttribute('marker-end','url(#nk-arrow-on)')}
      badges.forEach(function(b){b.classList.toggle('on',+b.getAttribute('data-step')===cur)});
      all(svg,'.nk-pkt').forEach(function(p){p.remove()});
      if(ce){var c=document.createElementNS(NS,'circle');c.setAttribute('r','5');c.setAttribute('class','nk-pkt');svg.appendChild(c);
       if(calm){var pt=ce.getPointAtLength(ce.getTotalLength());c.setAttribute('cx',pt.x);c.setAttribute('cy',pt.y)}
       else{var a=document.createElementNS(NS,'animateMotion');a.setAttribute('dur','0.9s');a.setAttribute('fill','freeze');a.setAttribute('path',ce.getAttribute('d'));c.appendChild(a)}}
      var s=cur>=0?steps[cur]:null;
      num.textContent=s?'Step '+(cur+1)+' of '+steps.length:'';
      say.textContent=s?s.say:'Walk through it one hop at a time: Next, or Play.';
      pay.textContent=s?s.pay:'';
      back.disabled=cur<0;next.disabled=cur>=steps.length-1;
      play.textContent=timer?'Pause':(cur>=steps.length-1?'Replay':'Play')}
     function go(i){cur=Math.max(-1,Math.min(steps.length-1,i));draw()}
     function stop(){if(timer){clearInterval(timer);timer=null}}
     back.onclick=function(){stop();go(cur-1)};next.onclick=function(){stop();go(cur+1)};
     play.onclick=function(){if(timer){stop();draw();return}if(cur>=steps.length-1)cur=-1;
      timer=setInterval(function(){if(cur>=steps.length-1){stop();draw();return}go(cur+1)},1900);go(cur+1)};
     bar.addEventListener('keydown',function(e){if(e.key==='ArrowRight'){stop();go(cur+1)}else if(e.key==='ArrowLeft'){stop();go(cur-1)}});
     nodes.forEach(function(n){n.addEventListener('click',function(e){if(e.metaKey)return;stop();var i=n.getAttribute('data-id');
      var k=steps.findIndex(function(s){return ids(s).indexOf(i)>=0});if(k>=0)go(k)})});
     fig.classList.add('nk-walk-ready');bar.hidden=false;draw()});
    })();
    """#

    /// The shapes keep the hand-drawn wobble; the text is the system font, so it reads easily.
    private static let css = #"""
    .nk{--sk:var(--font,-apple-system,BlinkMacSystemFont,"SF Pro Text",system-ui,sans-serif);font:14.5px/1.5 var(--sk);color:var(--text,#e8e4d6);max-width:900px;margin:0 auto}
    .nk .nk-title{font:600 22px/1.25 var(--sk);margin:0 0 2px}
    .nk .nk-sub{font:14.5px/1.4 var(--sk);color:var(--dim,rgba(232,228,214,.62));margin:0 0 14px}
    .nk-fig{margin:10px 0 18px;overflow-x:auto}.nk-fig figcaption{font:13px/1.4 var(--sk);color:var(--dim,rgba(232,228,214,.62));margin-top:2px}
    .nk-fig text{font-family:var(--sk);text-anchor:middle;fill:var(--text,#f1eee2)}.nk-fig .lbl{font-size:14.5px;font-weight:600}
    .nk-fig .nt{font-size:12.5px;fill:var(--dim,rgba(241,238,226,.62))}.nk-fig .el{font-size:12.5px;font-weight:500;fill:var(--amber,#e6c46a);paint-order:stroke;stroke:var(--bg,#0F0F12);stroke-width:4px}
    .nk-fig .bn{font-size:11px;font-weight:600;dominant-baseline:central}
    .nk-badge circle{fill:var(--bg,#0F0F12);stroke:var(--dim,#cfcabb);stroke-width:1.5}
    .nk-walk-steps,.nk-walk[hidden]{display:none}
    .nk-walk{margin:8px 0 0}.nk-walk-bar{display:flex;align-items:center;gap:8px}
    .nk-walk button{font:500 13px var(--sk);color:var(--text,#e8e4d6);background:transparent;border:1px solid var(--dim,#cfcabb);border-radius:7px;padding:4px 12px;cursor:pointer}
    .nk-walk button:disabled{opacity:.4;cursor:default}.nk-walk-n{font-size:12.5px;color:var(--dim,rgba(232,228,214,.62))}
    .nk-walk-say{margin:8px 0 4px;font-size:14.5px;line-height:1.5;min-height:22px}
    .nk-walk-pay{display:block;font:12.5px var(--mono,ui-monospace,Menlo,monospace);padding:6px 10px;border-radius:7px;background:var(--subtle,rgba(255,255,255,.05));word-break:break-all}
    .nk-walk-pay:empty{display:none}
    .nk-walk-ready .nk-node{cursor:pointer}
    .nk-walking .nk-node{opacity:.35;transition:opacity .2s}.nk-walking .nk-node.seen{opacity:.75}.nk-walking .nk-node.on{opacity:1}
    .nk-walking .nk-node.on path{stroke:var(--accent,#8E9BFF);stroke-width:3}
    .nk-walking .nk-edge{opacity:.25;transition:opacity .2s}.nk-walking .nk-edge.done{opacity:.8}
    .nk-walking .nk-edge.on{opacity:1;stroke:var(--accent,#8E9BFF);stroke-width:3}
    .nk-walking .nk-badge{opacity:.5}.nk-walking .nk-badge.on{opacity:1}.nk-badge.on circle{fill:var(--accent,#8E9BFF);stroke:var(--accent,#8E9BFF)}
    .nk-badge.on text{fill:#fff}.nk-pkt{fill:var(--accent,#8E9BFF)}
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
