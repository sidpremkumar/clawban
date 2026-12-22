#!/bin/bash
# Release the newest beta of the Rune app to every copy: its GitHub prerelease becomes the latest release, which is where
# the stable feeds (stable.json, and appcast.xml for Swift copies) are read. Nothing is rebuilt and nothing is signed:
# stable.json was signed with the build. The Rune counterpart of scripts/promote-release.sh.
#
#   scripts/rune/promote-release.sh --dry-run [--out <folder>]   write the release's feeds and print the gh commands
#   scripts/rune/promote-release.sh                              promote it; needs CLAWBAN_RUNE_RELEASE=1
#
# The notes in both feeds are rewritten to cover every commit since the previous release. Notes aren't part of what the
# manifest's signature covers; everything else in it stays as it was. The release body ends with "Promoted at `sha`" (HEAD
# here), which scripts/ci-promote-plan.sh reads, so a label is acted on once.
#
# Needs: gh (logged in or GH_TOKEN), git history back to the previous release, xmllint, perl, python3.
set -euo pipefail
cd "$(dirname "$0")/../.."
REPO=${CLAWBAN_RELEASES_REPO:-sidpremkumar/clawban}
say() { printf '\n==> %s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }
built_from() { sed -n 's/.*Built from `\([0-9a-f]*\)`.*/\1/p' | head -1; }

DRY_RUN=0 OUT=
while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) DRY_RUN=1 ;;
    --out) OUT=${2:?--out needs a folder}; shift ;;
    *) die "unknown argument $1" ;;
  esac
  shift
done
[ "$DRY_RUN" = 1 ] || [ "${CLAWBAN_RUNE_RELEASE:-}" = 1 ] || die "CLAWBAN_RUNE_RELEASE isn't 1: the Rune app doesn't ship yet"
for tool in gh git xmllint perl python3; do command -v "$tool" >/dev/null || die "$tool not found"; done
gh auth status >/dev/null 2>&1 || die "gh isn't logged in (gh auth login)"
if [ "$DRY_RUN" = 0 ]; then
  git fetch origin main --quiet
  git merge-base --is-ancestor HEAD origin/main || die "HEAD isn't on origin/main: only main is released"
fi

BUILDS='[.[] | select(.draft | not) | select(.tag_name | startswith("v"))]'
TAG=$(gh api "repos/$REPO/releases?per_page=30" --jq "$BUILDS[0].tag_name // \"\"")
[ -n "$TAG" ] || die "no published build to promote"
if [ "$(gh api "repos/$REPO/releases?per_page=30" --jq "$BUILDS[0].prerelease")" != true ]; then
  say "$TAG, the newest build, is already released. Nothing to promote."
  exit 0
fi
if [ "$(gh api "repos/$REPO/releases?per_page=30" --jq "[$BUILDS[0].assets[].name] | contains([\"stable.json\"])")" != true ]; then
  die "$TAG, the newest build, has no stable.json, so it is a Swift build: scripts/promote-release.sh promotes those"
fi
BETA_BODY=$(gh release view "$TAG" --repo "$REPO" --json body --jq .body)
BUILT=$(built_from <<<"$BETA_BODY")
[ -n "$BUILT" ] || die "$TAG's notes don't say which commit it was built from"
git cat-file -e "$BUILT^{commit}" 2>/dev/null || die "commit $BUILT isn't here (git fetch, or a full clone)"
git merge-base --is-ancestor "$BUILT" HEAD || die "HEAD doesn't contain $BUILT, which $TAG was built from: update main first"
MARK=$(git rev-parse --short HEAD)

# Every commit since the previous release, so stable copies see all the betas they skipped.
PREV=$(gh api "repos/$REPO/releases?per_page=100" --jq "[$BUILDS[] | select(.prerelease | not)][0].body // \"\"" | built_from)
if [ -n "$PREV" ] && git cat-file -e "$PREV^{commit}" 2>/dev/null && git merge-base --is-ancestor "$PREV" "$BUILT"; then
  NOTES=$(git log -n 100 --no-merges --pretty='- %s' "$PREV..$BUILT")
else
  NOTES=$(sed '/Built from `/d' <<<"$BETA_BODY")
fi
[ -n "$NOTES" ] || NOTES="- Rebuilt from $BUILT"
NOTES_HTML=$(printf '%s\n' "$NOTES" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's|^- \(.*\)|<li>\1</li>|')

[ -n "$OUT" ] || OUT=$(mktemp -d "${TMPDIR:-/tmp}/clawban-rune-promote.XXXXXX")
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
[ -z "$(ls -A "$OUT")" ] || die "$OUT isn't empty"
gh release download "$TAG" --repo "$REPO" --pattern appcast.xml --pattern stable.json --dir "$OUT"

NOTES_HTML="$NOTES_HTML" perl -0pi -e \
  's{<description><!\[CDATA\[.*?\]\]></description>}{<description><![CDATA[<ul>\n$ENV{NOTES_HTML}\n</ul>]]></description>}s' \
  "$OUT/appcast.xml"
xmllint --noout "$OUT/appcast.xml" || die "the rewritten appcast.xml isn't valid XML"
grep -q 'sparkle:edSignature' "$OUT/appcast.xml" || die "the appcast lost its Sparkle signature"
NOTES="$NOTES" python3 -I - "$OUT/stable.json" "${TAG#v}" <<'PY' || die "stable.json can't be released"
import json, os, sys
path, version = sys.argv[1:]
manifest = json.load(open(path))
release = manifest["release"]
if manifest["channel"] != "stable" or release["version"] != version:
    sys.exit(f"error: stable.json is for {manifest['channel']} {release['version']}, not stable {version}")
if not all(target.get("signature") for target in release["targets"].values()):
    sys.exit("error: stable.json isn't signed")
release["notes"] = os.environ["NOTES"]
with open(path, "w") as file:
    json.dump(manifest, file, indent=2, ensure_ascii=False)
    file.write("\n")
PY
# shellcheck disable=SC2016
printf '%s\n\nBuilt from `%s`.\nPromoted at `%s`.\n' "$NOTES" "$BUILT" "$MARK" >"$OUT/release-body.md"

publish() {
  if [ "$DRY_RUN" = 1 ]; then { printf '  gh'; printf ' %q' "$@"; echo; } | sed "s#$OUT/##g"; else gh "$@"; fi
}
say "Promoting $TAG (built from $BUILT) to everyone, since ${PREV:-the beginning}:"
printf '%s\n' "$NOTES"
[ "$DRY_RUN" = 0 ] || say "Would run"
# Feeds first, so the stable feed never serves the beta's notes.
publish release upload "$TAG" "$OUT/appcast.xml" "$OUT/stable.json" --repo "$REPO" --clobber
publish release edit "$TAG" --repo "$REPO" --prerelease=false --latest --notes-file "$OUT/release-body.md"
if [ "$DRY_RUN" = 1 ]; then
  printf '\nWritten to %s\ndry run: nothing uploaded\n' "$OUT"
else
  say "Released $TAG. Every copy picks it up within 30 min."
fi
