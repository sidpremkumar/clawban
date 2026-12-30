#!/bin/bash
# Publishes the last commit as a beta: a GitHub prerelease with the app, and the feed that offers it to copies on the beta track.
#   publish.sh                                            the real thing, which only the workflow starts
#   publish.sh --dry-run --out FOLDER --team TEAM|none    all but the upload. FOLDER, which has to be empty, gets what would be uploaded
#
# It packs the app itself, in this run, and takes none from anywhere else: pack.sh gives one only after check.sh found nothing wrong.
# Then it zips it, unpacks that and looks again, writes and signs the feed, and compares all of it. Anything wrong ends it before the first upload.
# appcast.xml is the feed, on both tracks. Its signature covers the whole file, so nothing may change it afterwards. The beta.json beside it on the
# beta track isn't touched: older copies read it and get the build it names, which reads appcast.xml (docs/releasing.md).
#
# A dry run makes an app for development, with an id of its own, and signs its updates with a key made for the run. It never reads the release key.
# With a team it has the certificate that PACK_SIGN names by its SHA-1. With --team none there is no certificate.
# BLOOD is pack.sh's. No app is left behind.
set -euo pipefail
die() { echo "publish: $*" >&2; exit 1; }
root="$(cd "$(dirname "$0")/../.." && pwd)" && cd "$root"
dry="" out="" team=""
if [ $# -gt 0 ]; then
    [ $# = 5 ] && [ "$1 $2 $4" = "--dry-run --out --team" ] && [ -n "$3" ] || die "usage: publish.sh [--dry-run --out FOLDER --team TEAM|none]"
    dry=1 out="$3" team="$5"
    [[ "$team" =~ ^(none|[A-Z0-9]{10})$ ]] || die "$team is no team"
    [ "$team" != none ] || [ "${PACK_SIGN:--}" = - ] || die "a certificate needs its team named"
    [ "$team" = none ] || [ "${PACK_SIGN:--}" != - ] || die "without a certificate it is nobody's, and not $team's"
fi
. blood/pack/feed.sh
work="$(mktemp -d "${TMPDIR:-/tmp}/clawban-publish.XXXXXX")" && work="$(cd "$work" && pwd -P)" && [ -n "$work" ] || exit 1
trap 'rm -rf "$work"' EXIT
# Runs gh, or says how it would with --dry-run.
upload() {
    if [ -z "$dry" ]; then gh "$@"; else { printf '  gh'; printf ' %q' "$@"; echo; } | sed "s#$out/##g"; fi
}
# Replaces appcast.xml on the rolling beta-feed release, creating beta-feed first if needed.
publish_beta_feed() {
    if [ -z "$dry" ] && ! gh release view "$beta_feed" --repo "$repo" >/dev/null 2>&1; then
        gh release create "$beta_feed" --repo "$repo" --target "$sha" --prerelease --latest=false --title "Clawban beta feed" \
            --notes "The feed that copies opted in to beta updates read. Every build replaces it. Don't delete it." \
            || gh release view "$beta_feed" --repo "$repo" >/dev/null 2>&1 || return 1
    fi
    retrying upload release upload "$beta_feed" "$out/appcast.xml" --repo "$repo" --clobber
}
# When $tag already exists, finish updating beta-feed if $tag is still the newest prerelease of this app,
# was built from HEAD, has a valid signed appcast.xml, and beta-feed is missing it or still behind.
finish_beta_feed() {
    gh api "repos/$repo/releases?per_page=30" --jq '[.[] | select(.draft | not) | select(.tag_name | startswith("v"))][0] // {} | {tag: (.tag_name // ""), beta: .prerelease, text: (.body // "")}' \
        >"$work/newest.json" 2>/dev/null || return 1
    newest() { plutil -extract "$1" raw "$work/newest.json" 2>/dev/null | tr -d '\r'; }
    local text built
    text="$(newest text)"
    [ "$(newest tag)" = "$tag" ] && [ "$(newest beta)" = true ] || return 1
    grep -qx "App: blood" <<<"$text" || return 1
    built="$(sed -n 's/.*Built from `\([0-9a-f]*\)`.*/\1/p' <<<"$text" | head -1)"
    [ "$built" = "$sha" ] || return 1
    mkdir -p "$out" && out="$(cd "$out" && pwd -P)" || return 1
    gh release download "$tag" --repo "$repo" --pattern appcast.xml --dir "$out" >/dev/null 2>&1 || return 1
    local public was of its_build its_url its_length its_sig
    public="$(project SUPublicEDKey)" || return 1
    signed_feed "$public" "$out/appcast.xml" || return 1
    was="$(offers "$out/appcast.xml")" || return 1
    { read -r of && read -r its_build && read -r its_url && read -r its_length && read -r its_sig; } <<<"$was" || return 1
    [ "$of" = "$version" ] && [ "$its_url" = "$url" ] || return 1
    mkdir -p "$work/beta" || return 1
    if gh release download "$beta_feed" --repo "$repo" --pattern appcast.xml --dir "$work/beta" >/dev/null 2>&1 \
        && cmp -s "$out/appcast.xml" "$work/beta/appcast.xml"; then
        return 1
    fi
    the_release_key
    publish_beta_feed || die "couldn't upload $tag's feed to $beta_feed"
    echo "$tag's feed is on $beta_feed now."
}

# 1. Whether it may, and with what.
certificate="${PACK_SIGN:--}"
if [ -z "$dry" ]; then
    only_from_main
    team="$(project DEVELOPMENT_TEAM)" out="$work/out"
    certificate="$(blood/pack/certificate.sh find "$(project CODE_SIGN_IDENTITY)" "$team" 2>/dev/null)" || die "this Mac has no certificate that project.yml names and that can be used"
fi
[ -z "$(git status --porcelain -- blood)" ] || die "there are changes in blood/ that aren't committed, and an update has to be a commit"
[ "$(git rev-parse --is-shallow-repository)" = false ] || die "this is a shallow clone, and the version is the number of commits"
version="0.1.$(git rev-list --count HEAD)" build="$(date -u +%Y%m%d%H%M)" sha="$(git rev-parse HEAD)"
tag="v$version" zip="Clawban-$version.zip" url="https://github.com/$repo/releases/download/v$version/Clawban-$version.zip"
if [ -z "$dry" ]; then
    # 2 is "there is none"; whatever else but 0 says nothing.
    there=0; git ls-remote --exit-code --tags origin "refs/tags/$tag" >/dev/null 2>&1 || there=$?
    if [ $there = 0 ]; then
        finish_beta_feed || die "$tag is published already"
        exit 0
    fi
    [ $there = 2 ] || die "origin doesn't say whether $tag is published already"
fi
mkdir -p "$out" && out="$(cd "$out" && pwd -P)"
[ -z "$(ls -A "$out")" ] || die "$out isn't empty"
[ "$team" = none ] || [ "$team" = "$(project DEVELOPMENT_TEAM)" ] || die "$team isn't the team of project.yml"
release=""
if [ -n "$dry" ]; then
    key_file="$work/key"
    (umask 077 && head -c 32 /dev/urandom | base64 >"$key_file")
    echo "Updates are signed with a key made for this run, which no installed copy takes"
else
    release=--release
    the_release_key
fi
sparkle="$(blood/pack/sparkle.sh)"

# 2. The app, packed and then as it comes out of its zip.
app="$work/Clawban.app" public="$(blood/pack/ed25519.sh public "$key_file")"
env -u PACK_ID -u PACK_REQUIREMENT PACK_VERSION="$version" PACK_BUILD="$build" PACK_SIGN="$certificate" PACK_TEAM="$team" PACK_KEY="$public" \
    PACK_FEED="$(project SUFeedURL)" PACK_BETA_FEED="$(project ClawbanBetaFeedURL)" blood/pack/pack.sh "$app" $release
value() { plutil -extract "$1" raw "$app/Contents/Info.plist"; }
id="$(value CFBundleIdentifier)"
ditto -c -k --sequesterRsrc --keepParent "$app" "$out/$zip"
rm -rf "$app" && ditto -x -k "$out/$zip" "$work"
blood/pack/check.sh "$app" --id "$id" --version "$version" --build "$build" --team "$team" $release || die "what comes out of the zip isn't the app"
[ "$team" = none ] || blood/pack/certificate.sh check "$app" "$id" "$(project CODE_SIGN_IDENTITY)" "$team" >/dev/null 2>&1 || die "installed copies wouldn't take this app's signature"
public="$(value SUPublicEDKey)" length="$(stat -f %z "$out/$zip")"
rm -rf "$app"

# 3. The notes, and the feed. Both plans read "Built from", and the workflow and promote.sh "App: blood".
attributes="$(sign_update "$out/$zip")" || die "Sparkle doesn't sign the zip"
signature="$(sed -n 's/.*sparkle:edSignature="\([^"]*\)".*/\1/p' <<<"$attributes")"
blood/pack/notes.sh "$version" "$build" "$work" ${release:+"$repo"} || die "the notes can't be written"
printf '%s\n\nApp: blood\nBuilt from `%s` (build `%s`).\n' "$(cat "$work/notes.md")" "$sha" "$build" >"$work/text.md"
blood/pack/appcast.sh "$version" "$build" "$url" "$attributes" "$work/notes.html" >"$out/appcast.xml"
# The last change to it.
sign_update "$out/appcast.xml" >/dev/null || die "Sparkle doesn't sign the feed"

# 4. Whether all of them say the same, and a copy of this app would take it.
signed "$public" "$signature" "$out/$zip" || die "the app doesn't take the signature of its own zip"
signed_feed "$public" "$out/appcast.xml" || die "the app doesn't take the signature of the feed"
[ "$(offers "$out/appcast.xml")" = "$(printf '%s\n' "$version" "$build" "$url" "$length" "$signature")" ] || die "the feed offers something else"
echo "Clawban $version ($build), $((length / 1024)) KB, sha256 $(shasum -a 256 "$out/$zip" | cut -d' ' -f1), signed for: $team"

# 5. The upload. The feed of the beta track is last: until then nobody is offered anything.
[ -z "$dry" ] || echo "It would run:"
upload release create "$tag" "$out/$zip" "$out/appcast.xml" --repo "$repo" --target "$sha" --prerelease --latest=false --title "Clawban $version" --notes-file "$work/text.md"
publish_beta_feed
if [ -n "$dry" ]; then echo "Dry run: nothing left this Mac."; else echo "$tag is out as a beta."; fi
