#!/usr/bin/env bash
# scripts/ci-promote-plan.sh — should the push-to-main release (.github/workflows/ci.yml, job "release") also promote
# the newest beta to a release that every copy gets? Prints one word:
#
#   promote   a PR labelled "release" was merged, or a commit has a "Release: stable" line, since the last promotion
#   none      neither
#
# "Since the last promotion" is the commits after the one the latest release names as "Promoted at `sha`" (or, for a
# release made before promotions existed, "Built from `sha`"). So a label is acted on once, and a promotion that
# fails is retried by the next push. Label a PR before merging it; for one already merged, run the workflow by hand
# with "promote" (docs/releasing.md).
#
# Usage: scripts/ci-promote-plan.sh [-v]   (-v explains the decision on stderr)
#   CLAWBAN_RELEASES_REPO  where releases live (default sidpremkumar/clawban). Needs gh (GH_TOKEN works).
#   CLAWBAN_RUNE_RELEASE=1 scripts/rune/promote-release.sh does the promoting. What asks for it is the same: a label or a
#                          commit line, whatever paths the PR changed
set -euo pipefail
cd "$(dirname "$0")/.."
VERBOSE="${1:-}"
REPO=${CLAWBAN_RELEASES_REPO:-sidpremkumar/clawban}
LABEL=release

say() { if [ "$VERBOSE" = "-v" ]; then printf '%s\n' "$@" >&2; fi; }

if [ "${CLAWBAN_RUNE_RELEASE:-}" = 1 ]; then say "CLAWBAN_RUNE_RELEASE is 1: promoting builds of the Rune app (rust/)"; fi
body=$(gh api "repos/$REPO/releases?per_page=30" \
  --jq '[.[] | select(.draft | not) | select(.prerelease | not) | select(.tag_name | startswith("v"))][0].body // ""')
mark=$(sed -n 's/.*Promoted at `\([0-9a-f]*\)`.*/\1/p' <<< "$body" | head -1)
[ -n "$mark" ] || mark=$(sed -n 's/.*Built from `\([0-9a-f]*\)`.*/\1/p' <<< "$body" | head -1)
base=""
[ -n "$mark" ] && base=$(git rev-parse --verify --quiet "$mark^{commit}" || true)
if [ -z "$base" ] || ! git merge-base --is-ancestor "$base" HEAD; then
  # No usable mark: only HEAD's own commit counts, so an old label is never replayed.
  say "Latest release's mark (${mark:-none}) isn't an ancestor of HEAD; looking at HEAD only"
  base=$(git rev-parse --verify --quiet HEAD^ || true)
fi
range=${base:+$base..}HEAD
say "Looking at $range"

# A merged PR with the label whose merge commit is in the range.
while read -r oid number title; do
  [ -n "$oid" ] || continue
  git cat-file -e "$oid^{commit}" 2>/dev/null || continue
  if git merge-base --is-ancestor "$oid" HEAD && { [ -z "$base" ] || ! git merge-base --is-ancestor "$oid" "$base"; }; then
    say "  PR #$number is labelled $LABEL: $title"
    echo promote; exit 0
  fi
done < <(gh pr list --repo "$REPO" --state merged --base main --label "$LABEL" --limit 30 \
  --json number,title,mergeCommit --jq '.[] | select(.mergeCommit != null) | "\(.mergeCommit.oid) \(.number) \(.title)"')

# A commit pushed straight to main that asks for it.
for c in $(git rev-list "$range"); do
  if git log -1 --format=%B "$c" | grep -qiE '^[[:space:]]*release:[[:space:]]*stable'; then
    say "  ${c:0:7} asks for a release: $(git log -1 --format=%s "$c")"
    echo promote; exit 0
  fi
done
say "No PR labelled $LABEL and no \"Release: stable\" commit since the last release"
echo none
