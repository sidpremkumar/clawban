#!/usr/bin/env python3
"""Synthetic Archetype 2: Server-rendered cookie web app (made-up data only, loopback 127.0.0.1)."""
import argparse, http.cookies, http.server, json, os, signal, urllib.parse

NOTES = ["Synthetic SSR Welcome"]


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
        u = self._user()
        if parsed.path == "/":
            items = "".join(f"<li>{x}</li>" for x in NOTES)
            html = f"<!doctype html><html><body><h1 data-testid='ssr-title'>Synthetic SSR ({u})</h1><ul id='notes'>{items}</ul></body></html>"
            return self._send(200, html, "text/html; charset=utf-8")
        if parsed.path == "/login":
            persona = (qs.get("user", ["alice"])[0] or "alice").strip()
            return self._send(200, f"<p>Signed in as {persona}</p>", "text/html; charset=utf-8", [("Set-Cookie", f"workshop_user={persona}; Path=/; HttpOnly; SameSite=Lax")])
        if parsed.path == "/me": return self._send(200, json.dumps({"ok": True, "user": u, "session": "cookie"}), "application/json")
        if parsed.path == "/api/health": return self._send(200, json.dumps({"ok": True, "archetype": "ssr"}), "application/json")
        if parsed.path == "/notes": return self._send(200, json.dumps({"ok": True, "notes": NOTES, "user": u}), "application/json")
        self._send(404, "Not found", "text/plain")
    def do_POST(self):
        parsed = urllib.parse.urlparse(self.path)
        n = int(self.headers.get("Content-Length", "0") or 0)
        raw = (self.rfile.read(n) if n > 0 else b"{}").decode() or "{}"
        if parsed.path == "/notes":
            try: note = str(json.loads(raw).get("note", "SSR Note"))[:64]
            except Exception: note = "SSR Note"
            NOTES.append(note)
            return self._send(201, f"<p data-testid='ssr-saved'>{note} ({len(NOTES)})</p>", "text/html; charset=utf-8")
        self._send(404, "Not found", "text/plain")


def main():
    p = argparse.ArgumentParser(); p.add_argument("--port", type=int, default=int(os.environ.get("PORT", "0"))); args = p.parse_args()
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    signal.signal(signal.SIGTERM, lambda *_: os._exit(0))
    print(f"http://127.0.0.1:{srv.server_address[1]}", flush=True)
    srv.serve_forever()


if __name__ == "__main__": main()
