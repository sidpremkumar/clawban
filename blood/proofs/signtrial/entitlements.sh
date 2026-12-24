#!/bin/bash -p
# entitlements.sh APP: every program and library in it, for each processor, has the hardened runtime where it is a program, the same team as the
# others, and no entitlement at all: Sparkle 2.10.1 needs none. What can't be read counts as wrong. With -p, no function of the caller's stands
# in for a program, and PATH is macOS's own, as in pack/check.sh.
set -uo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C
T="$(mktemp -d "${TMPDIR:-/tmp}/entitlements.XXXXXX")" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
# Both run in this shell and never in `$(..)`, or what they found would be lost. The words of what `run` runs are in $T/out and $T/err then.
seen=0
wrong() { printf 'WRONG %s\n' "$1" >>"$T/wrong" || exit 1; }
run() { "$@" >"$T/out" 2>"$T/err" </dev/null || wrong "$1 $2 failed: $(cat "$T/err")"; }
look_at() {
    local path="$1" name="${1##*/} $2" one never="" has=()
    seen=$((seen + 1))
    run codesign --display --verbose=4 --arch "$2" "$path"
    mv "$T/err" "$T/about"
    one="$(sed -n 's/^TeamIdentifier=//p' "$T/about" | head -1)"
    printf '%s\n' "${one:-none}" >>"$T/teams" || exit 1
    run file -b "$path"
    if grep -q executable "$T/out" && ! grep -Eq '^CodeDirectory v=[0-9a-f]+ size=[0-9]+ flags=0x[0-9a-f]+\(([^)]*,)?runtime[,)]' "$T/about"; then wrong "$name: no hardened runtime"; fi
    run codesign --display --entitlements - --xml --arch "$2" "$path"
    if [ "$(tr -d '[:space:]' <"$T/out" | wc -c)" -gt 0 ]; then
        # Written anew by plutil each key has a line of its own, and the text of a value can't look like one.
        plutil -convert xml1 -o "$T/rights" "$T/out" >/dev/null 2>&1 && grep -q '^<dict' "$T/rights" || { wrong "$name: unreadable entitlements"; return; }
        while IFS= read -r one; do has+=("$one"); done < <(sed -n 's/.*<key>\(.*\)<\/key>.*/\1/p' "$T/rights")
    fi
    echo "$name: ${has[*]:-none}"
    for one in ${has[@]+"${has[@]}"}; do
        case "$one" in *get-task-allow | *disable-library-validation | *allow-dyld-environment-variables) never=" (NEVER)" ;; *) never="" ;; esac
        wrong "$name: $one$never"
    done
}
: >"$T/wrong" && : >"$T/teams" && [ $# = 1 ] && find "$1" -type f -print0 >"$T/all" || { echo "WRONG the app can't be read"; exit 1; }
while IFS= read -r -d '' path <&3; do
    magic="$(od -An -tx1 -N4 "$path" 2>/dev/null)" || wrong "${path##*/} can't be read"
    case "${magic//[[:space:]]/}" in cffaedfe | cafebabe | cafebabf | cefaedfe) ;; *) continue ;; esac
    run lipo -archs "$path"
    archs="$(cat "$T/out")"
    [ -n "${archs// /}" ] || wrong "${path##*/}: for no processor"
    for arch in $archs; do look_at "$path" "$arch"; done
done 3<"$T/all"
[ $seen != 0 ] || wrong "no program found"
teams="$(sort -u "$T/teams")"
case "$teams" in "" | none | "not set" | *$'\n'*) wrong "$(sort -u "$T/teams" | wc -l | tr -d ' ') teams, or none" ;; esac
if [ -s "$T/wrong" ]; then cat "$T/wrong"; exit 1; fi
echo "ok: $seen checked, one team"
