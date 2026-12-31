#!/bin/bash
# scripts/ci-ios-plan.sh — should the push-to-main iOS job (.github/workflows/ios.yml, job "testflight") upload a
# new TestFlight build for HEAD? Prints one word:
#
#   testflight   something Clawban for iPhone is built from changed since the last uploaded build
#   none         nothing iOS changed (or every such commit opted out), or the last uploaded build is less than a day old
#
# It compares HEAD with the newest ios-build-<n> tag that is an ancestor of HEAD (scripts/testflight.sh pushes
# one after each successful upload), so a burst of pushes becomes one build and a failed upload is retried by
# the next push.
#
# At most one build a day: what changes sooner goes along with the first push after that. The day begins at the commit of the
# ios-build-<n> tag with the highest number. Without a time that can be read, or with one in the future, nothing waits.
#
# Opt a commit out with "[skip testflight]" anywhere in its message (or a "TestFlight: none" line).
#
# Usage: scripts/ci-ios-plan.sh [-v]   (-v explains the decision on stderr). Needs the tags fetched.
set -euo pipefail
cd "$(dirname "$0")/.."
VERBOSE="${1:-}"

# Paths the iOS app is built from. Extended regex, matched per file. The packages are the ones blood/ios uses, directly or not. A test in
# blood/scripts fails when they differ. The paths of ios.yml, for pull requests, are only the iPhone's own part of these.
IOS_APP='^blood/(base|chat|data|files|ios|json|kit|screens/(bridge|inbox|missions|page|pick|pulls|sent|talk|yard))/|^blood/link/(Sources/ClawbanLink/|Package\.swift$)|^blood/(package\.lock|workspace\.blood|pack/toolchain\.sh|shell/native/ahead\.h)$'
NOT_IOS_APP='_tests\.blood$|^blood/ios/app/PhoneTests\.swift$'

say() { if [ "$VERBOSE" = "-v" ]; then printf '%s\n' "$@" >&2; fi; }

base=""
for tag in $(git tag -l 'ios-build-*' --sort=-v:refname); do
  if git merge-base --is-ancestor "$tag" HEAD 2>/dev/null; then base=$(git rev-parse "$tag^{commit}"); break; fi
done
if [ -z "$base" ]; then
  say "No ios-build-* tag is an ancestor of HEAD → testflight"
  echo testflight; exit 0
fi
say "Last TestFlight build was ${tag} (${base:0:7}); HEAD is $(git rev-parse --short HEAD)"

for c in $(git rev-list --no-merges "$base..HEAD"); do
  files=$(git diff-tree --no-commit-id --name-only -r "$c")
  files=$(printf '%s\n' "$files" | /usr/bin/grep -E "$IOS_APP" | /usr/bin/grep -Ev "$NOT_IOS_APP" || true)
  [ -n "$files" ] || continue
  msg=$(git log -1 --format=%B "$c")
  if printf '%s\n' "$msg" | /usr/bin/grep -iF '[skip testflight]' >/dev/null || printf '%s\n' "$msg" | /usr/bin/grep -iE '^[[:space:]]*testflight:[[:space:]]*none' >/dev/null; then
    say "  ${c:0:7} changes the iOS app but opts out: $(git log -1 --format=%s "$c")"
    continue
  fi
  say "  ${c:0:7} changes the iOS app: $(git log -1 --format=%s "$c")"
  newest=$(git tag -l 'ios-build-*' --sort=-v:refname | sed -n 1p)
  at=$(git log -1 --format=%ct "$newest^{commit}" 2>/dev/null || true)
  age=$(($(date +%s) - ${at:-0}))
  if [ "$age" -ge 0 ] && [ "$age" -lt 86400 ]; then
    say "At most one build a day, and $newest is $((age / 3600)) h old: this waits for the first push after $(date -r $((at + 86400)) '+%F %T %Z')"
    echo none; exit 0
  fi
  echo testflight; exit 0
done
say "Nothing the iOS app is built from changed (or every such commit opted out)"
echo none
