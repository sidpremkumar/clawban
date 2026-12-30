#!/bin/bash
# Releases the newest beta to everybody: its prerelease becomes the latest release, which is where the feed of the release track is read.
# Usage: promote.sh. Only the workflow starts it. There is no dry run of it, for it needs the release key.
#
# Nothing is built. The feed gets the notes of release.txt, a short text by hand for this one release (docs/releasing.md). As
# appcast.xml is signed as a whole, it is signed again after that, with the key on the build Mac. All else in it has to be as it was. Anything wrong
# ends it before the first upload, and the build stays a beta. If it ends between the uploads, the release track has seen nothing, and the next run does it again.
set -euo pipefail
die() { echo "promote: $*" >&2; exit 1; }
root="$(cd "$(dirname "$0")/../.." && pwd)" && cd "$root"
[ $# = 0 ] || die "it takes nothing, and has no dry run"
. blood/pack/feed.sh
work="$(mktemp -d "${TMPDIR:-/tmp}/clawban-promote.XXXXXX")" && work="$(cd "$work" && pwd -P)" && [ -n "$work" ] || exit 1
trap 'rm -rf "$work"' EXIT
only_from_main
out="$work/out" && mkdir "$out"

# 1. Which build. It has to be one of this app, and not a release yet.
gh api "repos/$repo/releases?per_page=30" --jq '[.[] | select(.draft | not) | select(.tag_name | startswith("v"))][0] // {} | {tag: (.tag_name // ""), beta: .prerelease, text: (.body // "")}' \
    >"$work/newest.json" || die "GitHub doesn't say which build is the newest"
newest() { plutil -extract "$1" raw "$work/newest.json" 2>/dev/null | tr -d '\r'; }
tag="$(newest tag)" text="$(newest text)"
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "there is no build to release"
[ "$(newest beta)" = true ] || { echo "$tag, the newest build, is released already."; exit 0; }
grep -qx "App: blood" <<<"$text" || die "$tag, the newest build, isn't one of this app"
sha="$(sed -n 's/.*Built from `\([0-9a-f]*\)`.*/\1/p' <<<"$text" | head -1)"
[ -n "$sha" ] && git cat-file -e "$sha^{commit}" 2>/dev/null || die "the commit that $tag was built from isn't here"
git merge-base --is-ancestor "$sha" HEAD || die "HEAD hasn't got the commit that $tag was built from"

# 2. Its notes. The first line of the text names the release that comes before this one, so that no text is used twice.
latest="$(gh api "repos/$repo/releases/latest" --jq '.tag_name // ""')" && [ -n "$latest" ] || die "GitHub doesn't say what the latest release is"
{ IFS= read -r after; notes="$(grep '[^[:space:]]')"; } < <(tr -d '\r' <blood/pack/release.txt 2>/dev/null) || true
[ -n "${notes:-}" ] || die "blood/pack/release.txt has no text for this release: write \"After $latest\" there, and below it a line for each thing that is new"
[ "$after" = "After $latest" ] || die "the text in blood/pack/release.txt isn't for this release: it begins with \"$after\" and not with \"After $latest\""
! grep -qv '^- ' <<<"$notes" || die "in blood/pack/release.txt each line after the first has to begin with \"- \""

# 3. What it consists of, as it was published. The key has to be the one that the app in the zip knows.
the_release_key
version="${tag#v}" team="$(project DEVELOPMENT_TEAM)" zip="$work/Clawban-${tag#v}.zip"
sparkle="$(blood/pack/sparkle.sh)"
gh release download "$tag" --repo "$repo" --pattern "Clawban-$version.zip" --dir "$work" && gh release download "$tag" --repo "$repo" --pattern appcast.xml --dir "$out" ||
    die "the files of $tag can't be fetched"
was="$(offers "$out/appcast.xml")" || die "the feed of $tag can't be read"
{ read -r of && read -r build && read -r url && read -r length && read -r signature; } <<<"$was" || die "the feed of $tag isn't whole"
ditto -x -k "$zip" "$work/app" && app="$work/app/Clawban.app" || die "the zip of $tag can't be unpacked"
id="$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" public="$(plutil -extract SUPublicEDKey raw "$app/Contents/Info.plist")" || die "the app of $tag can't be read"
blood/pack/check.sh "$app" --id "$id" --version "$version" --build "$build" --team "$team" --release || die "the app of $tag isn't as it has to be"
rm -rf "$work/app"
[ "$(blood/pack/ed25519.sh public "$key_file")" = "$public" ] || die "the app of $tag knows another key"
[ "$of" = "$version" ] && [ "$url" = "https://github.com/$repo/releases/download/$tag/Clawban-$version.zip" ] && [ "$length" = "$(stat -f %z "$zip")" ] || die "the feed of $tag offers something else"
signed "$public" "$signature" "$zip" || die "the zip of $tag isn't signed with the key that its app knows"
signed_feed "$public" "$out/appcast.xml" || die "the feed of $tag isn't signed as it was"
# Older copies read a signed stable.json of the latest release, and nobody signs a new one. So the newest that a build has goes along as it is. It
# names a build by its address, which the next update of such a copy starts from: neither that release nor its zip may ever be deleted.
having="$(gh api --paginate "repos/$repo/releases?per_page=100" --jq '.[] | select(.draft | not) | select(any(.assets[]; .name == "stable.json")) | .tag_name')" && [ -n "$having" ] || die "no build has a stable.json, which older copies need"
gh release download "${having%%$'\n'*}" --repo "$repo" --pattern stable.json --dir "$out" && [ "$(plutil -extract channel raw "$out/stable.json" 2>/dev/null)" = stable ] || die "the stable.json of ${having%%$'\n'*} can't be read"

# 4. The notes go into the feed. It is signed again, as the last change to it, and looked at once more.
html="$(sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's|^- \(.*\)|<li>\1</li>|' <<<"$notes")"
HTML="$html" perl -0pi -e '$n = s{<description>.*?</description>}{<description><![CDATA[<ul>\n$ENV{HTML}\n</ul>]]></description>}gs; END { exit($n != 1) }' "$out/appcast.xml" || die "the feed of $tag has no place for the notes"

sign_update "$out/appcast.xml" >/dev/null || die "Sparkle doesn't sign the feed"
signed_feed "$public" "$out/appcast.xml" || die "the app wouldn't take the new signature of the feed"
[ "$(offers "$out/appcast.xml")" = "$was" ] || die "the feed offers something else than before"
printf '%s\n\nApp: blood\nBuilt from `%s`.\nPromoted at `%s`.\n' "$notes" "$sha" "$(git rev-parse HEAD)" >"$work/text.md"
echo "$tag, built from ${sha:0:9}, goes to everybody:"
printf '%s\n' "$notes"

# 5. The feed first, so that the release track never gets the beta's.
retrying gh release upload "$tag" "$out/appcast.xml" "$out/stable.json" --repo "$repo" --clobber
retrying gh release edit "$tag" --repo "$repo" --prerelease=false --latest --notes-file "$work/text.md"
echo "$tag is released."
