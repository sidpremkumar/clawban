#!/bin/sh
# Build a Release copy of Clawban and install it in ~/Applications.
set -eu
cd "$(dirname "$0")/.."
command -v cargo >/dev/null || { echo "Install Rust first: https://rustup.rs" >&2; exit 1; }
IDENTITY=$(sed -n 's/^ *CODE_SIGN_IDENTITY: *"\(.*\)"$/\1/p' project.yml | head -1)
TEAM=$(sed -n 's/^ *DEVELOPMENT_TEAM: *//p' project.yml | head -1)
[ -n "$IDENTITY" ] && [ -n "$TEAM" ] || { echo "error: project.yml names no signing identity" >&2; exit 1; }
if security find-identity -v -p codesigning 2>/dev/null | grep -Fq "$IDENTITY"; then
  # By its SHA-1: the keychain can hold several with that name, and codesign stops at a name that is ambiguous.
  APPLE_SIGN_IDENTITY=$(rust/scripts/signing-identity.py find "$IDENTITY" "$TEAM")
  export APPLE_SIGN_IDENTITY
else
  echo "Note: Apple Development signing identity not found in Keychain; building with ad-hoc signing (-)." >&2
fi
# Without the updater's settings: a build made here is never replaced by an older published one.
CLAWBAN_SHIPPED=1 rust/scripts/bundle-mac.sh
mkdir -p "$HOME/Applications"
# Clawban is the Swift app, clawban the Rune one. The new one waits for the earlier to quit.
pkill -x Clawban 2>/dev/null || true
pkill -x clawban 2>/dev/null || true
rm -rf "$HOME/Applications/Clawban.app"
mv rust/target/bundle/Clawban.app "$HOME/Applications/"
open "$HOME/Applications/Clawban.app"
echo "Installed ~/Applications/Clawban.app"

# Point Claude Code's `clawban` MCP server at the installed bridge: once for the config dir T3 Code's
# Claude provider uses (CLAUDE_CONFIG_DIR) and once for the default Claude config.
BRIDGE="$HOME/Applications/Clawban.app/Contents/MacOS/clawban-mcp"
CLAUDE=""
for c in "$HOME/.local/bin/claude" /opt/homebrew/bin/claude /usr/local/bin/claude; do
  if [ -x "$c" ]; then CLAUDE="$c"; break; fi
done
if [ -n "$CLAUDE" ]; then
  T3_DIR=$(/usr/bin/python3 -I -c '
import json, os, sys
try:
    d = json.load(open(os.path.expanduser("~/.t3/userdata/settings.json")))
    p = d["providerInstances"]["claudeAgent"]["config"]["homePath"]
    print(os.path.expanduser(p.strip()))
except Exception:
    pass
' 2>/dev/null || true)
  if [ -n "$T3_DIR" ]; then
    CLAUDE_CONFIG_DIR="$T3_DIR" "$CLAUDE" mcp remove --scope user clawban >/dev/null 2>&1 || true
    CLAUDE_CONFIG_DIR="$T3_DIR" "$CLAUDE" mcp add --scope user clawban -- "$BRIDGE" >/dev/null \
      && echo "Registered the clawban MCP server for T3 Code (CLAUDE_CONFIG_DIR=$T3_DIR)"
  fi
  "$CLAUDE" mcp remove --scope user clawban >/dev/null 2>&1 || true
  "$CLAUDE" mcp add --scope user clawban -- "$BRIDGE" >/dev/null \
    && echo "Registered the clawban MCP server for Claude Code"
else
  echo "Claude Code's CLI wasn't found; register the bridge from Clawban → Settings → MCP later."
fi

for r in "$HOME/.local/bin/rex" /opt/homebrew/bin/rex /usr/local/bin/rex \
  "$HOME/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"; do
  if [ -x "$r" ]; then
    echo "Rex detected ($r): enable Rex Runtime, hooks, and Codex/agy MCP from Clawban → Settings → Rex Runtime."
    break
  fi
done
