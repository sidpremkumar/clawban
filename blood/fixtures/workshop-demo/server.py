#!/usr/bin/env python3
"""Public-repo-safe synthetic local HTTP fixture for Clawban Workshop (S1).

Made-up data only. Serves a self-contained demo app on 127.0.0.1 with:
  GET  /              Demo UI (note input, Place Order fetch, Save Note XHR, List fetch, pixel.gif)
  GET  /login?user=X  Sets per-persona session cookie (alice, bob, or guest)
  GET  /me            Current persona & order count
  POST /api/order     Increments persona order count and returns JSON
  POST /api/save      Saves synthetic order note via XHR
  GET  /api/list      Lists synthetic orders for the current persona
  GET  /api/pixel.gif 1x1 transparent GIF subresource
"""
import argparse
import base64
import http.cookies
import http.server
import json
import signal
import sys
import urllib.parse

PIXEL_GIF = base64.b64decode("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7")

HTML_PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Workshop Demo Store</title>
<style>
  :root { color-scheme: dark; }
  body { margin: 0; padding: 28px 32px; font: 15px/1.5 -apple-system, BlinkMacSystemFont, sans-serif; background: #101218; color: #eef1f7; }
  h1 { margin: 0 0 6px; font-size: 22px; font-weight: 600; }
  .sub { color: #8f98ad; margin: 0 0 22px; font-size: 13px; }
  .card { background: #181c26; border: 1px solid #2b3244; border-radius: 10px; padding: 18px 20px; margin-bottom: 16px; max-width: 680px; }
  label { display: block; font-size: 12px; color: #9aa4ba; margin-bottom: 6px; text-transform: uppercase; letter-spacing: 0.04em; }
  input[type=text] { width: 100%; box-sizing: border-box; padding: 10px 12px; border-radius: 7px; border: 1px solid #39435c; background: #0e1118; color: #eef1f7; font-size: 14px; }
  input[type=text]:focus { outline: 2px solid #5c85ff; border-color: #5c85ff; }
  .row { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; margin-top: 14px; }
  button { padding: 9px 16px; border-radius: 7px; border: 1px solid #3a4560; background: #232a3b; color: #eef1f7; font-size: 14px; font-weight: 500; cursor: pointer; }
  button.primary { background: #3b6eff; border-color: #4d7cff; color: #ffffff; }
  button:hover { filter: brightness(1.08); }
  #order-result { display: flex; align-items: center; gap: 14px; padding: 14px 16px; border-radius: 8px; background: #131823; border: 1px solid #2c3752; }
  #order-count { font: 600 26px/1 ui-monospace, SFMono-Regular, Menlo, monospace; color: #5ce0a0; padding: 4px 10px; border-radius: 6px; background: rgba(92, 224, 160, 0.12); }
  #order-meta { color: #a7b1c8; font-size: 13px; }
  #save-status { color: #8fb4ff; font-size: 13px; margin-left: 6px; }
  ul#order-list { list-style: none; padding: 0; margin: 10px 0 0; }
  ul#order-list li { padding: 6px 0; border-top: 1px solid #252c3d; font-size: 13px; color: #c7d0e2; }
</style>
</head>
<body>
  <h1>Workshop Demo Store <span id="persona-badge" style="font-size:13px;color:#8fb4ff;font-weight:500;">(guest)</span></h1>
  <p class="sub">Synthetic local fixture &middot; click <strong>Place Order</strong>, then hold <strong>&#x2325; Option</strong> over the order counter.</p>

  <div class="card">
    <label for="note-input">Order Note (editable input — Option+arrows &amp; accents stay active)</label>
    <input id="note-input" type="text" placeholder="Type a synthetic note..." autocomplete="off">
    <div class="row">
      <button id="order-btn" class="primary" type="button">Place Order</button>
      <button id="save-btn" type="button">Save Note (XHR)</button>
      <button id="list-btn" type="button">Refresh Orders</button>
      <span id="save-status"></span>
    </div>
  </div>

  <div class="card">
    <label>Order Counter</label>
    <div id="order-result" data-testid="order-result">
      <span id="order-count" data-testid="order-count">0</span>
      <span id="order-meta">No orders placed yet</span>
    </div>
    <ul id="order-list"></ul>
  </div>

  <img id="pixel-probe" src="/api/pixel.gif" width="1" height="1" alt="">

<script>
(() => {
  const countEl = document.getElementById('order-count');
  const metaEl = document.getElementById('order-meta');
  const listEl = document.getElementById('order-list');
  const noteEl = document.getElementById('note-input');
  const saveEl = document.getElementById('save-status');
  const personaEl = document.getElementById('persona-badge');

  fetch('/me').then(r => r.json()).then(data => {
    personaEl.textContent = '(' + data.user + ')';
    countEl.textContent = String(data.orders);
    if (data.orders > 0) metaEl.textContent = data.orders + ' synthetic order(s) recorded';
  }).catch(() => {});

  document.getElementById('order-btn').addEventListener('click', () => {
    const note = noteEl.value || 'Widget Alpha';
    fetch('/api/order', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ item: 'Widget Alpha', note })
    }).then(r => r.json()).then(data => {
      countEl.textContent = String(data.count);
      metaEl.textContent = 'Last order #' + data.order.id + ': ' + data.order.item + ' (' + data.order.note + ')';
    });
  });

  document.getElementById('save-btn').addEventListener('click', () => {
    const xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/save');
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.addEventListener('load', () => {
      try {
        const data = JSON.parse(xhr.responseText);
        saveEl.textContent = 'Saved: ' + data.saved;
      } catch (_) {}
    });
    xhr.send(JSON.stringify({ note: noteEl.value || '' }));
  });

  document.getElementById('list-btn').addEventListener('click', () => {
    fetch('/api/list').then(r => r.json()).then(data => {
      listEl.innerHTML = '';
      for (const o of data.orders) {
        const li = document.createElement('li');
        li.textContent = '#' + o.id + ' ' + o.item + ' — ' + o.note;
        listEl.appendChild(li);
      }
    });
  });
})();
</script>
</body>
</html>
"""


class DemoServer(http.server.ThreadingHTTPServer):
    allow_reuse_address = True

    def __init__(self, addr):
        super().__init__(addr, DemoHandler)
        self.personas = {}

    def state_for(self, user):
        return self.personas.setdefault(user, {"orders": [], "note": ""})


class DemoHandler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass

    def _user(self):
        raw = self.headers.get("Cookie", "")
        jar = http.cookies.SimpleCookie()
        try:
            jar.load(raw)
        except http.cookies.CookieError:
            return "guest"
        morsel = jar.get("workshop_user")
        name = morsel.value.strip() if morsel else ""
        return name if name and name.isalnum() else "guest"

    def _send(self, code, body, content_type, extra_headers=None):
        data = body.encode("utf-8") if isinstance(body, str) else body
        self.send_response(code)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        for k, v in (extra_headers or ()):
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def _read_json(self):
        length = min(int(self.headers.get("Content-Length", "0") or "0"), 65536)
        raw = self.rfile.read(length) if length > 0 else b"{}"
        try:
            obj = json.loads(raw.decode("utf-8"))
            return obj if isinstance(obj, dict) else {}
        except Exception:
            return {}

    def do_GET(self):
        parsed = urllib.parse.urlsplit(self.path)
        path = parsed.path
        if path == "/":
            return self._send(200, HTML_PAGE, "text/html; charset=utf-8")
        if path == "/login":
            params = urllib.parse.parse_qs(parsed.query)
            raw_user = (params.get("user") or ["guest"])[0]
            user = raw_user if raw_user.isalnum() else "guest"
            cookie = f"workshop_user={user}; Path=/; HttpOnly; SameSite=Lax"
            return self._send(200, HTML_PAGE, "text/html; charset=utf-8", [("Set-Cookie", cookie)])
        if path == "/me":
            user = self._user()
            st = self.server.state_for(user)
            return self._send(200, json.dumps({"user": user, "orders": len(st["orders"]), "note": st["note"]}), "application/json")
        if path == "/api/list":
            user = self._user()
            st = self.server.state_for(user)
            return self._send(200, json.dumps({"user": user, "orders": st["orders"]}), "application/json")
        if path == "/api/pixel.gif":
            return self._send(200, PIXEL_GIF, "image/gif")
        self._send(404, json.dumps({"error": "not found"}), "application/json")

    def do_POST(self):
        parsed = urllib.parse.urlsplit(self.path)
        user = self._user()
        st = self.server.state_for(user)
        body = self._read_json()
        if parsed.path == "/api/order":
            order = {
                "id": len(st["orders"]) + 1,
                "item": str(body.get("item", "Widget Alpha"))[:64],
                "note": str(body.get("note", ""))[:128],
            }
            st["orders"].append(order)
            return self._send(200, json.dumps({"ok": True, "user": user, "count": len(st["orders"]), "order": order}), "application/json")
        if parsed.path == "/api/save":
            st["note"] = str(body.get("note", ""))[:128]
            return self._send(200, json.dumps({"ok": True, "user": user, "saved": st["note"]}), "application/json")
        self._send(404, json.dumps({"error": "not found"}), "application/json")


def main():
    parser = argparse.ArgumentParser(description="Synthetic Workshop demo server (127.0.0.1 only)")
    parser.add_argument("--port", type=int, default=0, help="Port on 127.0.0.1 (0 for ephemeral)")
    args = parser.parse_args()
    server = DemoServer(("127.0.0.1", args.port))
    port = server.server_address[1]
    print(f"http://127.0.0.1:{port}", flush=True)

    def _stop(_sig, _frame):
        raise SystemExit(0)

    signal.signal(signal.SIGINT, _stop)
    signal.signal(signal.SIGTERM, _stop)
    try:
        server.serve_forever()
    except SystemExit:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
