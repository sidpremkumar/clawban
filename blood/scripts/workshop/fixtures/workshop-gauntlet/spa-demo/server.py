#!/usr/bin/env python3
"""Synthetic Archetype 1: SPA web app (made-up data only, loopback 127.0.0.1)."""
import argparse, http.cookies, http.server, json, os, signal, time, urllib.parse

STATE = {"items": [{"id": 1, "name": "Synthetic Widget A"}], "users": {"alice": {"role": "admin"}, "bob": {"role": "viewer"}}}
HTML = """<!doctype html><html><body><h1 data-testid="spa-title">Synthetic SPA</h1><div id="items" data-testid="spa-items"></div><script src="/app.js"></script></body></html>"""
JS = """fetch('/api/items').then(r=>r.json()).then(d=>{document.getElementById('items').textContent=String(d.items.length);});"""


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args): pass
    def _send(self, code, body, ctype, extra=None):
        raw = body.encode() if isinstance(body, str) else body
        self.send_response(code); self.send_header("Content-Type", ctype); self.send_header("Content-Length", str(len(raw)))
        for k, v in (extra or []): self.send_header(k, v)
        self.end_headers(); self.wfile.write(raw)
    def _user(self):
        c = http.cookies.SimpleCookie(self.headers.get("Cookie", ""))
        return c["workshop_user"].value if "workshop_user" in c else "guest"
    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path); qs = urllib.parse.parse_qs(parsed.query)
        if parsed.path == "/": return self._send(200, HTML, "text/html; charset=utf-8")
        if parsed.path == "/app.js": return self._send(200, JS, "application/javascript")
        if parsed.path == "/api/health": return self._send(200, json.dumps({"ok": True, "archetype": "spa"}), "application/json")
        if parsed.path == "/login":
            user = (qs.get("user", ["alice"])[0] or "alice").strip()
            return self._send(200, json.dumps({"ok": True, "persona": user}), "application/json", [("Set-Cookie", f"workshop_user={user}; Path=/; HttpOnly; SameSite=Lax")])
        if parsed.path == "/me":
            u = self._user(); return self._send(200, json.dumps({"ok": True, "user": u, "persona": u}), "application/json")
        if parsed.path == "/api/items": return self._send(200, json.dumps({"ok": True, "items": STATE["items"], "count": len(STATE["items"])}), "application/json")
        self._send(404, json.dumps({"error": "not found"}), "application/json")
    def do_POST(self):
        parsed = urllib.parse.urlparse(self.path)
        n = int(self.headers.get("Content-Length", "0") or 0)
        body = json.loads((self.rfile.read(n) if n > 0 else b"{}").decode() or "{}")
        if parsed.path == "/api/items":
            item = {"id": len(STATE["items"]) + 1, "name": str(body.get("name", "Synthetic Item"))[:48]}
            STATE["items"].append(item)
            return self._send(201, json.dumps({"ok": True, "item": item, "count": len(STATE["items"])}), "application/json")
        self._send(404, json.dumps({"error": "not found"}), "application/json")


def main():
    p = argparse.ArgumentParser(); p.add_argument("--port", type=int, default=int(os.environ.get("PORT", "0"))); args = p.parse_args()
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    signal.signal(signal.SIGTERM, lambda *_: os._exit(0))
    print(f"http://127.0.0.1:{srv.server_address[1]}", flush=True)
    srv.serve_forever()


if __name__ == "__main__": main()
