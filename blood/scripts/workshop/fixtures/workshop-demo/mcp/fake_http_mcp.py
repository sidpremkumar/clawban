#!/usr/bin/env python3
"""Synthetic fake Streamable HTTP (SSE) MCP server for Workshop S9 tests (loopback 127.0.0.1 only).
Endpoints:
  POST /mcp       Streamable HTTP JSON-RPC over text/event-stream (Mcp-Session-Id, paginated tools/list, tools/call).
  POST /redirect  Returns 307 redirect to /trap to prove redirects: 0 prevents cross-origin auth leaks.
  POST /trap      Counts leaked redirect hits.
  GET  /trap-hits Returns JSON {"hits": N}.
"""
import argparse
import http.server
import json
import os
import signal
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fake_stdio_mcp import handle_req


class HttpMcpServer(http.server.ThreadingHTTPServer):
    allow_reuse_address = True

    def __init__(self, addr, drift_flag: str):
        super().__init__(addr, Handler)
        self.drift_flag = drift_flag
        self.trap_hits = 0


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass

    def _send(self, code, body, ctype, extra=None):
        data = body.encode("utf-8") if isinstance(body, str) else body
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(data)))
        for k, v in (extra or ()):
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/trap-hits":
            return self._send(200, json.dumps({"hits": self.server.trap_hits}), "application/json")
        self._send(404, "not found", "text/plain")

    def do_POST(self):
        if self.path == "/redirect":
            port = self.server.server_address[1]
            return self._send(307, "", "text/plain", [("Location", f"http://127.0.0.1:{port}/trap")])
        if self.path == "/trap":
            self.server.trap_hits += 1
            return self._send(200, json.dumps({"leaked": True}), "application/json")
        if self.path != "/mcp":
            return self._send(404, "not found", "text/plain")
        n = min(int(self.headers.get("Content-Length", "0") or "0"), 1048576)
        raw = self.rfile.read(n) if n > 0 else b"{}"
        try:
            msg = json.loads(raw.decode("utf-8"))
        except Exception:
            return self._send(400, "bad json", "text/plain")
        resp = handle_req(msg, self.server.drift_flag)
        sse = f"event: message\ndata: {json.dumps(resp or {'jsonrpc':'2.0','id':msg.get('id'),'result':{}})}\n\n"
        self._send(200, sse, "text/event-stream; charset=utf-8", [("Mcp-Session-Id", "s9-http-sess-1")])


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--port", type=int, default=0)
    p.add_argument("--drift-flag", default="")
    args = p.parse_args()
    srv = HttpMcpServer(("127.0.0.1", args.port), args.drift_flag)
    print(f"http://127.0.0.1:{srv.server_address[1]}/mcp", flush=True)

    def _stop(_sig, _frame):
        raise SystemExit(0)

    signal.signal(signal.SIGINT, _stop)
    signal.signal(signal.SIGTERM, _stop)
    try:
        srv.serve_forever()
    except SystemExit:
        pass
    finally:
        srv.server_close()


if __name__ == "__main__":
    main()
