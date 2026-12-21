#!/bin/bash
# Release the newest beta build to every copy: turn its GitHub prerelease into the latest release, so the stable feed
# (https://github.com/<repo>/releases/latest/download/appcast.xml) offers it. Nothing is rebuilt: stable copies get the
# very zip and Sparkle signature beta copies already have, so beta copies aren't offered it again.
#
#   scripts/promote-release.sh --dry-run   show what would be promoted and write the release appcast into dist/
#   scripts/promote-release.sh             promote it
#
# The appcast's notes are rewritten to cover every commit since the previous release, not only the last beta's.
# The release body ends with "Promoted at `sha`" (HEAD here), which scripts/ci-promote-plan.sh reads so a label is
# acted on once. Normally run by CI (docs/releasing.md); by hand, run it from an up-to-date main.
#
# Needs: gh (logged in or GH_TOKEN), git history back to the previous release, xmllint, perl.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD

DRY_RUN=0
[ "${1:-}" = "--dry-run" ] && DRY_RUN=1
REPO=${CLAWBAN_RELEASES_REPO:-sidpremkumar/clawban}
APP=Clawban
say() { printf '\n==> %s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }
built_from() { sed -n 's/.*Built from `\([0-9a-f]*\)`.*/\1/p' | head -1; }

for tool in gh git xmllint perl; do command -v "$tool" >/dev/null || die "$tool not found"; done
gh auth status >/dev/null 2>&1 || die "gh isn't logged in (gh auth login)"

BUILDS='[.[] | select(.draft | not) | select(.tag_name | startswith("v"))]'
TAG=$(gh api "repos/$REPO/releases?per_page=30" --jq "$BUILDS[0].tag_name // \"\"")
[ -n "$TAG" ] || die "no published build to promote"
if [ "$(gh api "repos/$REPO/releases?per_page=30" --jq "$BUILDS[0].prerelease")" != true ]; then
  say "$TAG, the newest build, is already released. Nothing to promote."
  exit 0
fi
BETA_BODY=$(gh release view "$TAG" --repo "$REPO" --json body --jq .body)
BUILT=$(built_from <<< "$BETA_BODY")
[ -n "$BUILT" ] || die "$TAG's notes don't say which commit it was built from"
git cat-file -e "$BUILT^{commit}" 2>/dev/null || die "commit $BUILT isn't here (git fetch, or a full clone)"
git merge-base --is-ancestor "$BUILT" HEAD || die "HEAD doesn't contain $BUILT, which $TAG was built from: update main first"
MARK=$(git rev-parse --short HEAD)

# Notes: every commit since the previous release, so stable copies see all the betas they skipped.
PREV=$(gh api "repos/$REPO/releases?per_page=100" --jq "[$BUILDS[] | select(.prerelease | not)][0].body // \"\"" | built_from)
if [ -n "$PREV" ] && git cat-file -e "$PREV^{commit}" 2>/dev/null && git merge-base --is-ancestor "$PREV" "$BUILT"; then
  NOTES=$(git log -n 100 --no-merges --pretty='- %s' "$PREV..$BUILT")
else
  NOTES=$(sed '/Built from `/d' <<< "$BETA_BODY")
fi
[ -n "$NOTES" ] || NOTES="- Rebuilt from $BUILT"
NOTES_HTML=$(printf '%s\n' "$NOTES" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's|^- \(.*\)|<li>\1</li>|')

DIST=$ROOT/dist/promote
rm -rf "$DIST" && mkdir -p "$DIST"
gh release download "$TAG" --repo "$REPO" --pattern appcast.xml --dir "$DIST"
NOTES_HTML="$NOTES_HTML" perl -0pi -e \
  's{<description><!\[CDATA\[.*?\]\]></description>}{<description><![CDATA[<ul>\n$ENV{NOTES_HTML}\n</ul>]]></description>}s' \
  "$DIST/appcast.xml"
xmllint --noout "$DIST/appcast.xml" || die "the rewritten appcast.xml isn't valid XML"
grep -q 'sparkle:edSignature' "$DIST/appcast.xml" || die "the appcast lost its Sparkle signature"

say "Promoting $TAG (built from $BUILT) to everyone, since ${PREV:-the beginning}:"
printf '%s\n' "$NOTES"
if [ "$DRY_RUN" = 1 ]; then say "Dry run: nothing changed. Release appcast: $DIST/appcast.xml"; exit 0; fi

# Appcast first, so the stable feed never serves the beta-only notes.
gh release upload "$TAG" "$DIST/appcast.xml" --repo "$REPO" --clobber
gh release edit "$TAG" --repo "$REPO" --prerelease=false --latest \
  --notes "$(printf '%s\n\nBuilt from `%s`.\nPromoted at `%s`.' "$NOTES" "$BUILT" "$MARK")"
say "Released $TAG. Every copy picks it up within 30 min."
