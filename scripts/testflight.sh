#!/bin/bash
# Archive Clawban for iPhone and upload it to App Store Connect (TestFlight).
# Runs on the build Mac: by CI (.github/workflows/ios.yml, job "testflight") on pushes to main, or by hand when
# the runner is down. See docs/ios.md.
#
# - Version: <major.minor>.<n>, n one higher than the newest upload to App Store Connect (1.0.1, 1.0.2, ...).
#   major.minor is MARKETING_VERSION on the ClawbanIOS target in project.yml. Build number = commit count of HEAD.
# - Signing: "Apple Distribution" from the login keychain + the "Clawban iOS App Store" profile, which
#   clawban-xtask ios-signing creates/renews through the App Store Connect API.
# - Credentials: the App Store Connect API key env file on the build Mac (never in GitHub):
#   $CLAWBAN_ASC_ENV, default ~/.donzo-release/env (DONZO_ASC_KEY_ID / _ISSUER_ID / _KEY_PATH).
# - After a successful upload it tags HEAD ios-build-<n> and pushes the tag; scripts/ci-ios-plan.sh diffs against it.
#
# Usage: scripts/testflight.sh
#   ARCHIVE_ONLY=1   stop after the archive (no upload, no tag)
#   NO_TAG=1         upload but don't tag
#   NO_WAIT=1        upload and tag, then exit without waiting 15-20 min for Apple TestFlight processing
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build/ios

env_file="${CLAWBAN_ASC_ENV:-$HOME/.donzo-release/env}"
# shellcheck disable=SC1090
source "$env_file"
: "${DONZO_ASC_KEY_ID:?}" "${DONZO_ASC_ISSUER_ID:?}" "${DONZO_ASC_KEY_PATH:?}"
export DONZO_ASC_KEY_ID DONZO_ASC_ISSUER_ID DONZO_ASC_KEY_PATH
auth=(-allowProvisioningUpdates -authenticationKeyPath "$DONZO_ASC_KEY_PATH"
      -authenticationKeyID "$DONZO_ASC_KEY_ID" -authenticationKeyIssuerID "$DONZO_ASC_ISSUER_ID")

if [ -n "${ARCHIVE_ONLY:-}" ]; then
  rust/scripts/xtask.sh ios-signing --signing-only
else
  rust/scripts/xtask.sh ios-signing
fi

build="$(git rev-list --count HEAD)"
base="$(awk '/^  ClawbanIOS:/{t=1} t && /MARKETING_VERSION:/{gsub(/["[:space:]]/, "", $2); print $2; exit}' project.yml)"
[[ "$base" =~ ^[0-9]+\.[0-9]+$ ]] || { echo "error: ClawbanIOS MARKETING_VERSION should be major.minor, got '$base'" >&2; exit 1; }
version="$(rust/scripts/xtask.sh testflight-status --next-version "$base")"
echo "Clawban iOS $version ($build)"
rust/scripts/build-ios-xcframework.sh
xcodegen generate
archive=build/ios/ClawbanIOS.xcarchive
rm -rf "$archive" build/ios/export
xcodebuild archive -project Clawban.xcodeproj -scheme ClawbanIOS -configuration Release \
  -destination 'generic/platform=iOS' -archivePath "$archive" -derivedDataPath build/iOSReleaseDD \
  MARKETING_VERSION="$version" CURRENT_PROJECT_VERSION="$build" > build/ios/archive.log 2>&1 \
  || { grep -E "error:" build/ios/archive.log | head -n 40; tail -n 30 build/ios/archive.log; exit 1; }

app="$archive/Products/Applications/ClawbanIOS.app"
got="$(plutil -extract CFBundleShortVersionString raw "$app/Info.plist") ($(plutil -extract CFBundleVersion raw "$app/Info.plist"))"
[ "$got" = "$version ($build)" ] || { echo "error: app says $got, expected $version ($build)" >&2; exit 1; }
echo "Archived Clawban iOS $version ($build)"
[ -z "${ARCHIVE_ONLY:-}" ] || exit 0

cat > build/ios/ExportOptions.plist <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>upload</string>
  <key>teamID</key><string>TD6ZPWX7QD</string>
  <key>signingStyle</key><string>manual</string>
  <key>signingCertificate</key><string>Apple Distribution</string>
  <key>provisioningProfiles</key><dict>
    <key>com.sidpremkumar.clawban.ios</key><string>Clawban iOS App Store</string>
  </dict>
  <key>uploadSymbols</key><true/>
  <key>manageAppVersionAndBuildNumber</key><false/>
</dict></plist>
P
xcodebuild -exportArchive -archivePath "$archive" -exportOptionsPlist build/ios/ExportOptions.plist \
  -exportPath build/ios/export "${auth[@]}"
echo "Uploaded Clawban iOS $version ($build) to App Store Connect"

if [ -z "${NO_TAG:-}" ]; then
  tag="ios-build-$build"
  git tag -f "$tag" HEAD
  git push -f origin "refs/tags/$tag" || echo "warning: couldn't push $tag; the next CI run will rebuild" >&2
fi

if [ -z "${NO_WAIT:-}" ]; then
  rust/scripts/xtask.sh testflight-status "$build"
fi
