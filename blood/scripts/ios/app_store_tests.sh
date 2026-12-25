#!/bin/bash
# What scripts/app-store.sh asks App Store Connect, what it makes of the answers, and that neither the key nor what it signs gets out. The key and
# the certificate are made for this run; curl, security and sleep are stand-ins, so nothing is sent and no keychain is read.
# Usage: app_store_tests.sh
set -uo pipefail
cd "$(dirname "$0")/../../.." || exit 1
failed=0
T="$(mktemp -d /tmp/clawban-store.XXXXXX)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
export STAND="$T" HOME="$T/home" TMPDIR="$T/tmp" REAL; REAL="$(command -v openssl)"
export DONZO_ASC_KEY_ID=KEY1 DONZO_ASC_ISSUER_ID=made-up DONZO_ASC_KEY_PATH="$T/key.p8"
installed="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"
mkdir -p "$T/bin" "$T/tmp" "$T/answers" "$installed"
{ openssl ecparam -name prime256v1 -genkey -noout | openssl pkcs8 -topk8 -nocrypt -out "$T/key.p8" && openssl ec -in "$T/key.p8" -pubout -out "$T/public"; } 2>/dev/null || exit 1
# certificate SERIAL: one of that number, as the keychain gives it.
certificate() { openssl req -x509 -new -key "$T/key.p8" -subj "/CN=Apple Distribution: Mara" -days 2 -set_serial "$1" 2>/dev/null; }

stand_in() { cat >"$T/bin/$1"; chmod +x "$T/bin/$1"; }
# curl notes the request, and what came by argument and by the pipe apart. Its answer is a file: the status, then the text.
stand_in curl <<'S'
#!/bin/bash
printf '%s\n' "$@" >>"$STAND/args"; cat >"$STAND/piped"; cat "$STAND/piped" >>"$STAND/all-piped"
while [ $# -gt 1 ]; do case "$1" in -X) method="$2" ;; -o) out="$2" ;; --data) printf %s "$2" >"$STAND/body" ;; esac; shift; done
path="${1#https://api.appstoreconnect.apple.com/v1/}"
echo "$method $path" >>"$STAND/calls"
file="$STAND/answers/$(echo "$method ${path%%\?*}" | tr '/ ' '__')"
[ -f "$file" ] || { echo "curl: (6) no such host" >&2; exit 6; }
tail -n +2 "$file" >"$out"; head -1 "$file" | tr -d '\n'
S
stand_in security <<'S'
#!/bin/bash
case "$1" in find-certificate) cat "$STAND/keychain" ;; cms) cat "$4" ;; *) exit 1 ;; esac
S
# After each wait, what `later` says happens.
stand_in sleep <<'S'
#!/bin/bash
echo "sleep $1" >>"$STAND/calls"; [ ! -f "$STAND/later" ] || . "$STAND/later"
S
stand_in openssl <<'S'
#!/bin/bash
printf '%s\n' "$@" >>"$STAND/args"
if [ "$1" = dgst ] && [ -n "${SHORT:-}" ]; then cat >/dev/null; printf '\x30\x07\x02\x01\x05\x02\x02\x00\x81'; else exec "$REAL" "$@"; fi
S

