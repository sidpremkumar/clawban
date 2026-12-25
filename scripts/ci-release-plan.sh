#!/bin/bash
# scripts/ci-release-plan.sh — should the push-to-main release (.github/workflows/rune-release.yml)
# publish a new beta build for HEAD? Prints one word:
#
#   release   something the app is built from changed since the last published build
#   none      only docs, tests, design, CI or tooling changed (or every such commit opted out)
#
# It compares HEAD with the commit the newest build, beta or release, was built from (its body says
# "Built from `sha`"), not with the previous push. So pushes that land while a release is running
# collapse into one follow-up release, and a failed release is retried by the next push.
#
# Opt a commit out with "[skip release]" anywhere in its message (or a "Release: none" line).
# Its changes go out with the next build that something else triggers.
# Whether that build also goes to everyone is scripts/ci-promote-plan.sh's call.
#
# Usage: scripts/ci-release-plan.sh [-v]   (-v explains the decision on stderr)
#   CLAWBAN_RELEASES_REPO  where releases live (default sidpremkumar/clawban). Needs gh (GH_TOKEN works).
set -euo pipefail
cd "$(dirname "$0")/.."
VERBOSE="${1:-}"
REPO=${CLAWBAN_RELEASES_REPO:-sidpremkumar/clawban}

# What Clawban.app is built from: rust/, without its docs, tests, dev app and iPhone app, and the scripts that only check or
# release it. Sample data under tests/ or fixtures/ doesn't count, though --demo has some. Extended regexes, matched per file.
APP='^rust/'
NOT_APP='^rust/(docs|goldens|apps/ios|apps/workbench|xtask)/|/(tests|fixtures|examples)/|(/|_)tests\.rs$|/(testing|goldens)\.rs$|^rust/clippy\.toml$'
# Not every .md: what the captain and the minion are told is compiled in.
NOT_APP+='|/(README|AGENTS)\.md$'
NOT_APP+='|^rust/scripts/(check|check-layout|gen-test-map|update-lab|lab-signing|lab-data|render-tour-video|sparkle|build-ios-xcframework)\.sh$'
NOT_APP+='|^rust/scripts/(ed25519\.(swift|sh)$|signing-identity\.sh$|xtask\.sh$|sparkle-host/)'
# With the word "on" in blood/pack/switch it is about the app in blood/ instead, and what that one is built from. A change of the
# switch itself counts, and so does another Blood (blood/pack/toolchain.sh).
if [ "$(cat blood/pack/switch 2>/dev/null || true)" = on ]; then
  APP='^blood/'
  NOT_APP='^blood/(docs|proofs|spikes|scripts|ios)/|/samples/|_tests\.blood$'
  NOT_APP+='|^blood/(.*/)?(README|AGENTS|PLAN)\.md$|^blood/(.*/)?\.gitignore$|^blood/pack/(check\.(py|sh)|(publish|promote|feed|certificate|notes|appcast|ed25519)\.sh|ed25519\.swift)$'
fi

say() { if [ "$VERBOSE" = "-v" ]; then printf '%s\n' "$@" >&2; fi; }

last=$(gh api "repos/$REPO/releases?per_page=30" 2>/dev/null \
  --jq '[.[] | select(.draft | not) | select(.tag_name | startswith("v"))][0].body // ""' \
  | sed -n 's/.*Built from `\([0-9a-f]*\)`.*/\1/p' | head -1 || true)
base=""
if [ -n "$last" ]; then
  base=$(git rev-parse --verify --quiet "$last^{commit}" || true)
  if [ -n "$base" ] && ! git merge-base --is-ancestor "$base" HEAD; then base=""; fi
fi
if [ -z "$base" ]; then
  say "Newest build's commit (${last:-none found}) isn't an ancestor of HEAD → release"
  echo release; exit 0
fi
say "Newest build was built from ${base:0:7}; HEAD is $(git rev-parse --short HEAD)"

for c in $(git rev-list --no-merges "$base..HEAD"); do
  # Capture first: `… | grep -q` exits early, and SIGPIPE + pipefail reads as "no match".
  files=$(git diff-tree --no-commit-id --name-only -r "$c")
  app_files=$(printf '%s\n' "$files" | /usr/bin/grep -E "$APP" | /usr/bin/grep -Ev "$NOT_APP" || true)
  [ -n "$app_files" ] || continue
  msg=$(git log -1 --format=%B "$c")
  if printf '%s\n' "$msg" | /usr/bin/grep -iF '[skip release]' >/dev/null || printf '%s\n' "$msg" | /usr/bin/grep -iE '^[[:space:]]*release:[[:space:]]*none' >/dev/null; then
    say "  ${c:0:7} changes the app but opts out: $(git log -1 --format=%s "$c")"
    continue
  fi
  say "  ${c:0:7} changes the app: $(git log -1 --format=%s "$c")"
  echo release; exit 0
done
say "Nothing the app is built from changed (or every such commit opted out)"
echo none
