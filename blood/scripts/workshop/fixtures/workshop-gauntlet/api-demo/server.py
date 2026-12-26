#!/usr/bin/env python3
"""Synthetic Archetype 3: Headless Go-style JSON/Webhook API (0 HTML, 0 WebViews, loopback 127.0.0.1).

Demonstrates duplicate-webhook double-insert bug (`IDEMPOTENCY_GUARD = False` on `base` -> `orders_count == 2`)
versus idempotent deduplication (`IDEMPOTENCY_GUARD = True` on `fix` -> `orders_count == 1`), plus local OTel
span emission with SQL literal scrubbing.
"""
import argparse, http.server, json, os, secrets, signal, time, urllib.parse, urllib.request

IDEMPOTENCY_GUARD = False
FLAKY_PASS_LIMIT = 0
BOOT_CRASH_MESSAGE = ""

INVOICES = []
SEEN_EVENTS = set()


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args): pass

    def _send(self, code, payload):
        raw = json.dumps(payload).encode()
        self.send_response(code); self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(raw)))
        self.end_headers(); self.wfile.write(raw)

    def _emit_otel(self, method, route, status, sql, table, t0_ns):
        endpoint = os.environ.get("OTEL_EXPORTER_OTLP_ENDPOINT", "").strip()
        if not endpoint or os.environ.get("OTEL_TRACES_EXPORTER", "").strip().lower() == "none": return
        tp = self.headers.get("traceparent", "").strip(); parts = tp.split("-")
        tid = parts[1].lower() if len(parts) == 4 and len(parts[1]) == 32 else secrets.token_hex(16)
        root_sid, db_sid, now_ns = secrets.token_hex(8), secrets.token_hex(8), time.time_ns()
        hdrs = {"Content-Type": "application/json"}
        for item in os.environ.get("OTEL_EXPORTER_OTLP_HEADERS", "").split(","):
            if "=" in item: k, v = item.split("=", 1); hdrs[k.strip()] = v.strip()
        body = {"resourceSpans": [{"scopeSpans": [{"spans": [
            {"traceId": tid, "spanId": root_sid, "name": f"{method} {route}", "startTimeUnixNano": str(t0_ns), "endTimeUnixNano": str(now_ns), "attributes": [
                {"key": "http.request.method", "value": {"stringValue": method}}, {"key": "http.route", "value": {"stringValue": route}},
                {"key": "http.response.status_code", "value": {"intValue": str(status)}},
                {"key": "code.filepath", "value": {"stringValue": "scripts/workshop/fixtures/workshop-gauntlet/api-demo/server.py"}},
                {"key": "code.lineno", "value": {"intValue": "56"}}, {"key": "code.function", "value": {"stringValue": "handle_invoice_webhook"}},
            ]},
            {"traceId": tid, "spanId": db_sid, "parentSpanId": root_sid, "name": f"SQL INSERT {table}", "startTimeUnixNano": str(t0_ns + 100000), "endTimeUnixNano": str(now_ns), "attributes": [
                {"key": "db.statement", "value": {"stringValue": sql}}, {"key": "db.sql.table", "value": {"stringValue": table}},
            ]},
        ]}]}]}
        try:
            req = urllib.request.Request(endpoint.rstrip("/") + "/v1/traces", data=json.dumps(body).encode(), headers=hdrs, method="POST")
            with urllib.request.urlopen(req, timeout=1.5): pass
        except Exception: pass

    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path)
        if parsed.path == "/api/health": return self._send(200, {"ok": True, "archetype": "api", "surface": "http"})
        if parsed.path == "/api/invoices": return self._send(200, {"ok": True, "orders_count": len(INVOICES), "invoices": INVOICES})
        self._send(404, {"error": "not found"})

    def do_POST(self):
        parsed = urllib.parse.urlparse(self.path)
        n = int(self.headers.get("Content-Length", "0") or 0)
        body = json.loads((self.rfile.read(n) if n > 0 else b"{}").decode() or "{}")
        if parsed.path == "/webhooks/invoice":
            t0_ns = time.time_ns()
            event_id = str(body.get("event_id", "evt_syn_001"))[:64]
            amount = int(body.get("amount_cents", 4900) or 4900)
            run_idx = int(body.get("run", 1) or 1)
            guard = (run_idx <= FLAKY_PASS_LIMIT) if FLAKY_PASS_LIMIT > 0 else IDEMPOTENCY_GUARD
            deduped = False
            if guard and event_id in SEEN_EVENTS:
                deduped = True
            else:
                SEEN_EVENTS.add(event_id)
                INVOICES.append({"id": f"inv_{len(INVOICES) + 1}", "event_id": event_id, "amount_cents": amount})
            sql = f"INSERT INTO invoices (event_id, customer, amount_cents) VALUES ('{event_id}', 'Synthetic PII Sentinel 5510', {amount})"
            self._emit_otel("POST", "/webhooks/invoice", 200, sql, "invoices", t0_ns)
            return self._send(200, {"ok": True, "event_id": event_id, "deduplicated": deduped, "orders_count": len(INVOICES), "invoice_id": INVOICES[-1]["id"]})
        if parsed.path == "/api/reset":
            INVOICES.clear(); SEEN_EVENTS.clear()
            return self._send(200, {"ok": True, "orders_count": 0})
        self._send(404, {"error": "not found"})


def main():
    if BOOT_CRASH_MESSAGE: raise RuntimeError(BOOT_CRASH_MESSAGE)
    p = argparse.ArgumentParser(); p.add_argument("--port", type=int, default=int(os.environ.get("PORT", "0"))); args = p.parse_args()
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    signal.signal(signal.SIGTERM, lambda *_: os._exit(0))
    print(f"http://127.0.0.1:{srv.server_address[1]}", flush=True)
    srv.serve_forever()


if __name__ == "__main__": main()
