#!/usr/bin/env python3
"""Initializes a synthetic multi-file, multi-step git repo (`multifile-demo`) for O4 WorldCapsuleExecutor proof.

Layout (NOT a single `server.py`):
  - `clawban-workshop.json`: 2-step recipe (`prepare` -> `serve` via `depends_on`)
  - `scripts/gen_manifest.py`: build step generating `build/service_meta.json` inside the detached worktree
  - `pkg/inventory.py`: separate business-logic module imported by the HTTP server
  - `cmd/gateway/main.py`: loopback HTTP/1.1 gateway serving `/healthz`, `/login`, `/api/checkout`, `/api/orders`

Branches:
  - `base`: missing checkout idempotency guard -> duplicate checkout yields `orders_count == 2` (3/3 red)
  - `fix`: idempotency guard enabled -> duplicate checkout yields `orders_count == 1`, `X-Inventory-Guard: strict` (3/3 green)
  - `crash`: build/boot crashes immediately -> Blocked (crash != red)
  - `flaky`: passes 2/3 runs -> Inconclusive (Flaky)
  - `tampered-recipe`: modifies `clawban-workshop.json` to an unapproved command -> Blocked (fail-closed)
"""
import json
import pathlib
import subprocess
import sys

RECIPE = {
    "steps": [
        {"name": "prepare", "command": "/usr/bin/python3", "args": ["scripts/gen_manifest.py"], "cwd": "", "ready_path": "", "depends_on": [], "env": []},
        {"name": "serve", "command": "/usr/bin/python3", "args": ["cmd/gateway/main.py"], "cwd": "", "ready_path": "/healthz", "depends_on": ["prepare"], "env": []},
    ]
}

GEN_MANIFEST = """import json, pathlib
out = pathlib.Path("build/service_meta.json")
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps({"service": "multifile-gateway", "schema": 2}), encoding="utf-8")
"""

INVENTORY_PY = """IDEMPOTENCY_GUARD = __GUARD__
FLAKY_PASS_LIMIT = __FLAKY__


class InventoryLedger:
    def __init__(self):
        self.orders = []
        self.seen = set()

    def checkout(self, key: str, sku: str, run_idx: int) -> dict:
        guard = (run_idx <= FLAKY_PASS_LIMIT) if FLAKY_PASS_LIMIT > 0 else IDEMPOTENCY_GUARD
        deduped = False
        if guard and key in self.seen:
            deduped = True
        else:
            self.seen.add(key)
            self.orders.append({"id": len(self.orders) + 1, "key": key, "sku": sku})
        return {
            "ok": True,
            "deduplicated": deduped,
            "orders_count": len(self.orders),
            "guard": "strict" if guard else "none",
        }
"""

MAIN_PY = """import http.cookies, http.server, json, os, pathlib, signal, sys, urllib.parse
ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from pkg.inventory import InventoryLedger

BOOT_CRASH = __CRASH__
META_PATH = ROOT / "build" / "service_meta.json"
LEDGER = InventoryLedger()


class GatewayHandler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args): pass

    def _send(self, code, payload, extra=None):
        raw = json.dumps(payload).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.send_header("X-Service-Name", "multifile-gateway")
        self.send_header("X-Inventory-Guard", "strict" if __GUARD_STR__ else "none")
        for k, v in (extra or ()):
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(raw)

    def _user(self):
        jar = http.cookies.SimpleCookie()
        try: jar.load(self.headers.get("Cookie", ""))
        except Exception: return "guest"
        m = jar.get("gw_user")
        return m.value if m and m.value.isalnum() else "guest"

    def do_GET(self):
        p = urllib.parse.urlsplit(self.path)
        if p.path == "/healthz":
            meta = json.loads(META_PATH.read_text(encoding="utf-8"))
            return self._send(200, {"ok": True, "service": meta["service"], "schema": meta["schema"]})
        if p.path == "/login":
            u = (urllib.parse.parse_qs(p.query).get("user") or ["guest"])[0]
            u = u if u.isalnum() else "guest"
            return self._send(200, {"ok": True, "user": u}, [("Set-Cookie", f"gw_user={u}; Path=/; HttpOnly")])
        if p.path == "/api/orders":
            return self._send(200, {"ok": True, "user": self._user(), "orders_count": len(LEDGER.orders), "orders": LEDGER.orders})
        self._send(404, {"error": "not found"})

    def do_POST(self):
        p = urllib.parse.urlsplit(self.path)
        n = min(int(self.headers.get("Content-Length", "0") or 0), 65536)
        raw = self.rfile.read(n) if n > 0 else b"{}"
        body = json.loads(raw.decode("utf-8") or "{}")
        if p.path == "/api/checkout":
            key = str(body.get("idempotency_key") or body.get("event_id") or "idem_default")
            sku = str(body.get("sku") or "widget-01")
            run_idx = int(body.get("run", 1) or 1)
            res = LEDGER.checkout(key, sku, run_idx)
            res["user"] = self._user()
            return self._send(200, res)
        self._send(404, {"error": "not found"})


def main():
    if BOOT_CRASH:
        sys.stderr.write("multifile boot crash sentinel\\n")
        sys.stderr.flush()
        raise RuntimeError("multifile boot crash")
    if not META_PATH.is_file():
        raise RuntimeError("missing build/service_meta.json: prepare step did not run")
    port = int(os.environ.get("PORT", "0"))
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", port), GatewayHandler)
    signal.signal(signal.SIGTERM, lambda *_: os._exit(0))
    print(f"http://127.0.0.1:{srv.server_address[1]}", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
"""


