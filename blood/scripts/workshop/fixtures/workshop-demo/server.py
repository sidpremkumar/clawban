#!/usr/bin/env python3
"""Public-repo-safe synthetic local HTTP + SSE + WebSocket fixture for Clawban Workshop (S1–S4).

Made-up data only. Serves a self-contained demo app on 127.0.0.1 with:
  GET  /              Demo UI (Split persona cookie + localStorage badge, stale-refetch race card, chaos clock readout)
  GET  /app.js        External JS bundle (captured as Covered by S4 front-door proxy)
  GET  /login?user=X  Sets per-persona session cookie (alice, bob, or guest)
  GET  /me            Current persona, order count, saved note, version, save_count
  POST /api/order     Increments persona order count and returns JSON
  POST /api/save      Saves synthetic note, increments version & save_count (supports stale-refetch race + D5 dup check)
  GET  /api/list      Lists synthetic orders + current note & version for the current persona
  GET  /api/health    Fast unrelated endpoint to prove held requests never stall unrelated traffic
  POST /api/reset     Resets persona note/version/save_count for deterministic 20/20 race reruns
  GET  /api/events    Synthetic Server-Sent Events stream (EventSource + front-door SSE check)
  GET  /api/pixel.gif 1x1 transparent GIF subresource (Uncovered in L0; Covered by S4 front-door proxy)
  GET  /ws            Synthetic RFC 6455 WebSocket echo endpoint
"""
import argparse
import base64
import hashlib
import http.cookies
import http.server
import json
import os
import secrets
import signal
import struct
import time
import urllib.parse
import urllib.request

WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
SEQUENCE_TOKEN_GUARD = False
ORDER_IDEMPOTENCY_GUARD = False
SHIFTED_LAYOUT = False
HIDE_ORDER_BUTTON = False
VARIANT_LABEL = "base"
FLAKY_PASS_LIMIT = 0
BOOT_CRASH_MESSAGE = ""

PIXEL_GIF = base64.b64decode("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7")

