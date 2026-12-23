#!/bin/bash
# Sends the app to App Store Connect, for TestFlight's internal testers only: ./upload.sh --the-user-said-yes
# Without the flag it only prints what it would do. An upload can't be taken back: read README.md first.
#
# Everything about the account comes from the environment, and nothing is looked up on this Mac:
#   ASC_KEY_ID, ASC_ISSUER_ID   the App Store Connect API key's two ids
#   ASC_KEY_PATH                the key's .p8 file
#   APPLE_TEAM_ID               the developer team that signs
#   BUILD_NUMBER                higher than in every earlier upload
set -euo pipefail
cd "$(dirname "$0")"
bundle=$(awk '/PRODUCT_BUNDLE_IDENTIFIER:/ { print $2; exit }' project.yml)
needed=(ASC_KEY_ID ASC_ISSUER_ID ASC_KEY_PATH APPLE_TEAM_ID BUILD_NUMBER)

if [ $# -eq 0 ]; then
    echo "Nothing is signed or uploaded. With --the-user-said-yes, this would:"
    echo "  1. run archive.sh with the build number, and check-archive.sh"
    echo "  2. let Xcode sign $bundle for the App Store, making a certificate and profile if there are none"
    echo "  3. ask Apple to validate the signed app, and stop if it objects"
    echo "  4. upload it to App Store Connect, for internal testers only"
    for name in "${needed[@]}"; do [ -n "${!name:-}" ] && echo "  $name: set" || echo "  $name: not set"; done
    exit 0
fi
[ "$*" = --the-user-said-yes ] || { sed -n 2,3p "$0" >&2; exit 64; }
for name in "${needed[@]}"; do [ -n "${!name:-}" ] || { echo "error: $name is not set" >&2; exit 1; }; done
[ -r "$ASC_KEY_PATH" ] || { echo "error: ASC_KEY_PATH isn't a file that can be read" >&2; exit 1; }

./archive.sh "$BUILD_NUMBER"
./check-archive.sh

# Automatic signing may not be able to make the profile: see "Signing" in README.md.
# Xcode reads these from a file. build/ is git-ignored, and the file goes when the script ends.
options=build/ExportOptions.plist
trap 'rm -f "$options"' EXIT
rm -rf build/export "$options"
plutil -create xml1 "$options"
plutil -insert method -string app-store-connect "$options"
plutil -insert destination -string export "$options"
plutil -insert signingStyle -string automatic "$options"
plutil -insert teamID -string "$APPLE_TEAM_ID" "$options"
plutil -insert testFlightInternalTestingOnly -bool true "$options"
plutil -insert manageAppVersionAndBuildNumber -bool false "$options"
xcodebuild -exportArchive -archivePath build/BloodTrial.xcarchive -exportOptionsPlist "$options" -exportPath build/export \
    -allowProvisioningUpdates -authenticationKeyPath "$(realpath "$ASC_KEY_PATH")" \
    -authenticationKeyID "$ASC_KEY_ID" -authenticationKeyIssuerID "$ASC_ISSUER_ID"

apple=(--api-key "$ASC_KEY_ID" --api-issuer "$ASC_ISSUER_ID" --p8-file-path "$ASC_KEY_PATH")
xcrun altool --validate-app build/export/BloodTrial.ipa "${apple[@]}"
xcrun altool --upload-package build/export/BloodTrial.ipa "${apple[@]}"
echo "Uploaded $bundle, build $BUILD_NUMBER. Apple's answer comes by email, usually within the hour."
