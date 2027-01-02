#!/bin/bash
# scripts/ci-release-plan.sh — should the push-to-main release (.github/workflows/release.yml)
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

# What Clawban.app is built from: blood/, without its docs, tests, samples and iPhone app, and the scripts that only check or
# release it. Another Blood (blood/pack/toolchain.sh) counts. Extended regexes, matched per file.
APP='^blood/'
NOT_APP='^blood/(docs|scripts|ios)/|/samples/|_tests\.blood$'
# Of the link to the iPhone only clawban-gate is in the app.
NOT_APP+='|^blood/link/(relay/|Tests/|trial-app/|Sources/link-trial/|check\.sh$)'
NOT_APP+='|^blood/(.*/)?(README|AGENTS|PLAN)\.md$|^blood/(.*/)?\.gitignore$|^blood/blood-lint\.json$|^blood/pack/(check\.(py|sh)|(publish|promote|feed|certificate|notes|appcast|ed25519)\.sh|ed25519\.swift|(first-beta|release)\.txt)$'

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
feed=$(gh api "repos/$REPO/releases/tags/beta-feed" --jq 'any(.assets[]; .name == "appcast.xml")' 2>/dev/null || true)
if [ "$feed" = false ]; then
  say "beta-feed has no appcast.xml → release"
  echo release; exit 0
fi
say "Nothing the app is built from changed (or every such commit opted out)"
echo none