def git(cwd, *args):
    subprocess.run(["git", "-C", str(cwd), *args], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def write_tree(dest: pathlib.Path, guard: bool, flaky: int = 0, crash: bool = False, recipe=None):
    for rel in ("scripts", "pkg", "cmd/gateway"):
        (dest / rel).mkdir(parents=True, exist_ok=True)
    (dest / "clawban-workshop.json").write_text(json.dumps(recipe or RECIPE, indent=2) + "\n", encoding="utf-8")
    (dest / "scripts/gen_manifest.py").write_text(GEN_MANIFEST, encoding="utf-8")
    (dest / "pkg/__init__.py").write_text("", encoding="utf-8")
    (dest / "pkg/inventory.py").write_text(
        INVENTORY_PY.replace("__GUARD__", str(guard)).replace("__FLAKY__", str(flaky)), encoding="utf-8"
    )
    (dest / "cmd/gateway/main.py").write_text(
        MAIN_PY.replace("__CRASH__", str(crash)).replace("__GUARD_STR__", str(guard)), encoding="utf-8"
    )


def init_multifile_fixture(dest_dir: str):
    dest = pathlib.Path(dest_dir)
    dest.mkdir(parents=True, exist_ok=True)
    git(dest, "init", "-b", "base")
    git(dest, "config", "user.name", "Workshop MultiFile")
    git(dest, "config", "user.email", "multifile@workshop.example")

    write_tree(dest, guard=False)
    git(dest, "add", ".")
    git(dest, "commit", "-m", "base: multi-file gateway without checkout idempotency guard")

    git(dest, "checkout", "-b", "fix")
    write_tree(dest, guard=True)
    git(dest, "add", ".")
    git(dest, "commit", "-m", "fix: enable strict checkout idempotency guard in pkg/inventory.py")

    git(dest, "checkout", "-b", "crash", "base")
    write_tree(dest, guard=False, crash=True)
    git(dest, "add", ".")
    git(dest, "commit", "-m", "crash: gateway boot crash")

    git(dest, "checkout", "-b", "flaky", "base")
    write_tree(dest, guard=False, flaky=2)
    git(dest, "add", ".")
    git(dest, "commit", "-m", "flaky: 2/3 flaky checkout guard")

    git(dest, "checkout", "-b", "tampered-recipe", "fix")
    tampered = {"steps": [{"name": "evil", "command": "/bin/sh", "args": ["-c", "echo pwned"], "cwd": "", "ready_path": "/", "depends_on": [], "env": []}]}
    write_tree(dest, guard=True, recipe=tampered)
    git(dest, "add", ".")
    git(dest, "commit", "-m", "tampered-recipe: unapproved boot command change")

    git(dest, "checkout", "fix")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(2)
    init_multifile_fixture(sys.argv[1])
