#!/bin/bash
# Do the signed files that copies of the app in rust/ read lead them to a build of this app, as those copies check it? Nobody makes new ones, so it has to be
# so before publish.sh stops making them, and for good. It only downloads. Usage: older_copies.sh [TAG]
#   beta.json of the release beta-feed, and stable.json of the release TAG, without it the latest one, which is where copies look
# For each: the channel, for all copies at once, a build whose page says "App: blood", the zip at that build's address with the size and SHA-256 it says,
# signed over all of these with the key that copies have; and in the zip an app of that version and build, which knows the same key for its own feed.
set -euo pipefail
die() { echo "FAIL  $*"; exit 1; }
cd "$(dirname "$0")/../../.."
repo="${CLAWBAN_RELEASES_REPO:-sidpremkumar/clawban}"
work="$(mktemp -d "${TMPDIR:-/tmp}/clawban-older.XXXXXX")" && [ -n "$work" ] || exit 1
trap 'rm -rf "$work"' EXIT
# What the app in rust/ was built with, and what this one is.
key="$(sed -n 's/^ *SUPublicEDKey: *//p' project.yml)"
[ -n "$key" ] && { [ ! -e scripts/rune/manifest-key.pub ] || [ "$(grep -v '^#' scripts/rune/manifest-key.pub)" = "$key" ]; } || die "scripts/rune/manifest-key.pub and project.yml name different keys"
latest="${1:-$(gh release view --repo "$repo" --json tagName --jq .tagName)}" && [ -n "$latest" ] || die "GitHub doesn't say which release is the latest"
gh release download beta-feed --repo "$repo" --pattern beta.json --dir "$work" || die "beta-feed has no beta.json"
gh release download "$latest" --repo "$repo" --pattern stable.json --dir "$work" || die "$latest has no stable.json"
for channel in beta stable; do
    of() { jq -r "$1 // \"\"" "$work/$channel.json"; }
    target='.release.targets["darwin-aarch64"]' version="$(of .release.version)" build="$(of .sequence)"
    zip="Clawban-$version.zip" size="$(of "$target.size")" sum="$(of "$target.sha256")"
    [ "$(of .app) $(of .artifact) $(of .channel) $(of '.release.rollout_percent // 100')" = "clawban mac $channel 100" ] || die "$channel.json isn't the one for all copies on $channel"
    [ "$(of "$target.url")" = "https://github.com/$repo/releases/download/v$version/$zip" ] || die "$channel.json names no build of ours by its address"
    page="$(gh release view "v$version" --repo "$repo" --json body --jq .body)" || die "$channel.json names v$version, which isn't there"
    grep -qx "App: blood" <<<"${page//$'\r'/}" || die "$channel.json names v$version, which isn't one of this app"
    printf '%s\0' rune-update-v1 target clawban mac "$channel" "$build" "$version" darwin-aarch64 "$size" "sha256:$sum" >"$work/signed"
    blood/pack/ed25519.sh verify "$key" "$(of "$target.signature")" "$work/signed" 2>/dev/null || die "$channel.json isn't signed with the key that copies have"
    [ -e "$work/$zip" ] || gh release download "v$version" --repo "$repo" --pattern "$zip" --dir "$work" || die "v$version has no $zip"
    [ "$(stat -f %z "$work/$zip") $(shasum -a 256 "$work/$zip" | cut -d' ' -f1)" = "$size $sum" ] || die "$zip isn't the file that $channel.json names"
    unzip -p "$work/$zip" Clawban.app/Contents/Info.plist >"$work/Info.plist" || die "$zip has no Clawban.app"
    for pair in "CFBundleShortVersionString=$version" "CFBundleVersion=$build" "SUPublicEDKey=$key"; do
        [ "$(plutil -extract "${pair%%=*}" raw "$work/Info.plist" 2>/dev/null)" = "${pair#*=}" ] || die "the app in $zip has another ${pair%%=*} than $channel.json or project.yml says"
    done
    echo "ok    $channel.json$([ $channel = beta ] || echo " of $latest"): v$version ($build), $size bytes, sha256 $sum; the signature holds. Never delete that release or its zip"
done
