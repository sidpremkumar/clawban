#!/bin/bash
# Checks the archive against Apple's published rules, without the network: ./check-archive.sh [archive]
# README.md has the source of each rule. Prints every check, and fails if one fails.
set -uo pipefail
cd "$(dirname "$0")"
archive=${1:-build/BloodTrial.xcarchive}
app=$archive/Products/Applications/BloodTrial.app
binary=$app/BloodTrial
[ -f "$binary" ] || { echo "error: no app in $archive. Run ./archive.sh first" >&2; exit 1; }
failed=0
is() { # what, found, pattern
    if [[ $2 =~ ^($3)$ ]]; then echo "ok    $1: ${2:-none}"; else echo "FAIL  $1: ${2:-none} (wanted: ${3:-none})"; failed=1; fi
}
info() { plutil -extract "$1" "${2:-raw}" -o - "$app/Info.plist" 2>/dev/null || true; }
line() { paste -sd, - | sed 's/,/, /g'; }

is "bundle id" "$(info CFBundleIdentifier)" 'dev\.clawban\.blood\.[a-z]+'
is "version" "$(info CFBundleShortVersionString)" '[0-9]+\.[0-9]+\.[0-9]+'
is "build number" "$(info CFBundleVersion)" '[1-9][0-9]*'
is "package type" "$(info CFBundlePackageType)" APPL
is "lowest iOS" "$(info MinimumOSVersion)" '18\.0'
is "devices (1 is iPhone)" "$(info UIDeviceFamily json)" '\[1\]'
is "platform" "$(info CFBundleSupportedPlatforms json)" '\["iPhoneOS"\]'
is "made with the iOS SDK" "$(info DTPlatformVersion)" '(2[6-9]|[3-9][0-9])\..*'
is "required device features" "$(info UIRequiredDeviceCapabilities json)" '\["arm64"\]'
is "launch screen colour" "$(info UILaunchScreen.UIColorName)" LaunchBackground
is "orientations" "$(info UISupportedInterfaceOrientations raw)" '[1-4]'
is "uses non-exempt encryption" "$(info ITSAppUsesNonExemptEncryption)" false

is "icon name" "$(info CFBundleIcons.CFBundlePrimaryIcon.CFBundleIconName)" AppIcon
assets=$(xcrun assetutil --info "$app/Assets.car")
is "1024-pixel icons without transparency" "$(jq '[.[] | select(.Name == "AppIcon" and .PixelWidth == 1024 and .Opaque)] | length' <<< "$assets")" '[1-9][0-9]*'
is "1024-pixel icons with transparency" "$(jq '[.[] | select(.Name == "AppIcon" and .PixelWidth == 1024 and .Opaque == false)] | length' <<< "$assets")" 0

is "processors" "$(xcrun lipo -archs "$binary")" arm64
is "built for (2 is iPhone, 7 the simulator)" "$(xcrun otool -l "$binary" | awk '/LC_BUILD_VERSION/ { b = 1 } b && /platform/ { print $2; b = 0 }' | line)" 2
is "programs in the app" "$(find "$app" -type f -exec file {} + | grep -c Mach-O)" 1
is "libraries outside iOS" "$(xcrun otool -L "$binary" | awk 'NR > 1 { print $1 }' | grep -vE '^/(System/Library/Frameworks|usr/lib)/' | line)" ''
is "signed" "$(codesign -d "$app" 2>&1 | grep -o 'not signed at all')" 'not signed at all'

# Imports: every name has to be in a public header, or be one the compiler itself makes.
sdk=$(xcrun --sdk iphoneos --show-sdk-path)
compiler='__stack_chk_\w+|__chkstk_darwin|__\w+_chk|__CFConstantStringClassReference|__objc_personality_v0|_objc_empty_cache|_tlv_bootstrap|__u?divti3|_NSConcrete\w+Block|_Unwind_Resume|NSConstantIntegerNumber|objc_\w+'
imports=$(nm -uj "$binary" | sed -E 's/^_//; s/^OBJC_(META)?CLASS_\$_//' | sort -u)
find -L "$sdk/usr/include" "$sdk/System/Library/Frameworks" -name '*.h' -print0 | xargs -0 cat | LC_ALL=C grep -oaE '\w+' | LC_ALL=C sort -u > build/public-names.txt
is "imports" "$(wc -l <<< "$imports" | tr -d ' ')" '[1-9][0-9]+'
is "imports missing from public headers" "$(grep -vxE "$compiler" <<< "$imports" | LC_ALL=C sort | LC_ALL=C comm -23 - build/public-names.txt | line)" ''
text=$(strings -a "$binary"; nm "$binary")
is "__ulock names left in the program" "$(grep -o '__ulock_\w*' <<< "$text" | sort -u | line)" ''
is "private names as text (see README.md)" "$(grep -oE 'proc_pid_rusage|PrivateFrameworks|proc_\w+info' <<< "$text" | sort -u | line)" proc_pid_rusage

# The privacy manifest has to name exactly the groups of functions the program uses.
used=$(while read -r group names; do grep -qxE "$names" <<< "$imports" && echo "$group"; done << 'GROUPS'
DiskSpace statfs|statvfs|fstatfs|fstatvfs
FileTimestamp stat|fstat|fstatat|lstat|getattrlist|getattrlistbulk|getattrlistat|fgetattrlist|NSFileCreationDate|NSFileModificationDate|NSURL\w+DateKey
SystemBootTime mach_absolute_time
UserDefaults NSUserDefaults
GROUPS
)
declared=$(plutil -extract NSPrivacyAccessedAPITypes json -o - "$app/PrivacyInfo.xcprivacy" | jq -r '.[].NSPrivacyAccessedAPIType | sub("NSPrivacyAccessedAPICategory"; "")' | sort)
is "privacy manifest declares what is used" "$(line <<< "$declared")" "$(line <<< "$used")"
is "tracking" "$(plutil -extract NSPrivacyTracking raw "$app/PrivacyInfo.xcprivacy")" false

[ $failed = 0 ] && echo "All checks passed" || { echo "Some checks failed" >&2; exit 1; }
