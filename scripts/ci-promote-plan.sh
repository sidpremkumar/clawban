#!/bin/bash
# scripts/ci-promote-plan.sh — should the push-to-main release (.github/workflows/release.yml) also promote
# the newest beta to a release that every copy gets? Prints one word:
#
#   promote   a PR labelled "release" was merged, or a commit has a "Release: stable" line, since the last promotion
#   none      neither
#
# "Since the last promotion" is the commits after the one the latest release names as "Promoted at `sha`" (or, for a
# release made before promotions existed, "Built from `sha`"). So a label is acted on once, and a promotion that
# fails is retried by the next push. Label a PR before merging it; for one already merged, push a commit with a
# "Release: stable" line (docs/releasing.md).
#
# Usage: scripts/ci-promote-plan.sh [-v]   (-v explains the decision on stderr)
#   CLAWBAN_RELEASES_REPO  where releases live (default sidpremkumar/clawban). Needs gh (GH_TOKEN works).
# blood/pack/promote.sh does the promoting. Whatever paths the PR changed, a label or a commit line asks for it.
set -euo pipefail
cd "$(dirname "$0")/.."
VERBOSE="${1:-}"
REPO=${CLAWBAN_RELEASES_REPO:-sidpremkumar/clawban}
LABEL=release

say() { if [ "$VERBOSE" = "-v" ]; then printf '%s\n' "$@" >&2; fi; }

# Asked for by name: with a beta per merge, a list of the newest builds soon doesn't reach back to it.
body=$(gh api "repos/$REPO/releases/latest" --jq '.body // ""')
mark=$(printf '%s\n' "$body" | sed -n 's/.*Promoted at `\([0-9a-f]*\)`.*/\1/p' | head -1)
[ -n "$mark" ] || mark=$(printf '%s\n' "$body" | sed -n 's/.*Built from `\([0-9a-f]*\)`.*/\1/p' | head -1)
base=""
[ -n "$mark" ] && base=$(git rev-parse --verify --quiet "$mark^{commit}" || true)
if [ -z "$base" ] || ! git merge-base --is-ancestor "$base" HEAD; then
  # No usable mark: only HEAD's own commit counts, so an old label is never replayed.
  say "Latest release's mark (${mark:-none}) isn't an ancestor of HEAD; looking at HEAD only"
  base=$(git rev-parse --verify --quiet HEAD^ || true)
fi
range=${base:+$base..}HEAD
say "Looking at $range"

# A merged PR with the label whose merge commit is in the range. A PR that came to main inside another one, as one of a bundle, counts too: GitHub
# marks it merged when its head reaches main, and gives that head as its merge commit, or none. So the head stands in, and so does a PR into another
# branch than main: what counts is whether the commit is in main.
while read -r oid number title; do
  [ -n "$oid" ] || continue
  git cat-file -e "$oid^{commit}" 2>/dev/null || continue
  if git merge-base --is-ancestor "$oid" HEAD && { [ -z "$base" ] || ! git merge-base --is-ancestor "$oid" "$base"; }; then
    say "  PR #$number is labelled $LABEL: $title"
    echo promote; exit 0
  fi
done < <(gh pr list --repo "$REPO" --state merged --label "$LABEL" --limit 30 \
  --json number,title,mergeCommit,headRefOid --jq '.[] | "\(.mergeCommit.oid // .headRefOid) \(.number) \(.title)"')

# A commit pushed straight to main that asks for it.
for c in $(git rev-list "$range"); do
  if git log -1 --format=%B "$c" | /usr/bin/grep -iE '^[[:space:]]*release:[[:space:]]*stable' >/dev/null; then
    say "  ${c:0:7} asks for a release: $(git log -1 --format=%s "$c")"
    echo promote; exit 0
  fi
done
say "No PR labelled $LABEL and no \"Release: stable\" commit since the last release"
echo none
