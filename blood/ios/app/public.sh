#!/bin/bash
# Fails if the app for a real iPhone asks iOS for something that Apple doesn't publish, or if PrivacyInfo.xcprivacy doesn't say exactly what
# has to be said about it: public.sh <ClawbanPhone.app>. Apple refuses such an app only after it was sent.
set -euo pipefail
app="$1" wrong=""
sdk="$(xcrun --sdk iphoneos --show-sdk-path)"
# What the compiler itself asks for, such as for @[], @1, @YES and @available, which no header has.
compiler='_availability_version_check|__stack_chk_\w+|__chkstk_darwin|__\w+_chk|__CFConstantStringClassReference|__objc_personality_v0|_objc_empty_cache|_tlv_bootstrap|__u?divti3|_NSConcrete\w+Block|_Unwind_Resume|NSConstant(Array|Dictionary|(Integer|Float|Double)Number)|__NS(Array|Dictionary)0__struct|__kCFBoolean(True|False)|objc_\w+'
# No header has Swift's names, which begin with their module: Swift's own, and these of Apple's, which are all documented. The rest is its runtime.
swift='\$s(10Foundation|9CryptoKit|8Dispatch|7Network|6Darwin)\w*|\$s([^0-9]|8RawValue|15_ObjectiveCTypes).*|_?_?swift_[a-zA-Z0-9_$]+|_swift(Empty|Immortal)\w+|_TtCs12_SwiftObject|OS_dispatch_\w+'
imports="$(nm -uj "$app/ClawbanPhone" | sed -E 's/^_//; s/^OBJC_(META)?CLASS_\$_//' | LC_ALL=C sort -u)"
[ "$(wc -l <<<"$imports")" -gt 50 ] || { echo "error: hardly any names found in $app" >&2; exit 1; }
missing="$(LC_ALL=C comm -23 <(grep -vxE "$compiler|$swift" <<<"$imports") \
    <(find -L "$sdk/usr/include" "$sdk/System/Library/Frameworks" -name '*.h' -print0 | xargs -0 cat | LC_ALL=C grep -oaE '\w+' | LC_ALL=C sort -u))"
[ -z "$missing" ] || wrong+="  in no public header: $(paste -sd ' ' - <<<"$missing")"$'\n'
# Every Blood program has this one name as text. It isn't called on an iPhone.
hidden="$({ strings -a "$app/ClawbanPhone"; nm "$app/ClawbanPhone"; } | { grep -oE '__ulock_\w+|PrivateFrameworks|proc_\w+(info|rusage)' || true; } | LC_ALL=C sort -u)"
[ "$hidden" = proc_pid_rusage ] || wrong+="  names as text: ${hidden//$'\n'/ } instead of proc_pid_rusage"$'\n'
# Apple's groups of calls that need a reason.
used="$(while read -r group names; do ! grep -qxE "$names" <<<"$imports" || echo "$group"; done <<'GROUPS'
DiskSpace statfs|statvfs|fstatfs|fstatvfs|NSURLVolume\w+Capacity\w*Key
FileTimestamp stat|fstat|fstatat|lstat|getattrlist|getattrlistbulk|getattrlistat|fgetattrlist|NSFileCreationDate|NSFileModificationDate|NSURL\w+DateKey
SystemBootTime mach_absolute_time
UserDefaults NSUserDefaults
GROUPS
)"
said="$(plutil -convert xml1 -o - "$app/PrivacyInfo.xcprivacy" | sed -n 's/.*NSPrivacyAccessedAPICategory\(.*\)<.*/\1/p' | sort)"
[ "$said" = "$used" ] || wrong+="  PrivacyInfo.xcprivacy names ${said//$'\n'/ } and the app uses ${used//$'\n'/ }"$'\n'
[ "$(plutil -extract CFBundleIcons.CFBundlePrimaryIcon.CFBundleIconName raw "$app/Info.plist" 2>/dev/null)" = AppIcon ] && [ -s "$app/Assets.car" ] || wrong+="  no icon"$'\n'
[ "$(plutil -extract ITSAppUsesNonExemptEncryption raw "$app/Info.plist" 2>/dev/null)" = false ] || wrong+="  nothing about encryption, which App Store Connect then asks"$'\n'
[ -z "$wrong" ] || { printf "error: Apple would refuse or hold this app:\n%s" "$wrong" >&2; exit 1; }
echo "public: $(wc -l <<<"$imports" | tr -d ' ') names, all Apple's own"
