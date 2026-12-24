#!/bin/bash
# Which plain http addresses App Transport Security lets a real app bundle request, for each setting of its Info.plist.
# Makes throwaway bundles with an id of their own in a temporary folder, and only talks to this Mac.
set -euo pipefail
cd "$(dirname "$0")"
LAB=$(mktemp -d)
trap 'kill "${SERVER:-}" 2>/dev/null || true; rm -rf "$LAB"' EXIT
blood build -o "$LAB/probe" >/dev/null
echo "macOS $(sw_vers -productVersion), SDK $(xcrun --show-sdk-version)"

# This Mac's own address on its network, which stands in for a Grafana there. Never printed.
LAN=$(ipconfig getifaddr "$(route -n get default | awk '/interface:/ {print $2}')")
mkfifo "$LAB/port"
/usr/bin/python3 -I - "$LAN" >"$LAB/port" 2>/dev/null <<'PY' &
import http.server, socketserver, sys, threading
class Hello(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Length", "0")
        self.end_headers()
here = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Hello)
there = http.server.ThreadingHTTPServer((sys.argv[1], here.server_port), Hello)
print(here.server_port, flush=True)
threading.Thread(target=there.serve_forever, daemon=True).start()
here.serve_forever()
PY
SERVER=$!
disown
read -r PORT <"$LAB/port"

bundle() { # <NSAppTransportSecurity as JSON, or nothing>
  rm -rf "$LAB/Probe.app"
  mkdir -p "$LAB/Probe.app/Contents/MacOS"
  cp "$LAB/probe" "$LAB/Probe.app/Contents/MacOS/probe"
  local plist="$LAB/Probe.app/Contents/Info.plist"
  plutil -create xml1 "$plist"
  plutil -insert CFBundleIdentifier -string "example.ats-lab.$RANDOM" "$plist"
  plutil -insert CFBundleExecutable -string probe "$plist"
  plutil -insert CFBundlePackageType -string APPL "$plist"
  if [ -n "$1" ]; then plutil -insert NSAppTransportSecurity -json "$1" "$plist"; fi
  codesign --force --sign - "$LAB/Probe.app" 2>/dev/null
}

try() { # <title> <NSAppTransportSecurity as JSON>
  bundle "$2"
  echo "$1"
  local host
  for host in 127.0.0.1 localhost "$LAN" "$(scutil --get LocalHostName).local" grafana.localhost grafana.invalid; do
    local shown=$host
    case $host in "$LAN") shown="this Mac's network number" ;; *.local) shown="this Mac's .local name" ;; esac
    printf '  %-28s %s\n' "$shown" "$("$LAB/Probe.app/Contents/MacOS/probe" "http://$host:$PORT/" 2>&1)"
  done
}

LOAD='{"NSExceptionAllowsInsecureHTTPLoads": true, "NSIncludesSubdomains": true}'
echo "No bundle: the bare program"
printf '  %-28s %s\n' grafana.invalid "$("$LAB/probe" "http://grafana.invalid:$PORT/" 2>&1)"
try "Bundle, no exception" ""
try "NSAllowsLocalNetworking" '{"NSAllowsLocalNetworking": true}'
try "NSExceptionDomains, the names localhost and invalid" "{\"NSExceptionDomains\": {\"localhost\": $LOAD, \"invalid\": $LOAD}}"
try "NSExceptionDomains, this Mac's network number" "{\"NSExceptionDomains\": {\"$LAN\": $LOAD}}"
try "NSAllowsArbitraryLoads" '{"NSAllowsArbitraryLoads": true}'
try "NSAllowsArbitraryLoads and NSAllowsLocalNetworking" '{"NSAllowsArbitraryLoads": true, "NSAllowsLocalNetworking": true}'
