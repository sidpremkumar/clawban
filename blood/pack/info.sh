#!/bin/bash
# Writes the Info.plist of an app. Usage: info.sh FILE ID VERSION BUILD [--release]. It writes only that file; which id an app may have, pack.sh
# decides. A release has the name Clawban and the links clawban:, any other build a name and links of its own.
set -euo pipefail
plist="$1" id="$2" version="$3" build="$4" name="Clawban Blood" links="clawban-${2##*.}"
[ "${5:-}" != --release ] || name=Clawban links=clawban
# As text: the engine and the bridge read their app's id there (`store.bundle_of`).
plutil -create xml1 "$plist"
for pair in CFBundleDevelopmentRegion=en CFBundleExecutable=clawban CFBundleIconFile=AppIcon "CFBundleIdentifier=$id" CFBundleInfoDictionaryVersion=6.0 \
    "CFBundleDisplayName=$name" CFBundleName=Clawban CFBundlePackageType=APPL "CFBundleShortVersionString=$version" "CFBundleVersion=$build" \
    LSApplicationCategoryType=public.app-category.productivity LSMinimumSystemVersion=15.0 "NSMicrophoneUsageDescription=Clawban hears what you say while you hold the key to speak, or after you press the microphone beside a box, and only then." \
    NSPrincipalClass=NSApplication "NSSpeechRecognitionUsageDescription=This Mac itself writes down what you say while you hold the key to speak. Your voice is not sent to Apple."; do
    plutil -insert "${pair%%=*}" -string "${pair#*=}" "$plist"
done
for key in NSHighResolutionCapable NSSupportsAutomaticGraphicsSwitching; do plutil -insert $key -bool true "$plist"; done
plutil -insert CFBundleURLTypes -json "[{\"CFBundleURLName\":\"$id\",\"CFBundleURLSchemes\":[\"$links\"]}]" "$plist"
# macOS keeps large pieces of memory that a program gave back, about 20 MB here. This says not to, and has to be there before the app starts.
plutil -insert LSEnvironment -json '{"MallocLargeCache":"0"}' "$plist"