HTML_PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Workshop Demo Store</title>
<style>
  :root { color-scheme: dark; }
  body { margin: 0; padding: 18px 22px; font: 14px/1.45 -apple-system, BlinkMacSystemFont, sans-serif; background: #101218; color: #eef1f7; }
  h1 { margin: 0 0 6px; font-size: 19px; font-weight: 600; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .pill { font: 600 12px/1 ui-monospace, SFMono-Regular, Menlo, monospace; padding: 4px 8px; border-radius: 999px; background: rgba(92, 133, 255, 0.16); color: #8fb4ff; border: 1px solid rgba(92, 133, 255, 0.35); }
  .pill.ls { background: rgba(92, 224, 160, 0.14); color: #6ce3a8; border-color: rgba(92, 224, 160, 0.35); }
  .pill.stale { background: rgba(245, 97, 97, 0.18); color: #ff8e8e; border-color: rgba(245, 97, 97, 0.45); }
  .pill.synced { background: rgba(92, 224, 160, 0.16); color: #6ce3a8; border-color: rgba(92, 224, 160, 0.40); }
  .sub { color: #8f98ad; margin: 0 0 14px; font-size: 12px; }
  .card { background: #181c26; border: 1px solid #2b3244; border-radius: 10px; padding: 14px 16px; margin-bottom: 12px; max-width: 680px; }
  label { display: block; font-size: 11px; color: #9aa4ba; margin-bottom: 5px; text-transform: uppercase; letter-spacing: 0.04em; }
  input[type=text] { width: 100%; box-sizing: border-box; padding: 8px 10px; border-radius: 7px; border: 1px solid #39435c; background: #0e1118; color: #eef1f7; font-size: 13px; }
  input[type=text]:focus { outline: 2px solid #5c85ff; border-color: #5c85ff; }
  .row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; margin-top: 10px; }
  button { padding: 7px 12px; border-radius: 7px; border: 1px solid #3a4560; background: #232a3b; color: #eef1f7; font-size: 13px; font-weight: 500; cursor: pointer; }
  button.primary { background: #3b6eff; border-color: #4d7cff; color: #ffffff; }
  button.race { background: #6b46c1; border-color: #805ad5; color: #ffffff; }
  button:hover { filter: brightness(1.08); }
  #order-result { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 8px; background: #131823; border: 1px solid #2c3752; }
  #order-count { font: 600 22px/1 ui-monospace, SFMono-Regular, Menlo, monospace; color: #5ce0a0; padding: 4px 8px; border-radius: 6px; background: rgba(92, 224, 160, 0.12); }
  #order-meta { color: #a7b1c8; font-size: 12px; }
  .kv { display: flex; gap: 12px; flex-wrap: wrap; font: 12px/1.4 ui-monospace, SFMono-Regular, Menlo, monospace; color: #c7d0e2; margin-top: 8px; }
  .kv strong { color: #eef1f7; }
  #save-status { color: #8fb4ff; font-size: 12px; }
  ul#order-list { list-style: none; padding: 0; margin: 8px 0 0; }
  ul#order-list li { padding: 4px 0; border-top: 1px solid #252c3d; font-size: 12px; color: #c7d0e2; }
  .mobile-menu-btn { display: none; background: #7f1d1d; border-color: #ef4444; color: #fecaca; }
  .desktop-actions { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; margin-top: 10px; }
  .shifted-order-bar { display: flex; justify-content: flex-end; align-items: center; gap: 10px; margin-bottom: 12px; padding: 10px 14px; background: #141b2d; border: 1px solid #35476e; border-radius: 10px; max-width: 920px; }
  .missing-notice { padding: 6px 10px; border-radius: 7px; background: rgba(245, 97, 97, 0.14); border: 1px solid rgba(245, 97, 97, 0.42); color: #ff9c9c; font-size: 12px; }
  @media (max-width: 768px) {
    .desktop-actions { display: none !important; }
    .shifted-order-bar { display: none !important; }
    .mobile-menu-btn { display: inline-flex; align-items: center; gap: 6px; margin-top: 8px; }
  }
</style>
</head>
<body>
  <h1>
    Workshop Demo Store
    <span id="variant-badge" data-testid="variant-badge" class="pill">branch: __VARIANT__</span>
    <span id="viewport-badge" data-testid="viewport-badge" class="pill ls">viewport: desktop</span>
    <span id="persona-badge" class="pill">/me: (guest)</span>
    <span id="storage-badge" class="pill ls">localStorage: pending</span>
  </h1>
  <p class="sub">Synthetic local fixture &middot; Desktop breakpoint stays active above 768px; Split personas isolate cookie + localStorage; drag <strong>POST /api/save</strong> past <strong>GET /api/list</strong> on the Time Strip to reproduce races.</p>
  <button id="mobile-menu-btn" class="mobile-menu-btn" type="button">&#9776; Mobile Menu (Collapsed &le;768px)</button>
  __SHIFTED_BAR__

  <div class="card" data-component="RaceControlCard">
    <label for="note-input">Order Note (editable input)</label>
    <input id="note-input" type="text" value="v2-fresh" placeholder="Type a synthetic note..." autocomplete="off">
    <div class="desktop-actions">
      <button id="race-btn" data-testid="save-refetch-btn" class="race" type="button">Save + Refetch</button>
      <button id="race20-btn" type="button">Run 20x Race</button>
      __INLINE_ORDER_BTN__
      <button id="save-btn" type="button">Save Note (XHR)</button>
      <button id="list-btn" type="button">Refresh Orders</button>
      <a id="orders-link" data-testid="orders-link" data-source="OrdersNavLink" href="/orders" style="color:#8fb4ff;font-size:12px;margin-left:6px;">View Orders History</a>
      <span id="save-status"></span>
    </div>
  </div>

  <div class="card" data-component="RaceMonitorCard">
    <label>Stale-Refetch Race Monitor</label>
    <div class="row" style="margin-top:0;">
      <span id="race-status" data-testid="race-status" class="pill synced">SYNCED</span>
      <span id="health-status" class="pill">health: idle</span>
      <span id="clock-readout" class="pill">clock: live</span>
    </div>
    <div class="kv">
      <span>Rendered UI note: <strong id="rendered-note" data-testid="rendered-note">v1-initial</strong></span>
      <span>Server committed: <strong id="committed-note" data-testid="committed-note">v1-initial</strong></span>
      <span>POST /api/save count: <strong id="save-count">0</strong></span>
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

<script src="/app.js" defer></script>
</body>
</html>
"""

APP_JS = """(() => {
  const countEl = document.getElementById('order-count');
  const metaEl = document.getElementById('order-meta');
  const listEl = document.getElementById('order-list');
  const noteEl = document.getElementById('note-input');
  const saveEl = document.getElementById('save-status');
  const personaEl = document.getElementById('persona-badge');
  const storageEl = document.getElementById('storage-badge');
  const renderedEl = document.getElementById('rendered-note');
  const committedEl = document.getElementById('committed-note');
  const saveCountEl = document.getElementById('save-count');
  const raceStatusEl = document.getElementById('race-status');
  const healthEl = document.getElementById('health-status');
  const clockEl = document.getElementById('clock-readout');

  let renderedNote = 'v1-initial';
  let committedNote = 'v1-initial';
  const SEQUENCE_TOKEN_GUARD = __SEQ_GUARD__;
  const ORDER_IDEMPOTENCY_GUARD = __ORDER_GUARD__;
  let latestSaveSeq = 0;
  let orderInFlight = false;
  let orderClickSeq = 0;

  const viewportEl = document.getElementById('viewport-badge');
  const updateViewportBadge = () => {
    if (!viewportEl) return;
    const w = Math.round(window.innerWidth || 0);
    const desktop = w > 768;
    viewportEl.className = desktop ? 'pill ls' : 'pill stale';
    viewportEl.textContent = 'viewport: ' + w + 'px (' + (desktop ? 'desktop' : 'MOBILE COLLAPSED') + ')';
  };
  updateViewportBadge();
  window.addEventListener('resize', updateViewportBadge);

  const updateRaceBadge = () => {
    renderedEl.textContent = renderedNote;
    committedEl.textContent = committedNote;
    if (renderedNote !== committedNote) {
      raceStatusEl.className = 'pill stale';
      raceStatusEl.textContent = 'STALE UI (' + renderedNote + ' != ' + committedNote + ')';
    } else {
      raceStatusEl.className = 'pill synced';
      raceStatusEl.textContent = 'SYNCED (' + renderedNote + ')';
    }
  };

  const updateClockReadout = () => {
    const tz = Intl.DateTimeFormat().resolvedOptions().timeZone || 'local';
    const iso = new Date().toISOString().slice(11, 19);
    const net = navigator.onLine ? 'online' : 'offline';
    clockEl.textContent = iso + ' ' + tz + ' (' + net + ')';
  };
  updateClockReadout();
  window.addEventListener('workshop:chaos', updateClockReadout);
  window.addEventListener('offline', updateClockReadout);
  window.addEventListener('online', updateClockReadout);

  fetch('/me').then(r => r.json()).then(data => {
    personaEl.textContent = '/me: ' + data.user;
    if (!localStorage.getItem('workshop_persona')) {
      localStorage.setItem('workshop_persona', data.user + '-store');
    }
    storageEl.textContent = 'localStorage: ' + localStorage.getItem('workshop_persona');
    countEl.textContent = String(data.orders);
    renderedNote = data.note || 'v1-initial';
    committedNote = data.note || 'v1-initial';
    saveCountEl.textContent = String(data.save_count || 0);
    if (data.orders > 0) metaEl.textContent = data.orders + ' synthetic order(s) recorded';
    updateRaceBadge();
  }).catch(() => {});

  const runSaveAndRefetch = async (nextNote) => {
    const note = nextNote !== undefined ? nextNote : (noteEl.value || 'v2-fresh');
    const saveSeq = ++latestSaveSeq;
    const listSeq = saveSeq - 1;
    // Intentionally fires POST /api/save, GET /api/list, and unrelated GET /api/health concurrently
    // so holding POST /api/save until GET /api/list completes reproduces the stale-refetch race 20/20 times on base.
    const saveP = fetch('/api/save', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ note, seq: saveSeq })
    }).then(r => r.json()).then(data => {
      committedNote = data.saved;
      if (SEQUENCE_TOKEN_GUARD) renderedNote = data.saved;
      saveCountEl.textContent = String(data.save_count || 0);
      saveEl.textContent = 'Committed: ' + data.saved + ' (v' + data.version + ')';
      updateRaceBadge();
      return data;
    });
    const listP = fetch('/api/list').then(r => r.json()).then(data => {
      if (!SEQUENCE_TOKEN_GUARD || listSeq >= latestSaveSeq) renderedNote = data.note;
      listEl.innerHTML = '';
      for (const o of data.orders) {
        const li = document.createElement('li');
        li.textContent = '#' + o.id + ' ' + o.item + ' — ' + o.note;
        listEl.appendChild(li);
      }
      updateRaceBadge();
      return data;
    });
    const healthP = fetch('/api/health').then(r => r.json()).then(h => {
      healthEl.textContent = 'health: ' + (h.ok ? '200 ok' : 'err');
      return h;
    });
    const [saveRes, listRes, healthRes] = await Promise.all([saveP, listP, healthP]);
    const stats = window.__workshopStats ? window.__workshopStats() : { pending: 0, activeTimers: 0 };
    return { renderedNote, committedNote, stale: renderedNote !== committedNote, healthOk: !!healthRes.ok, saveCount: saveRes.save_count, listVersion: listRes.version, pending: stats.pending, activeTimers: stats.activeTimers };
  };
  window.__demoRunRace = runSaveAndRefetch;

  const runTwentyRace = async () => {
    let staleCount = 0;
    let healthCount = 0;
    let leaks = 0;
    for (let i = 0; i < 20; i++) {
      await fetch('/api/reset', { method: 'POST' });
      const res = await runSaveAndRefetch('v2-fresh');
      if (res.stale && res.renderedNote === 'v1-initial' && res.committedNote === 'v2-fresh') staleCount++;
      if (res.healthOk) healthCount++;
      if (res.pending !== 0 || res.activeTimers !== 0) leaks++;
    }
    raceStatusEl.className = staleCount === 20 && leaks === 0 ? 'pill stale' : 'pill synced';
    raceStatusEl.textContent = 'STALE UI ' + staleCount + '/20 (health ' + healthCount + '/20, leaks ' + leaks + ')';
    return { staleCount, healthCount, leaks };
  };
  window.__demoRun20 = runTwentyRace;

  document.getElementById('race-btn').addEventListener('click', () => { runSaveAndRefetch(); });
  document.getElementById('race20-btn').addEventListener('click', () => { runTwentyRace(); });

  const orderBtn = document.getElementById('order-btn');
  if (orderBtn) {
    orderBtn.addEventListener('click', () => {
      if (ORDER_IDEMPOTENCY_GUARD && orderInFlight) return;
      const note = noteEl.value || 'Widget Alpha';
      const reqSeq = ++orderClickSeq;
      const idemKey = ORDER_IDEMPOTENCY_GUARD ? ('idem-order-' + reqSeq) : '';
      orderInFlight = true;
      let done = false;
      const submitOrder = (attempt) => {
        const headers = { 'Content-Type': 'application/json' };
        if (idemKey) headers['X-Idempotency-Key'] = idemKey;
        return fetch('/api/order', {
          method: 'POST',
          headers,
          body: JSON.stringify({ item: 'Widget Alpha', note, attempt, idempotency_key: idemKey })
        }).then(r => r.json()).then(data => {
          done = true;
          orderInFlight = false;
          countEl.textContent = String(data.count);
          metaEl.textContent = 'Last order #' + data.order.id + ': ' + data.order.item + ' (' + data.order.note + ') [' + data.count + ' total]';
        }).catch(() => { orderInFlight = false; });
      };
      submitOrder(1);
      // Under response-hold schedules, base retries without an idempotency key (producing 2 orders);
      // fix deduplicates via X-Idempotency-Key and in-flight guard (producing 1 order).
      if (!ORDER_IDEMPOTENCY_GUARD) {
        setTimeout(() => { if (!done) submitOrder(2); }, 90);
      }
    });
  }

  document.getElementById('save-btn').addEventListener('click', () => {
    const xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/save');
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.addEventListener('load', () => {
      try {
        const data = JSON.parse(xhr.responseText);
        committedNote = data.saved;
        saveCountEl.textContent = String(data.save_count || 0);
        saveEl.textContent = 'Saved: ' + data.saved;
        updateRaceBadge();
      } catch (_) {}
    });
    xhr.send(JSON.stringify({ note: noteEl.value || '' }));
  });

  document.getElementById('list-btn').addEventListener('click', () => {
    fetch('/api/list').then(r => r.json()).then(data => {
      renderedNote = data.note;
      listEl.innerHTML = '';
      for (const o of data.orders) {
        const li = document.createElement('li');
        li.textContent = '#' + o.id + ' ' + o.item + ' — ' + o.note;
        listEl.appendChild(li);
      }
      updateRaceBadge();
    });
  });
})();
"""


class DemoServer(http.server.ThreadingHTTPServer):
    allow_reuse_address = True

    def __init__(self, addr):
        super().__init__(addr, DemoHandler)
        self.personas = {}

    def state_for(self, user):
        return self.personas.setdefault(user, {"orders": [], "note": "v1-initial", "version": 1, "save_count": 0, "idem": {}})

    def render_html(self):
        order_btn = '<button id="order-btn" data-testid="place-order-btn" data-key="checkout.placeOrder" aria-label="Place Order" class="primary" type="button">Place Order</button>'
        if HIDE_ORDER_BUTTON:
            shifted_bar = ""
            inline_btn = '<span id="missing-order-notice" data-testid="missing-order-notice" class="missing-notice">Place Order removed on this branch (moved to /checkout-v2)</span>'
        elif SHIFTED_LAYOUT:
            shifted_bar = (
                '<div id="shifted-order-bar" class="shifted-order-bar" data-component="ShiftedCheckoutBar">'
                '<span class="pill synced">PR Shifted Layout &middot; Idempotency Guard ON</span>'
                + order_btn
                + "</div>"
            )
            inline_btn = ""
        else:
            shifted_bar = ""
            inline_btn = order_btn
        return (
            HTML_PAGE
            .replace("__VARIANT__", VARIANT_LABEL)
            .replace("__SHIFTED_BAR__", shifted_bar)
            .replace("__INLINE_ORDER_BTN__", inline_btn)
        )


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

    def _parse_traceparent(self):
        tp = (self.headers.get("traceparent") or "").strip()
        parts = tp.split("-")
        if len(parts) == 4 and parts[0] == "00" and len(parts[1]) == 32 and len(parts[2]) == 16:
            return parts[1].lower(), parts[2].lower()
        return "", ""

    def _emit_otel(self, method, route, status, func_name, lineno, sql_stmt, table, t0_ns):
        if os.environ.get("OTEL_TRACES_EXPORTER", "").strip().lower() != "otlp":
            return
        endpoint = os.environ.get("OTEL_EXPORTER_OTLP_ENDPOINT", "").strip().rstrip("/")
        if not endpoint:
            return
        trace_id, parent_id = self._parse_traceparent()
        if not trace_id:
            return
        req_span = secrets.token_hex(8)
        sql_span = secrets.token_hex(8)
        t1_ns = max(time.time_ns(), t0_ns + 1_200_000)
        sql_t0 = t0_ns + 300_000
        sql_t1 = max(t1_ns - 200_000, sql_t0 + 400_000)
        spans = [
            {
                "traceId": trace_id,
                "spanId": req_span,
                "parentSpanId": parent_id,
                "name": f"{method} {route}",
                "startTimeUnixNano": str(t0_ns),
                "endTimeUnixNano": str(t1_ns),
                "attributes": [
                    {"key": "http.method", "value": {"stringValue": method}},
                    {"key": "http.route", "value": {"stringValue": route}},
                    {"key": "http.status_code", "value": {"intValue": str(status)}},
                    {"key": "code.filepath", "value": {"stringValue": "scripts/workshop/fixtures/workshop-demo/server.py"}},
                    {"key": "code.lineno", "value": {"intValue": str(lineno)}},
                    {"key": "code.function", "value": {"stringValue": func_name}},
                ],
            }
        ]
        if sql_stmt:
            spans.append(
                {
                    "traceId": trace_id,
                    "spanId": sql_span,
                    "parentSpanId": req_span,
                    "name": f"SQL {table}",
                    "startTimeUnixNano": str(sql_t0),
                    "endTimeUnixNano": str(sql_t1),
                    "attributes": [
                        {"key": "db.system", "value": {"stringValue": "sqlite"}},
                        {"key": "db.sql.table", "value": {"stringValue": table}},
                        {"key": "db.statement", "value": {"stringValue": sql_stmt}},
                        {"key": "code.filepath", "value": {"stringValue": "scripts/workshop/fixtures/workshop-demo/server.py"}},
                        {"key": "code.lineno", "value": {"intValue": str(lineno)}},
                        {"key": "code.function", "value": {"stringValue": func_name}},
                    ],
                }
            )
        headers = {"Content-Type": "application/json"}
        raw_hdrs = os.environ.get("OTEL_EXPORTER_OTLP_HEADERS", "")
        for part in raw_hdrs.split(","):
            if "=" in part:
                k, v = part.split("=", 1)
                if k.strip():
                    headers[k.strip()] = v.strip()
        payload = json.dumps({"resourceSpans": [{"scopeSpans": [{"spans": spans}]}]}).encode("utf-8")
        req = urllib.request.Request(f"{endpoint}/v1/traces", data=payload, headers=headers, method="POST")
        try:
            with urllib.request.urlopen(req, timeout=1.5):
                pass
        except Exception:
            pass

    def _read_json(self):
        length = min(int(self.headers.get("Content-Length", "0") or "0"), 65536)
        raw = self.rfile.read(length) if length > 0 else b"{}"
        try:
            obj = json.loads(raw.decode("utf-8"))
            return obj if isinstance(obj, dict) else {}
        except Exception:
            return {}

    def _handle_ws(self):
        key = (self.headers.get("Sec-WebSocket-Key") or "").strip()
        if not key:
            return self._send(400, "missing Sec-WebSocket-Key", "text/plain")
        accept = base64.b64encode(hashlib.sha1((key + WS_GUID).encode("ascii")).digest()).decode("ascii")
        resp = (
            "HTTP/1.1 101 Switching Protocols\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
        )
        self.connection.sendall(resp.encode("ascii"))
        try:
            while True:
                hdr = self.rfile.read(2)
                if len(hdr) < 2:
                    break
                opcode = hdr[0] & 0x0F
                masked = (hdr[1] & 0x80) != 0
                plen = hdr[1] & 0x7F
                if plen == 126:
                    ext = self.rfile.read(2)
                    if len(ext) < 2:
                        break
                    plen = struct.unpack("!H", ext)[0]
                elif plen == 127:
                    ext = self.rfile.read(8)
                    if len(ext) < 8:
                        break
                    plen = struct.unpack("!Q", ext)[0]
                mask = self.rfile.read(4) if masked else b""
                data = self.rfile.read(plen) if plen > 0 else b""
                if masked and len(mask) == 4:
                    data = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
                if opcode == 8:
                    break
                if opcode in (1, 2):
                    out = b"echo:" + data
                    if len(out) < 126:
                        frame = bytes([0x80 | opcode, len(out)]) + out
                    else:
                        frame = bytes([0x80 | opcode, 126]) + struct.pack("!H", len(out)) + out
                    self.connection.sendall(frame)
        except Exception:
            pass
        self.close_connection = True

    def do_GET(self):
        parsed = urllib.parse.urlsplit(self.path)
        path = parsed.path
        if path == "/ws" and (self.headers.get("Upgrade") or "").lower() == "websocket":
            return self._handle_ws()
        if path == "/":
            return self._send(200, self.server.render_html(), "text/html; charset=utf-8")
        if path == "/orders":
            return self._send(200, "<!doctype html><html><body><h1 data-testid='orders-page'>Orders History</h1><a href='/'>Back</a></body></html>", "text/html; charset=utf-8")
        if path == "/app.js":
            js = APP_JS.replace("__SEQ_GUARD__", "true" if SEQUENCE_TOKEN_GUARD else "false").replace("__ORDER_GUARD__", "true" if ORDER_IDEMPOTENCY_GUARD else "false")
            return self._send(200, js, "application/javascript; charset=utf-8")
        if path == "/login":
            params = urllib.parse.parse_qs(parsed.query)
            raw_user = (params.get("user") or ["guest"])[0]
            user = raw_user if raw_user.isalnum() else "guest"
            cookie = f"workshop_user={user}; Path=/; HttpOnly; SameSite=Lax"
            return self._send(200, self.server.render_html(), "text/html; charset=utf-8", [("Set-Cookie", cookie)])
        if path == "/me":
            user = self._user()
            st = self.server.state_for(user)
            return self._send(
                200,
                json.dumps({"user": user, "orders": len(st["orders"]), "note": st["note"], "version": st["version"], "save_count": st["save_count"]}),
                "application/json",
            )
        if path == "/api/list":
            t0_ns = time.time_ns()
            user = self._user()
            st = self.server.state_for(user)
            self._emit_otel("GET", "/api/list", 200, "DemoHandler.do_GET", 380, f"SELECT id, item, note FROM orders WHERE customer = 'Jane Doe' AND user_key = '{user}'", "orders", t0_ns)
            return self._send(
                200,
                json.dumps({"user": user, "orders": st["orders"], "note": st["note"], "version": st["version"]}),
                "application/json",
            )
        if path == "/api/health":
            return self._send(200, json.dumps({"ok": True}), "application/json")
        if path == "/api/events":
            payload = 'data: {"kind":"tick","seq":1}\n\ndata: {"kind":"tick","seq":2}\n\n'
            return self._send(200, payload, "text/event-stream; charset=utf-8")
        if path == "/api/pixel.gif":
            return self._send(200, PIXEL_GIF, "image/gif")
        self._send(404, json.dumps({"error": "not found"}), "application/json")

    def do_POST(self):
        parsed = urllib.parse.urlsplit(self.path)
        user = self._user()
        st = self.server.state_for(user)
        body = self._read_json()
        if parsed.path == "/api/order":
            t0_ns = time.time_ns()
            idem_key = (self.headers.get("X-Idempotency-Key") or str(body.get("idempotency_key", ""))).strip()
            if ORDER_IDEMPOTENCY_GUARD and idem_key and idem_key in st["idem"]:
                order = st["idem"][idem_key]
            else:
                order = {
                    "id": len(st["orders"]) + 1,
                    "item": str(body.get("item", "Widget Alpha"))[:64],
                    "note": str(body.get("note", ""))[:128],
                }
                st["orders"].append(order)
                if idem_key:
                    st["idem"][idem_key] = order
            sql = f"INSERT INTO orders (customer, item, note, ref_code) VALUES ('Jane Doe', '{order['item']}', '{order['note'] or 's8-pii-sentinel-4419'}', 987654321)"
            self._emit_otel("POST", "/api/order", 200, "DemoHandler.do_POST", 412, sql, "orders", t0_ns)
            return self._send(200, json.dumps({"ok": True, "user": user, "count": len(st["orders"]), "order": order, "variant": VARIANT_LABEL}), "application/json")
        if parsed.path == "/api/save":
            t0_ns = time.time_ns()
            st["note"] = str(body.get("note", ""))[:128]
            st["version"] += 1
            st["save_count"] += 1
            sql = f"UPDATE notes SET body = '{st['note']}', author = 'Jane Doe' WHERE version = {st['version']}"
            self._emit_otel("POST", "/api/save", 200, "DemoHandler.do_POST", 422, sql, "notes", t0_ns)
            return self._send(
                200,
                json.dumps({"ok": True, "user": user, "saved": st["note"], "version": st["version"], "save_count": st["save_count"]}),
                "application/json",
            )
        if parsed.path == "/api/reset":
            st["note"] = "v1-initial"
            st["version"] = 1
            st["save_count"] = 0
            return self._send(200, json.dumps({"ok": True, "user": user, "note": st["note"], "version": st["version"]}), "application/json")
        if parsed.path == "/api/race-check":
            target_note = str(body.get("note", "v2-fresh"))[:128] or "v2-fresh"
            run_idx = int(body.get("run", 1) or 1)
            stale_note = "v1-initial"
            st["note"] = target_note
            st["version"] += 1
            st["save_count"] += 1
            if FLAKY_PASS_LIMIT > 0:
                synced = run_idx <= FLAKY_PASS_LIMIT
                rendered = target_note if synced else stale_note
            elif SEQUENCE_TOKEN_GUARD:
                rendered = target_note
                synced = True
            else:
                rendered = stale_note
                synced = False
            return self._send(200, json.dumps({"ok": True, "synced": synced, "rendered": rendered, "committed": target_note, "assertion": "stale_refetch_synced"}), "application/json")
        self._send(404, json.dumps({"error": "not found"}), "application/json")


def main():
    global ORDER_IDEMPOTENCY_GUARD, SHIFTED_LAYOUT, HIDE_ORDER_BUTTON, VARIANT_LABEL
    if BOOT_CRASH_MESSAGE:
        raise RuntimeError(BOOT_CRASH_MESSAGE)
    parser = argparse.ArgumentParser(description="Synthetic Workshop demo server (127.0.0.1 only)")
    parser.add_argument("--port", type=int, default=int(os.environ.get("PORT", "0")), help="Port on 127.0.0.1 (0 for ephemeral)")
    parser.add_argument("--variant", choices=["base", "fix", "missing-btn"], default=os.environ.get("WORKSHOP_VARIANT", ""), help="Optional Multiverse branch variant override")
    args = parser.parse_args()
    if args.variant == "base":
        VARIANT_LABEL = "base"
        ORDER_IDEMPOTENCY_GUARD = False
        SHIFTED_LAYOUT = False
        HIDE_ORDER_BUTTON = False
    elif args.variant == "fix":
        VARIANT_LABEL = "fix"
        ORDER_IDEMPOTENCY_GUARD = True
        SHIFTED_LAYOUT = True
        HIDE_ORDER_BUTTON = False
    elif args.variant == "missing-btn":
        VARIANT_LABEL = "missing-btn"
        HIDE_ORDER_BUTTON = True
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
