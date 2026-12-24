#!/bin/bash
# What publishing an update will do, up to where it would leave this Mac. Usage: publish.sh --dry-run --out FOLDER --team TEAM|none
#
# It packs the last commit itself, in this run, and takes no app from anywhere else: pack.sh gives one only after check.py found nothing wrong.
# Then it zips it, unpacks that and looks again, writes the feed that offers it, and prints what it would upload. Without --dry-run it stops: there
# is no code here that uploads, and none that reads a key. So the feed has no signature, and no copy of the app would take it.
#
# The environment is pack.sh's. With --team none the app has no certificate, so only a build for development can be made.
set -euo pipefail
die() { echo "publish: $*" >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)" dry="" out="" team=""
while [ $# -gt 0 ]; do
    case "$1" in
        --dry-run) dry=1 ;;
        --out) out="${2:?--out needs a folder}"; shift ;;
        --team) team="${2:?--team needs a team, or none}"; shift ;;
        *) die "$1 is nothing it knows" ;;
    esac
    shift
done
[ -n "$dry" ] || die "only --dry-run is there: publishing comes with the switch to this app"
[ -n "$out" ] && [ -n "$team" ] || die "usage: publish.sh --dry-run --out FOLDER --team TEAM|none"
[[ "$team" =~ ^(none|[A-Z0-9]{10})$ ]] || die "$team is no team"
[ "$team" != none ] || [ "${PACK_SIGN:--}" = - ] || die "a certificate needs its team named"
[ "$team" = none ] || [ "${PACK_SIGN:--}" != - ] || die "without a certificate it is nobody's, and not $team's"
[ -z "$(git -C "$root" status --porcelain -- .)" ] || die "there are changes that aren't committed, and an update has to be a commit"
mkdir -p "$out" && out="$(cd "$out" && pwd -P)"
[ -z "$(ls -A "$out")" ] || die "$out isn't empty"

app="$out/Clawban.app"
PACK_TEAM="$team" "$root/pack/pack.sh" "$app"
value() { plutil -extract "$1" raw "$app/Contents/Info.plist"; }
version="$(value CFBundleShortVersionString)" build="$(value CFBundleVersion)" id="$(value CFBundleIdentifier)"
zip="Clawban-$version.zip"
ditto -c -k --sequesterRsrc --keepParent "$app" "$out/$zip"
mkdir "$out/again" && ditto -x -k "$out/$zip" "$out/again"
/usr/bin/python3 -I "$root/pack/check.py" "$out/again/Clawban.app" --id "$id" --version "$version" --build "$build" --team "$team" || die "what comes out of the zip isn't the app"
rm -rf "$out/again"

# Only Apple's own processors can run it, which Sparkle doesn't look for in the app.
cat >"$out/appcast.xml" <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Clawban</title>
    <item>
      <title>Clawban $version</title>
      <pubDate>$(LC_ALL=C date -u "+%a, %d %b %Y %H:%M:%S +0000")</pubDate>
      <sparkle:version>$build</sparkle:version>
      <sparkle:shortVersionString>$version</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>$(value LSMinimumSystemVersion)</sparkle:minimumSystemVersion>
      <sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>
      <enclosure url="https://example.invalid/v$version/$zip" type="application/octet-stream" length="$(stat -f %z "$out/$zip")" />
    </item>
  </channel>
</rss>
XML
xmllint --noout "$out/appcast.xml" || die "the feed can't be read"
echo "Clawban $version ($build), $(($(stat -f %z "$out/$zip") / 1024)) KB, sha256 $(shasum -a 256 "$out/$zip" | cut -d' ' -f1)"
echo "Signed for: $team. The feed isn't signed."
echo "It would upload to a new prerelease v$version: $zip, appcast.xml"
echo "and in the feed of the beta track replace: appcast.xml"
echo "Dry run: nothing left this Mac."