is() { if [ "$2" = "$3" ]; then echo "ok    $1"; else printf 'FAIL  %s:\n%s\ninstead of\n%s\n' "$1" "$2" "$3"; failed=1; fi; }
gives() { printf '%s\n%s' "$2" "${3:-}" >"$T/answers/$(echo "$1" | tr '/ ' '__')"; }
# run ARG..: how it ended and what it said.
run() { rm -f "$T/calls" "$T/body"; touch "$T/calls"; PATH="$T/bin:$PATH" scripts/app-store.sh "$@" >"$T/said" 2>&1; echo "$?: $(tee -a "$T/log" <"$T/said")"; }
calls() { sed 's/?.*//' "$T/calls" | paste -sd , -; }
back() { local s; s="$(tr -- '-_' '+/')"; while [ $((${#s} % 4)) != 0 ]; do s+="="; done; printf %s "$s" | openssl base64 -d -A; }
in_days() { date -u -v+"$1"d +"${2:-%Y-%m-%dT%H:%M:%SZ}"; }
# profile NAME UUID DAYS
profile() {
    printf '<?xml version="1.0"?><plist version="1.0"><dict><key>Name</key><string>%s</string><key>UUID</key><string>%s</string><key>ExpirationDate</key><date>%s</date></dict></plist>' \
        "$1" "$2" "$(in_days "$3")"
}
# listed ID NAME STATE DAYS: a profile as Apple lists it.
listed() {
    printf '{"id":"%s","attributes":{"name":"%s","profileState":"%s","expirationDate":"%s","profileContent":"%s"}}' \
        "$1" "$2" "$3" "$(in_days "$4" %Y-%m-%dT%H:%M:%S.000+00:00)" "$(profile "$2" "uuid-$1" "$4" | openssl base64 -A)"
}
OURS="Clawban iOS App Store"

# The version, and the token of its last request.
gives "GET apps" 200 '{"data":[{"id":"9","attributes":{"bundleId":"com.sidpremkumar.clawban.ios.other"}},{"id":"7","attributes":{"bundleId":"com.sidpremkumar.clawban.ios"}}]}'
versions() { gives "GET preReleaseVersions" 200 "{\"data\":[$(printf '{"attributes":{"version":"%s"}},' "$@" | sed 's/,$//')]}"; }
versions 1.0.9 1.0.10 1.0 1.1.40 11.0.50 2.0.1.7
is "the next version is one more than the newest" "$(run testflight-status --next-version 1.0)" "0: 1.0.11"
is "  asked of our app only" "$(tr '\n' ' ' <"$T/calls")" "GET apps?filter%5BbundleId%5D=com.sidpremkumar.clawban.ios GET preReleaseVersions?filter%5Bapp%5D=7&limit=200 "
token="$(sed -n 's/^header = "Authorization: Bearer \(.*\)"$/\1/p' "$T/piped")"
IFS=. read -r head claims signature <<<"$token"
is "the token names the key" "$(printf %s "$head" | back)" '{"alg":"ES256","kid":"KEY1","typ":"JWT"}'
is "  and is for Apple, for 5 minutes" "$(printf %s "$claims" | back | jq -c '[.iss, .aud, .exp - .iat, (now - .iat | . >= 0 and . < 60)]')" '["made-up","appstoreconnect-v1",300,true]'
raw="$(printf %s "$signature" | back | xxd -p | tr -d '\n')"
printf 'asn1=SEQUENCE:s\n[s]\nr=INTEGER:0x%s\ns=INTEGER:0x%s\n' "${raw:0:64}" "${raw:64}" >"$T/der.cnf"
openssl asn1parse -genconf "$T/der.cnf" -noout -out "$T/der"
is "  and the key signed it" "${#raw} $(printf %s "$head.$claims" | openssl dgst -sha256 -verify "$T/public" -signature "$T/der")" "128 Verified OK"
is "a signature of short numbers" "$(SHORT=1 run testflight-status --next-version 1.0)" "0: 1.0.11"
is "  gets its zeros back" "$(sed 's/.*\.//; s/"$//' "$T/piped" | back | xxd -p | tr -d '\n')" "$(printf '%064x%064x' 5 129)"
is "the first of a new line" "$(run testflight-status --next-version 1.2)" "0: 1.2.0"
is "after one of two parts" "$(versions 1.3; run testflight-status --next-version 1.3)" "0: 1.3.1"
is "a version that isn't one stops it, and isn't repeated" "$(versions 1.0.secret; run testflight-status --next-version 1.0)" "1: TestFlight: the answer isn't what was expected"

# What goes wrong.
gives "GET preReleaseVersions" 403 '{"errors":[{"code":"FORBIDDEN.REQUIRED_AGREEMENTS","detail":"secret words"},{"code":"a secret, too"}]}'
is "Apple says no: its code, and no more of the answer" "$(run testflight-status --next-version 1.0)" "1: TestFlight: GET preReleaseVersions failed (403) FORBIDDEN.REQUIRED_AGREEMENTS"
gives "GET preReleaseVersions" 502 '<html>secret</html>'
is "an answer from something else" "$(run testflight-status --next-version 1.0)" "1: TestFlight: GET preReleaseVersions failed (502)"
gives "GET preReleaseVersions" 200 '<html>secret</html>'
is "  that looks well" "$(run testflight-status --next-version 1.0)" "1: TestFlight: GET preReleaseVersions: the answer can't be read"
rm "$T/answers/GET_preReleaseVersions"
is "no network" "$(run testflight-status --next-version 1.0)" "1: TestFlight: GET preReleaseVersions failed: curl: (6) no such host"
is "no key: nothing is asked" "$(DONZO_ASC_KEY_PATH=/nowhere run testflight-status --next-version 1.0) $(calls)" "1: TestFlight: the key can't be read, or can't sign "
is "a wrong word" "$(run upload | cut -c 1-24)" "1: usage: app-store.sh i"

# The wait for a build.
state() { gives "GET builds" 200 "{\"data\":[{\"id\":\"b\",\"attributes\":{\"processingState\":\"$1\"}}]}"; }
gives "GET builds/b/preReleaseVersion" 200 '{"data":{"attributes":{"version":"1.0.11"}}}'
gives "GET builds/b/buildBetaDetail" 200 '{"data":{"attributes":{"internalBuildState":"IN_BETA_TESTING"}}}'
gives "GET builds" 200 '{"data":[]}'
{ declare -f gives state; echo 'T="$STAND"; if [ -f "$T/once" ]; then state VALID; else touch "$T/once"; gives "GET builds" 500; fi'; } >"$T/later"
is "a build that isn't listed, then an error, then ready" "$(run testflight-status 41)" "0: TestFlight: 1.0.11 (41) IN_BETA_TESTING"
is "  with a wait between" "$(calls)" "GET apps,GET builds,sleep 20,GET builds,sleep 20,GET builds,GET builds/b/preReleaseVersion,GET builds/b/buildBetaDetail"
rm "$T/later"
is "a build that Apple turns down" "$(state INVALID; run testflight-status 41)" "1: TestFlight: build 41 INVALID"
gives "GET builds/b/buildBetaDetail" 200 '{"data":{"attributes":{"internalBuildState":"MISSING_EXPORT_COMPLIANCE"}}}'
is "  or that waits for an answer from us" "$(state VALID; run testflight-status 41)" "1: TestFlight: build 41 MISSING_EXPORT_COMPLIANCE"
is "one that takes too long" "$(state PROCESSING; run testflight-status 41)" "2: TestFlight: build 41 still not ready after 20 minutes (PROCESSING)"
is "  is 20 minutes" "$(grep -c '^sleep 20$' "$T/calls")" 60
is "no app" "$(gives "GET apps" 200 '{"data":[]}'; run testflight-status 41)" "1: TestFlight: no App Store Connect app for com.sidpremkumar.clawban.ios"

# The profile.
profile "Another" other 300 >"$installed/other.mobileprovision"; profile "$OURS" old 13 >"$installed/old.mobileprovision"; echo broken >"$installed/broken.mobileprovision"
: >"$T/keychain"
is "no certificate: nothing is asked" "$(run ios-signing) $(calls)" "1: ios-signing: no \"Apple Distribution\" certificate in the login keychain "
{ certificate 0x0ABC; certificate 0x1234; } >"$T/keychain"
gives "GET certificates" 200 '{"data":[{"id":"c1","attributes":{"serialNumber":"FFFF"}}]}'
is "none that Apple knows" "$(run ios-signing) $(calls)" "1: ios-signing: none of the keychain's \"Apple Distribution\" certificates is on the Apple Developer account GET certificates"
gives "GET certificates" 200 '{"data":[{"id":"c1","attributes":{"serialNumber":"FFFF"}},{"id":"c2","attributes":{"serialNumber":"001234"}}]}'
gives "GET profiles" 200 "{\"data\":[$(listed p1 "$OURS" INVALID 200),$(listed p2 "$OURS" ACTIVE 13),$(listed p3 "$OURS Two" INVALID 200),$(listed p4 "$OURS" ACTIVE 200)]}"
gives "DELETE profiles/p1" 204; gives "DELETE profiles/p2" 204
is "one with 13 days left is replaced by a good one of Apple's" "$(run ios-signing)" "0: ios-signing: installed \"$OURS\" (uuid-p4)"
is "  and only ours that are no good go" "$(calls)" "GET certificates,GET profiles,DELETE profiles/p1,DELETE profiles/p2"
is "  what is installed is what Apple sent" "$(plutil -extract UUID raw "$installed/uuid-p4.mobileprovision")" uuid-p4
is "then nothing is asked or said" "$(run ios-signing) $(calls)" "0:  "
rm "$installed/uuid-p4.mobileprovision"
gives "GET profiles" 200 '{"data":[]}'
gives "GET bundleIds" 200 '{"data":[{"id":"i1","attributes":{"identifier":"com.sidpremkumar.clawban.ios.other"}}]}'
is "an id that isn't registered" "$(run ios-signing)" "1: ios-signing: com.sidpremkumar.clawban.ios isn't registered on the Apple Developer account"
gives "GET bundleIds" 200 '{"data":[{"id":"i1","attributes":{"identifier":"com.sidpremkumar.clawban.ios.other"}},{"id":"i2","attributes":{"identifier":"com.sidpremkumar.clawban.ios"}}]}'
gives "POST profiles" 201 "{\"data\":$(listed p5 "Another" ACTIVE 365)}"
is "another profile than ours isn't installed" "$(run ios-signing | tail -1); $(ls "$installed" | paste -sd ' ' -)" \
    "ios-signing: what Apple sent isn't the profile \"$OURS\"; broken.mobileprovision old.mobileprovision other.mobileprovision"
gives "POST profiles" 201 "{\"data\":$(listed p5 "$OURS" ACTIVE 365)}"
is "a new one is made" "$(run ios-signing | paste -sd ' ' -)" "0: ios-signing: creating profile \"$OURS\" ios-signing: installed \"$OURS\" (uuid-p5)"
is "  for our app, the store and the keychain's certificate" "$(jq -c '.data | [.type, .attributes.name, .attributes.profileType, .relationships.bundleId.data.id, .relationships.certificates.data[].id]' "$T/body")" \
    "[\"profiles\",\"$OURS\",\"IOS_APP_STORE\",\"i2\",\"c2\"]"

# All that was said and given as an argument until here, against the key's own lines and every token.
{ grep -v -e ----- "$T/key.p8"; sed -n 's/^header = "Authorization: Bearer \(.*\)"$/\1/p' "$T/all-piped"; } | sort -u >"$T/secrets"
is "there were tokens to look for" "$([ "$(wc -l <"$T/secrets")" -gt 10 ] && echo yes)" yes
is "the key and the tokens are in no argument and not in the log" "$(cat "$T/args" "$T/log" | grep -cF -f "$T/secrets")" 0
is "nor is a word of an answer that failed" "$(grep -c secret "$T/log")" 0
is "no file is left" "$(ls -A "$T/tmp")" ""
exit $failed
